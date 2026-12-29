//! 通話ごとの品質スコア（Issue #1539・tk-87）の受け入れ試験。式の正本は `specs/analytics/kpi.yaml` の `call_quality_score` で、
//! docs/adr/0018-call-quality-score-via-kpi-evaluator.md のとおり domain・Rust・SQL に式を写さない。この試験は
//! 評価器（`KpiCatalog`）が、通話 1 件の 4 つの値（`call.ended` の 1 行だけのスナップショット。avg of 1 行＝その通話のスコア）から
//! 出す値を、**手で計算した定数**と突き合わせる。式の係数・閾値・clamp を kpi.yaml で変えると、ここが落ちる。
//!
//! 入力は repo の中の固定のファイル `specs/analytics/kpi.yaml` だけ（K-0186）。API に出すスコアは 0〜100 の整数（四捨五入。
//! 契約の `CallQualitySession.score`）なので、生の値と、四捨五入した整数の両方を確かめる。
//! 手計算の式（kpi.yaml より）: 100 - 8*損失率 - 2*max(0,(ジッター-30)/10) - 3*max(0,(往復-150)/50) - 10*切断 を 0〜100 に収める。

use std::time::{Duration, SystemTime};

use application::analytics::kpi::{
    AttributeValue, BehaviorEventRecord, BehaviorEventSnapshot, KpiCatalog, KpiDefinition, KpiId,
    KpiOutcome, KpiPeriod, KpiRequest, KpiScope,
};
use serde_yaml::Value as Yaml;

const DAY: u64 = 86_400;
const COMPUTED_AT: u64 = 1_000 * DAY;

fn at(secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
}

fn real_catalog() -> KpiCatalog {
    let path = format!(
        "{}/../../../../specs/analytics/kpi.yaml",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let yaml: Yaml = serde_yaml::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"));
    let definitions = yaml["kpis"]
        .as_sequence()
        .expect("kpi.yaml に kpis がない")
        .iter()
        .map(|item| {
            let s = |key: &str| {
                item[key]
                    .as_str()
                    .unwrap_or_else(|| panic!("{key}"))
                    .to_owned()
            };
            KpiDefinition {
                id: KpiId::new(s("id")),
                ja: s("ja"),
                north_star: item["north_star"].as_bool().unwrap(),
                formula: s("formula"),
                inputs: item["inputs"]
                    .as_sequence()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_str().unwrap().to_owned())
                    .collect(),
                window: s("window"),
                window_on: s("window_on"),
                direction: s("direction"),
                note: item["note"].as_str().map(str::to_owned),
            }
        })
        .collect();
    KpiCatalog::parse(definitions).expect("本物の kpi.yaml は構文解析できる")
}

/// 通話 1 件の `call.ended`（期間の中の 1 日前に終了）。
fn call_ended(
    packet_loss_rate: f64,
    jitter_ms: f64,
    round_trip_ms: f64,
    disconnect_count: f64,
) -> BehaviorEventRecord {
    let attributes = [
        ("packet_loss_rate", AttributeValue::Number(packet_loss_rate)),
        ("jitter_ms", AttributeValue::Number(jitter_ms)),
        ("round_trip_ms", AttributeValue::Number(round_trip_ms)),
        ("disconnect_count", AttributeValue::Number(disconnect_count)),
        ("duration_sec", AttributeValue::Number(1_800.0)),
        ("session_id", AttributeValue::Text("sess-1".to_owned())),
        ("occurred_at", AttributeValue::Time(at(COMPUTED_AT - DAY))),
    ];
    BehaviorEventRecord {
        name: "call.ended".to_owned(),
        attributes: attributes
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect(),
    }
}

/// 評価器が出した、その通話のスコアの生の値（丸める前）。
fn raw_score(catalog: &KpiCatalog, row: BehaviorEventRecord) -> f64 {
    let request = KpiRequest {
        kpi: KpiId::new("call_quality_score"),
        period: KpiPeriod::Current,
        scope: KpiScope::All,
    };
    let result = catalog.evaluate(
        &BehaviorEventSnapshot::new(vec![row]),
        &request,
        at(COMPUTED_AT),
    );
    match result.outcome {
        KpiOutcome::Value(v) => v,
        other => panic!("値を期待したが {other:?}"),
    }
}

/// 契約の「0〜100 の整数（四捨五入）」。
fn rounded(raw: f64) -> i64 {
    raw.round() as i64
}

/// (名前, 損失率 %, ジッター ms, 往復 ms, 切断, 手計算の生の値, 手計算の整数)
type Point = (&'static str, f64, f64, f64, f64, f64, i64);

#[test]
fn 代表の点で評価器のスコアが手計算の値と一致する() {
    let points: [Point; 13] = [
        // 4 値が全て良い
        ("全て良い", 0.0, 0.0, 0.0, 0.0, 100.0, 100),
        // 閾値（ジッター 30・往復 150）ちょうどは減点なし。100 を超えない
        ("閾値ちょうど", 0.0, 30.0, 150.0, 0.0, 100.0, 100),
        // 損失率だけ: 100 - 8*2.5
        ("損失率の項", 2.5, 30.0, 150.0, 0.0, 80.0, 80),
        // ジッターだけ: 100 - 2*(80-30)/10
        ("ジッターの項", 0.0, 80.0, 150.0, 0.0, 90.0, 90),
        // 往復だけ: 100 - 3*(300-150)/50
        ("往復の項", 0.0, 30.0, 300.0, 0.0, 91.0, 91),
        // 切断だけ: 100 - 10*2
        ("切断の項", 0.0, 30.0, 150.0, 2.0, 80.0, 80),
        // 4 項が全部効く: 100 - 20 - 4 - 6 - 10
        ("4 項が効く", 2.5, 50.0, 250.0, 1.0, 60.0, 60),
        // clamp の下限
        ("損失率で 0 に収まる", 20.0, 10.0, 100.0, 0.0, 0.0, 0),
        ("切断 10 回でちょうど 0", 0.0, 30.0, 150.0, 10.0, 0.0, 0),
        ("切断 11 回は負にならず 0", 0.0, 30.0, 150.0, 11.0, 0.0, 0),
        ("損失率 100%", 100.0, 0.0, 0.0, 0.0, 0.0, 0),
        ("ジッターが極端でも 0", 0.0, 1030.0, 150.0, 0.0, 0.0, 0),
        ("往復が極端でも 0", 0.0, 30.0, 3150.0, 0.0, 0.0, 0),
    ];
    let catalog = real_catalog();
    for (name, loss, jitter, rtt, disconnects, expected_raw, expected_int) in points {
        let raw = raw_score(&catalog, call_ended(loss, jitter, rtt, disconnects));
        assert!(
            (raw - expected_raw).abs() < 1e-9,
            "{name}: 生の値 {raw} が手計算 {expected_raw} と違う"
        );
        assert_eq!(rounded(raw), expected_int, "{name}");
    }
}

#[test]
fn 四捨五入の境目は_5_で切り上げ_5_未満で切り捨てる() {
    // 損失率の項は 8*損失率。0.0625・0.1875 は 2 進で正確なので .5 ちょうどになる
    let points: [Point; 8] = [
        ("99.5 は 100", 0.0625, 30.0, 150.0, 0.0, 99.5, 100),
        ("99.4 は 99", 0.075, 30.0, 150.0, 0.0, 99.4, 99),
        ("98.5 は 99（損失率）", 0.1875, 30.0, 150.0, 0.0, 98.5, 99),
        ("98.4 は 98", 0.2, 30.0, 150.0, 0.0, 98.4, 98),
        // 往復 175: 3*(175-150)/50 = 1.5
        ("98.5 は 99（往復）", 0.0, 30.0, 175.0, 0.0, 98.5, 99),
        // ジッター 31 は 0.2 の減点、34 は 0.8 の減点
        ("99.8 は 100", 0.0, 31.0, 150.0, 0.0, 99.8, 100),
        ("99.2 は 99", 0.0, 34.0, 150.0, 0.0, 99.2, 99),
        ("整数のまま 99", 0.0, 35.0, 150.0, 0.0, 99.0, 99),
    ];
    let catalog = real_catalog();
    for (name, loss, jitter, rtt, disconnects, expected_raw, expected_int) in points {
        let raw = raw_score(&catalog, call_ended(loss, jitter, rtt, disconnects));
        assert!(
            (raw - expected_raw).abs() < 1e-9,
            "{name}: 生の値 {raw} が手計算 {expected_raw} と違う"
        );
        assert_eq!(rounded(raw), expected_int, "{name}");
    }
}
