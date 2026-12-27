//! KPI の式の構文解析（`KpiCatalog::parse`）と期間（`KpiCatalog::window`）の受け入れ試験（t-321・t-259 c2）。
//!
//! 入力は repo の中の固定のファイル `specs/analytics/kpi.yaml` だけ（K-0186）。評価器（`evaluate`）は t-322 の範囲なので触れない。
//! 期間のずらし（first_lesson_retention_1m だけ 60 日）は、この試験の側の期待値として持つ。実装に id の分岐を求めない。

use std::time::{Duration, SystemTime};

use application::analytics::kpi::{
    KpiCatalog, KpiDefinition, KpiDefinitionError, KpiId, KpiPeriod, KpiRequest, KpiScope,
    KpiWindow, UnknownKpi,
};
use serde_yaml::Value as Yaml;

const DAY: u64 = 86_400;
const WINDOW_DAYS: u64 = 30;

/// 集計時刻（どの期間も UNIX_EPOCH より後に収まる十分大きな固定値）。
const COMPUTED_AT: u64 = 1_000 * DAY;

fn at(secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
}

fn spec(relative: &str) -> Yaml {
    let path = format!(
        "{}/../../../../specs/{relative}",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_yaml::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn text(node: &Yaml, key: &str) -> String {
    node[key]
        .as_str()
        .unwrap_or_else(|| panic!("{:?} に文字列の {key} がない", node["id"]))
        .to_owned()
}

fn definition(item: &Yaml) -> KpiDefinition {
    KpiDefinition {
        id: KpiId::new(text(item, "id")),
        ja: text(item, "ja"),
        north_star: item["north_star"]
            .as_bool()
            .expect("north_star が真偽でない"),
        formula: text(item, "formula"),
        inputs: item["inputs"]
            .as_sequence()
            .expect("inputs が配列でない")
            .iter()
            .map(|v| v.as_str().expect("inputs が文字列でない").to_owned())
            .collect(),
        window: text(item, "window"),
        window_on: text(item, "window_on"),
        direction: text(item, "direction"),
        note: item["note"].as_str().map(str::to_owned),
    }
}

fn real_definitions() -> Vec<KpiDefinition> {
    spec("analytics/kpi.yaml")["kpis"]
        .as_sequence()
        .expect("kpi.yaml に kpis がない")
        .iter()
        .map(definition)
        .collect()
}

fn real_catalog() -> KpiCatalog {
    KpiCatalog::parse(real_definitions()).expect("本物の kpi.yaml は構文解析できる")
}

/// 本物の定義の 1 つを土台に、式だけを差し替えた定義（id は `id`）。
fn with_formula(id: &str, formula: &str) -> KpiDefinition {
    KpiDefinition {
        id: KpiId::new(id),
        formula: formula.to_owned(),
        ..real_definitions().remove(0)
    }
}

fn request(kpi: &str, period: KpiPeriod) -> KpiRequest {
    KpiRequest {
        kpi: KpiId::new(kpi),
        period,
        scope: KpiScope::All,
    }
}

fn window_of(catalog: &KpiCatalog, kpi: &str, period: KpiPeriod) -> KpiWindow {
    catalog
        .window(&request(kpi, period), at(COMPUTED_AT))
        .unwrap_or_else(|e| panic!("{kpi}: {e}"))
}

/// 試験の側の期待値: 今の期間の end を computed_at から何日ずらすか。
fn expected_shift_days(kpi: &str) -> u64 {
    if kpi == "first_lesson_retention_1m" {
        60
    } else {
        0
    }
}

// ---------------------------------------------------------------------------
// parse: 本物の kpi.yaml
// ---------------------------------------------------------------------------

#[test]
fn 本物の_kpi_yaml_の_6_項目がすべて_parse_できる() {
    let definitions = real_definitions();
    assert_eq!(definitions.len(), 6, "kpi.yaml の項目数が変わった");
    KpiCatalog::parse(definitions).expect("6 項目すべてが構文解析できる");
}

#[test]
fn 本物の_kpi_yaml_は_1_項目ずつ単独でも_parse_できる() {
    // variance が他の KPI を参照するもの以外は、単独でも通る（参照先は同じ集まりの中）。
    for d in real_definitions() {
        if d.id.as_str() == "coach_retention_variance" {
            continue;
        }
        let id = d.id.clone();
        KpiCatalog::parse(vec![d]).unwrap_or_else(|e| panic!("{}: {e}", id.as_str()));
    }
}

#[test]
fn 空の定義の集まりは_parse_しても_要求は未知の_kpi_になる() {
    let catalog = KpiCatalog::parse(Vec::new()).expect("空でも作れる");
    assert_eq!(
        catalog.window(
            &request("first_lesson_retention_1m", KpiPeriod::Current),
            at(COMPUTED_AT)
        ),
        Err(UnknownKpi(KpiId::new("first_lesson_retention_1m")))
    );
}

// ---------------------------------------------------------------------------
// parse: 不正な式
// ---------------------------------------------------------------------------

fn assert_rejected(id: &str, formula: &str) {
    let err: KpiDefinitionError = KpiCatalog::parse(vec![with_formula(id, formula)])
        .expect_err(&format!("不正な式が通った: {formula}"));
    assert_eq!(err.kpi, KpiId::new(id), "kpi はその定義の id: {formula}");
    assert!(!err.detail.is_empty(), "原因が空: {formula}");
}

#[test]
fn 未知の関数は_kpi_definition_error_になる() {
    assert_rejected("bad_function", "from lesson.completed as f\nsum(f.rating)");
}

#[test]
fn 参照先の無い_kpi_は_kpi_definition_error_になる() {
    assert_rejected(
        "bad_ref",
        "from lesson.completed as f where f.is_first_lesson = true\nvariance(no_such_kpi by f.coach_id having count >= 5)",
    );
}

#[test]
fn 括弧の閉じ忘れは_kpi_definition_error_になる() {
    assert_rejected(
        "unclosed",
        "from lesson.completed as f\nratio(f.is_first_lesson = true",
    );
}

#[test]
fn 閉じ括弧が多い式は_kpi_definition_error_になる() {
    assert_rejected(
        "extra_close",
        "from lesson.completed as f\nratio(f.is_first_lesson = true))",
    );
}

#[test]
fn 字句として読めない文字は_kpi_definition_error_になる() {
    assert_rejected(
        "bad_char",
        "from lesson.completed as f\nratio(f.is_first_lesson = true @ 1)",
    );
}

#[test]
fn 式が空なら_kpi_definition_error_になる() {
    assert_rejected("empty", "");
}

#[test]
fn 不正な定義が混じる集まりは_不正な定義の_id_で断る() {
    let mut definitions = real_definitions();
    definitions.insert(2, with_formula("the_broken_one", "from x as f\nsum(f.a)"));
    let err = KpiCatalog::parse(definitions).expect_err("1 つでも不正なら断る");
    assert_eq!(err.kpi, KpiId::new("the_broken_one"));
}

#[test]
fn 参照先の_kpi_が同じ集まりに在れば_variance_は通る() {
    let base = with_formula(
        "base_kpi",
        "from lesson.completed as f where f.is_first_lesson = true\nratio(f.is_first_lesson = true)",
    );
    let variance = with_formula(
        "spread",
        "from lesson.completed as f\nvariance(base_kpi by f.coach_id having count >= 5)",
    );
    KpiCatalog::parse(vec![base, variance]).expect("参照先が在れば通る");
}

// ---------------------------------------------------------------------------
// window
// ---------------------------------------------------------------------------

#[test]
fn 今の期間は_kpi_ごとに期待のずらしで終わる_30_日() {
    let catalog = real_catalog();
    for d in real_definitions() {
        let id = d.id.as_str();
        let end = COMPUTED_AT - expected_shift_days(id) * DAY;
        let w = window_of(&catalog, id, KpiPeriod::Current);
        assert_eq!(w.end, at(end), "{id}: 今の期間の end");
        assert_eq!(
            w.start,
            at(end - WINDOW_DAYS * DAY),
            "{id}: 今の期間の start"
        );
    }
}

#[test]
fn 前の期間は今の期間の_start_を_end_とする直前の_30_日() {
    let catalog = real_catalog();
    for d in real_definitions() {
        let id = d.id.as_str();
        let current = window_of(&catalog, id, KpiPeriod::Current);
        let previous = window_of(&catalog, id, KpiPeriod::Previous);
        assert_eq!(previous.end, current.start, "{id}: 前の end = 今の start");
        assert_eq!(
            previous.start,
            at(COMPUTED_AT - expected_shift_days(id) * DAY - 2 * WINDOW_DAYS * DAY),
            "{id}: 前の期間の start"
        );
    }
}

#[test]
fn first_lesson_retention_1m_だけ_60_日前に終わる() {
    let catalog = real_catalog();
    let w = window_of(&catalog, "first_lesson_retention_1m", KpiPeriod::Current);
    assert_eq!(w.end, at(COMPUTED_AT - 60 * DAY));
    assert_eq!(w.start, at(COMPUTED_AT - 90 * DAY));
    let p = window_of(&catalog, "first_lesson_retention_1m", KpiPeriod::Previous);
    assert_eq!(p.end, at(COMPUTED_AT - 90 * DAY));
    assert_eq!(p.start, at(COMPUTED_AT - 120 * DAY));
}

#[test]
fn ほかの_5_つは_coach_retention_variance_を含めて_computed_at_に終わる() {
    let catalog = real_catalog();
    let others = [
        "coach_retention_variance",
        "slot_fill_rate",
        "call_quality_score",
        "video_review_lead_time",
        "days_to_first_lesson",
    ];
    for id in others {
        let w = window_of(&catalog, id, KpiPeriod::Current);
        assert_eq!(w.end, at(COMPUTED_AT), "{id}: end は computed_at ちょうど");
        assert_eq!(w.start, at(COMPUTED_AT - 30 * DAY), "{id}");
        let p = window_of(&catalog, id, KpiPeriod::Previous);
        assert_eq!(p.end, at(COMPUTED_AT - 30 * DAY), "{id}");
        assert_eq!(p.start, at(COMPUTED_AT - 60 * DAY), "{id}");
    }
}

#[test]
fn 境目_end_は_computed_at_ちょうどで_30_日目の長さがちょうど_30_日() {
    let catalog = real_catalog();
    let computed_at = at(COMPUTED_AT);
    let w = window_of(&catalog, "slot_fill_rate", KpiPeriod::Current);
    assert_eq!(w.end, computed_at);
    assert_eq!(
        w.end.duration_since(w.start).unwrap(),
        Duration::from_secs(WINDOW_DAYS * DAY),
        "start と end の差がちょうど 30 日（29 日でも 31 日でもない）"
    );
    let p = window_of(&catalog, "slot_fill_rate", KpiPeriod::Previous);
    assert_eq!(p.end, w.start, "隙間も重なりも無い");
    assert_eq!(
        p.end.duration_since(p.start).unwrap(),
        Duration::from_secs(WINDOW_DAYS * DAY)
    );
}

#[test]
fn 境目_60_日のずらしは_computed_at_から_60_x_86400_秒() {
    let catalog = real_catalog();
    let w = window_of(&catalog, "first_lesson_retention_1m", KpiPeriod::Current);
    assert_eq!(
        at(COMPUTED_AT).duration_since(w.end).unwrap(),
        Duration::from_secs(60 * 86_400)
    );
    assert_eq!(
        w.end.duration_since(w.start).unwrap(),
        Duration::from_secs(30 * 86_400)
    );
}

#[test]
fn 期間は_computed_at_に従って動く() {
    let catalog = real_catalog();
    let later = at(COMPUTED_AT + 7 * DAY + 123);
    let w = catalog
        .window(&request("call_quality_score", KpiPeriod::Current), later)
        .unwrap();
    assert_eq!(w.end, later);
    assert_eq!(w.start, later - Duration::from_secs(30 * DAY));
}

#[test]
fn 範囲の指定は期間に影響しない() {
    let catalog = real_catalog();
    let scoped = KpiRequest {
        kpi: KpiId::new("slot_fill_rate"),
        period: KpiPeriod::Current,
        scope: KpiScope::Equals {
            attribute: "p.coach_id".to_owned(),
            value: application::analytics::kpi::AttributeValue::Text("c-1".to_owned()),
        },
    };
    assert_eq!(
        catalog.window(&scoped, at(COMPUTED_AT)).unwrap(),
        window_of(&catalog, "slot_fill_rate", KpiPeriod::Current)
    );
}

#[test]
fn kpi_yaml_に無い_id_は_unknown_kpi() {
    let catalog = real_catalog();
    for period in [KpiPeriod::Current, KpiPeriod::Previous] {
        assert_eq!(
            catalog.window(&request("no_such_kpi", period), at(COMPUTED_AT)),
            Err(UnknownKpi(KpiId::new("no_such_kpi")))
        );
    }
    // 空・大文字違いも別の id（正規化しない）
    assert_eq!(
        catalog.window(&request("", KpiPeriod::Current), at(COMPUTED_AT)),
        Err(UnknownKpi(KpiId::new("")))
    );
    assert_eq!(
        catalog.window(
            &request("Slot_Fill_Rate", KpiPeriod::Current),
            at(COMPUTED_AT)
        ),
        Err(UnknownKpi(KpiId::new("Slot_Fill_Rate")))
    );
}
