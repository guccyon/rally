//! KPI の式の構文解析（`KpiCatalog::parse`）と期間（`KpiCatalog::window`）の受け入れ試験（t-321・t-259 c2）と、
//! 評価（`KpiCatalog::evaluate`）・reason の順・`EvaluateKpis::run` の受け入れ試験（t-322・t-259 c3）。
//!
//! 入力は repo の中の固定のファイル `specs/analytics/kpi.yaml` と、この試験で合成した行動イベントの行だけ（K-0186）。
//! 期間のずらし（first_lesson_retention_1m だけ 60 日）と期待の値は、この試験の側の期待値として持つ。実装に id の分岐を求めない。
//! reason の順は docs/adr/0017-kpi-semantic-layer-evaluator.md の ①〜⑥。

use std::{
    collections::BTreeMap,
    future::Future,
    time::{Duration, SystemTime},
};

use application::analytics::kpi::{
    AttributeValue, BehaviorEventLog, BehaviorEventLogError, BehaviorEventRecord,
    BehaviorEventSnapshot, EvaluateKpis, KpiCatalog, KpiDefinition, KpiDefinitionError,
    KpiEvaluation, KpiId, KpiOutcome, KpiPeriod, KpiRequest, KpiResult, KpiScope, KpiWindow,
    NoValueReason, UnknownKpi,
};
use application::clock::Clock;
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
            value: AttributeValue::Text("c-1".to_owned()),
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

// ===========================================================================
// evaluate・reason の順・run（t-322・t-259 c3）
//
// 行動イベントの行はこの試験で合成する（属性の名前は specs/analytics/events.yaml の required。別名は付けない）。
// 期間は [start, end)（契約 openapi.yaml の window_start は含む・window_end は含まない）。
// reason の順: ①Failed ②母集団 0 行 → no_population（ずらしがあり期間の後に行があれば not_observable_yet）
// ③観測待ちの行 → not_observable_yet ④下限を満たす群が無い → below_group_minimum
// ⑤集計の対象が 0 件 → not_observable_yet ⑥値。
// ===========================================================================

const HOUR: u64 = 3_600;

/// 集計時刻の `days` 日前。
fn ago(days: u64) -> SystemTime {
    at(COMPUTED_AT - days * DAY)
}

/// 集計時刻の `days` 日前から `hours` 時間後。
fn ago_plus_hours(days: u64, hours: u64) -> SystemTime {
    at(COMPUTED_AT - days * DAY + hours * HOUR)
}

fn txt(s: &str) -> AttributeValue {
    AttributeValue::Text(s.to_owned())
}

fn num(n: f64) -> AttributeValue {
    AttributeValue::Number(n)
}

fn time(t: SystemTime) -> AttributeValue {
    AttributeValue::Time(t)
}

fn rec(name: &str, attributes: Vec<(&str, AttributeValue)>) -> BehaviorEventRecord {
    BehaviorEventRecord {
        name: name.to_owned(),
        attributes: attributes
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect::<BTreeMap<_, _>>(),
    }
}

fn lesson(student: &str, coach: &str, first: bool, when: SystemTime) -> BehaviorEventRecord {
    rec(
        "lesson.completed",
        vec![
            ("student_id", txt(student)),
            ("coach_id", txt(coach)),
            ("lesson_id", txt(&format!("l-{student}-{when:?}"))),
            ("lesson_type", txt("live_lesson")),
            ("is_first_lesson", AttributeValue::Bool(first)),
            ("occurred_at", time(when)),
        ],
    )
}

fn subscription(student: &str, when: SystemTime) -> BehaviorEventRecord {
    rec(
        "subscription.started",
        vec![
            ("student_id", txt(student)),
            ("subscription_id", txt(&format!("sub-{student}"))),
            ("sport", txt("tennis")),
            ("occurred_at", time(when)),
        ],
    )
}

/// 枠の公開。公開した時刻は開始の 2 日前。
fn slot_published(slot: &str, coach: &str, starts_at: SystemTime) -> BehaviorEventRecord {
    rec(
        "slot.published",
        vec![
            ("coach_id", txt(coach)),
            ("slot_id", txt(slot)),
            ("starts_at", time(starts_at)),
            (
                "occurred_at",
                time(starts_at - Duration::from_secs(2 * DAY)),
            ),
        ],
    )
}

fn slot_withdrawn(slot: &str, coach: &str, starts_at: SystemTime) -> BehaviorEventRecord {
    rec(
        "slot.withdrawn",
        vec![
            ("coach_id", txt(coach)),
            ("slot_id", txt(slot)),
            ("starts_at", time(starts_at)),
            ("occurred_at", time(starts_at - Duration::from_secs(DAY))),
        ],
    )
}

fn booking_event(name: &str, booking: &str, slot: &str, when: SystemTime) -> BehaviorEventRecord {
    rec(
        name,
        vec![
            ("student_id", txt("s-booker")),
            ("coach_id", txt("c-any")),
            ("booking_id", txt(booking)),
            ("slot_id", txt(slot)),
            ("occurred_at", time(when)),
        ],
    )
}

fn booking_created(student: &str, is_trial: bool, when: SystemTime) -> BehaviorEventRecord {
    rec(
        "booking.created",
        vec![
            ("student_id", txt(student)),
            ("coach_id", txt("c-1")),
            ("booking_id", txt(&format!("bk-{student}"))),
            ("slot_id", txt(&format!("slot-{student}"))),
            ("is_trial", AttributeValue::Bool(is_trial)),
            ("occurred_at", time(when)),
        ],
    )
}

fn call_ended(
    when: SystemTime,
    packet_loss_rate: f64,
    jitter_ms: f64,
    round_trip_ms: f64,
    disconnect_count: f64,
) -> BehaviorEventRecord {
    rec(
        "call.ended",
        vec![
            ("student_id", txt("s-1")),
            ("coach_id", txt("c-1")),
            ("booking_id", txt("bk-1")),
            ("session_id", txt(&format!("sess-{when:?}"))),
            ("duration_sec", num(1_800.0)),
            ("packet_loss_rate", num(packet_loss_rate)),
            ("jitter_ms", num(jitter_ms)),
            ("round_trip_ms", num(round_trip_ms)),
            ("disconnect_count", num(disconnect_count)),
            ("occurred_at", time(when)),
        ],
    )
}

fn video_submitted(video: &str, when: SystemTime) -> BehaviorEventRecord {
    rec(
        "video.submitted",
        vec![
            ("student_id", txt("s-1")),
            ("coach_id", txt("c-1")),
            ("video_id", txt(video)),
            ("sport", txt("golf")),
            ("occurred_at", time(when)),
        ],
    )
}

fn video_returned(video: &str, submitted_at: SystemTime, hours: u64) -> BehaviorEventRecord {
    rec(
        "video_review.returned",
        vec![
            ("student_id", txt("s-1")),
            ("coach_id", txt("c-1")),
            ("video_id", txt(video)),
            ("review_id", txt(&format!("r-{video}"))),
            ("submitted_at", time(submitted_at)),
            (
                "occurred_at",
                time(submitted_at + Duration::from_secs(hours * HOUR)),
            ),
        ],
    )
}

fn scoped(kpi: &str, period: KpiPeriod, attribute: &str, value: AttributeValue) -> KpiRequest {
    KpiRequest {
        kpi: KpiId::new(kpi),
        period,
        scope: KpiScope::Equals {
            attribute: attribute.to_owned(),
            value,
        },
    }
}

/// 写しを作って `evaluate` を直接呼ぶ。結果の期間が `window` と同じであることもここで確かめる。
fn evaluate_with(
    catalog: &KpiCatalog,
    records: Vec<BehaviorEventRecord>,
    req: &KpiRequest,
) -> KpiOutcome {
    let snapshot = BehaviorEventSnapshot::new(records);
    let result: KpiResult = catalog.evaluate(&snapshot, req, at(COMPUTED_AT));
    let expected_window = catalog
        .window(req, at(COMPUTED_AT))
        .expect("要求の KPI はカタログにある");
    assert_eq!(
        result.window,
        expected_window,
        "{}: evaluate の期間は window と同じ",
        req.kpi.as_str()
    );
    result.outcome
}

fn evaluate_real(kpi: &str, period: KpiPeriod, records: Vec<BehaviorEventRecord>) -> KpiOutcome {
    evaluate_with(&real_catalog(), records, &request(kpi, period))
}

fn assert_value(outcome: KpiOutcome, expected: f64, context: &str) {
    match outcome {
        KpiOutcome::Value(v) => assert!(
            (v - expected).abs() < 1e-9,
            "{context}: 値 {v} が期待 {expected} と違う"
        ),
        other => panic!("{context}: 値 {expected} を期待したが {other:?}"),
    }
}

fn no_value(reason: NoValueReason) -> KpiOutcome {
    KpiOutcome::NoValue(reason)
}

// ---------------------------------------------------------------------------
// first_lesson_retention_1m（期間は [C-90d, C-60d)）
// ---------------------------------------------------------------------------

/// 期間の初回レッスン 5 人のうち 2 人が継続（30 日以内に月額を始め、31〜60 日目にもレッスンを完了）。期間の外の生徒は除く。
fn retention_records() -> Vec<BehaviorEventRecord> {
    vec![
        // s1: 継続（契約 f+5 日・レッスン f+35 日）
        lesson("s1", "c-a", true, ago(80)),
        subscription("s1", ago(75)),
        lesson("s1", "c-a", false, ago(45)),
        // s2: 契約はあるが 31〜60 日目のレッスンが無い（期間の中の初回でないレッスンは母集団に入らない）
        lesson("s2", "c-a", true, ago(85)),
        subscription("s2", ago(80)),
        lesson("s2", "c-a", false, ago(82)),
        // s3: 契約が無い
        lesson("s3", "c-b", true, ago(70)),
        lesson("s3", "c-b", false, ago(35)),
        // s4: 継続（レッスン f+59 日。60 日目の手前は入る）
        lesson("s4", "c-b", true, ago(65)),
        subscription("s4", ago(60)),
        lesson("s4", "c-b", false, ago(6)),
        // s5: 契約がちょうど f+30 日（< なので入らない）。レッスンは f+30 日ちょうど（>= なので入る）
        lesson("s5", "c-a", true, ago(88)),
        subscription("s5", ago(58)),
        lesson("s5", "c-a", false, ago(58)),
        // s6: 期間より前の初回（入れば継続）
        lesson("s6", "c-a", true, ago(95)),
        subscription("s6", ago(94)),
        lesson("s6", "c-a", false, ago(60)),
        // s7: 期間より後の初回（入れば継続）
        lesson("s7", "c-b", true, ago(59)),
        subscription("s7", ago(58)),
        lesson("s7", "c-b", false, ago(25)),
    ]
}

#[test]
fn first_lesson_retention_1m_は期間の初回レッスンのうち継続した割合() {
    assert_value(
        evaluate_real(
            "first_lesson_retention_1m",
            KpiPeriod::Current,
            retention_records(),
        ),
        2.0 / 5.0,
        "first_lesson_retention_1m",
    );
}

#[test]
fn first_lesson_retention_1m_は期間が空で期間の後に行があれば_not_observable_yet() {
    // 期間 [C-90d, C-60d) に初回は無いが、期間の後（まだ 60 日目を見終えていない）に初回がある
    let records = vec![
        lesson("s1", "c-a", true, ago(10)),
        subscription("s1", ago(9)),
    ];
    assert_eq!(
        evaluate_real("first_lesson_retention_1m", KpiPeriod::Current, records),
        no_value(NoValueReason::NotObservableYet)
    );
}

#[test]
fn first_lesson_retention_1m_は期間が空で期間の後にも行が無ければ_no_population() {
    // 期間より前の初回だけ（期間の後には何も無い）
    let records = vec![
        lesson("s1", "c-a", true, ago(100)),
        subscription("s1", ago(99)),
        lesson("s1", "c-a", false, ago(65)),
    ];
    assert_eq!(
        evaluate_real("first_lesson_retention_1m", KpiPeriod::Current, records),
        no_value(NoValueReason::NoPopulation)
    );
    assert_eq!(
        evaluate_real("first_lesson_retention_1m", KpiPeriod::Current, Vec::new()),
        no_value(NoValueReason::NoPopulation),
        "行が 1 つも無い"
    );
}

// ---------------------------------------------------------------------------
// coach_retention_variance（本物の式。期間は [C-30d, C)。参照先の 60 日の観測に届かない）
// ---------------------------------------------------------------------------

/// 今の期間に c-a の初回 6 件、前の期間に c-b の初回 5 件（どちらも下限 5 を満たす）。
fn variance_records() -> Vec<BehaviorEventRecord> {
    let mut records = Vec::new();
    for i in 0..6 {
        let student = format!("cur-{i}");
        records.push(lesson(&student, "c-a", true, ago(5 + i)));
        records.push(subscription(&student, ago(4 + i)));
    }
    for i in 0..5 {
        let student = format!("prev-{i}");
        records.push(lesson(&student, "c-b", true, ago(35 + i)));
        records.push(subscription(&student, ago(34 + i)));
    }
    records
}

#[test]
fn coach_retention_variance_は母集団があれば今の期間も前の期間も_not_observable_yet() {
    for period in [KpiPeriod::Current, KpiPeriod::Previous] {
        assert_eq!(
            evaluate_real("coach_retention_variance", period, variance_records()),
            no_value(NoValueReason::NotObservableYet),
            "{period:?}"
        );
    }
}

#[test]
fn coach_retention_variance_は期間に初回レッスンが無ければ_no_population() {
    // 期間の中には初回でないレッスンだけ。初回は 60 日より前
    let records = vec![
        lesson("s1", "c-a", false, ago(3)),
        lesson("s1", "c-a", false, ago(40)),
        lesson("s1", "c-a", true, ago(70)),
    ];
    for period in [KpiPeriod::Current, KpiPeriod::Previous] {
        assert_eq!(
            evaluate_real("coach_retention_variance", period, records.clone()),
            no_value(NoValueReason::NoPopulation),
            "{period:?}"
        );
    }
}

// variance の値と below_group_minimum は、本物の式では観測待ち（③）が先に立つので返らない。
// 同じ形の式（参照先に days(n) が無いもの）を with_formula で作って確かめる。

const BASE_FORMULA: &str = "from lesson.completed as f where f.is_first_lesson = true\n\
     ratio(exists(subscription.started as s where s.student_id = f.student_id))";
const SPREAD_FORMULA: &str = "from lesson.completed as f where f.is_first_lesson = true\n\
     variance(first_subscribed by f.coach_id having count >= 2)";

fn spread_catalog() -> KpiCatalog {
    KpiCatalog::parse(vec![
        with_formula("first_subscribed", BASE_FORMULA),
        with_formula("coach_subscribed_spread", SPREAD_FORMULA),
    ])
    .expect("variance の試験用の式は構文解析できる")
}

fn first_lesson_of(student: &str, coach: &str, subscribed: bool) -> Vec<BehaviorEventRecord> {
    let mut records = vec![lesson(student, coach, true, ago(10))];
    if subscribed {
        records.push(subscription(student, ago(9)));
    }
    records
}

fn spread(records: Vec<BehaviorEventRecord>) -> KpiOutcome {
    evaluate_with(
        &spread_catalog(),
        records,
        &request("coach_subscribed_spread", KpiPeriod::Current),
    )
}

#[test]
fn variance_は下限を満たす群ごとに参照先を群の行で計算し母分散をとる() {
    // c-a: 2 件中 1 件 → 0.5、c-b: 2 件中 2 件 → 1.0（ちょうど下限の 2 件は入る）、c-c: 1 件（下限未満で除く）
    let records = [
        first_lesson_of("a1", "c-a", true),
        first_lesson_of("a2", "c-a", false),
        first_lesson_of("b1", "c-b", true),
        first_lesson_of("b2", "c-b", true),
        first_lesson_of("c1", "c-c", true),
    ]
    .concat();
    // 母分散 ((0.5-0.75)^2 + (1.0-0.75)^2) / 2。標本分散なら 0.125、c-c を入れれば別の値、群に分けなければ 0
    assert_value(spread(records), 0.0625, "variance");
}

#[test]
fn variance_は下限を満たす群が無ければ_below_group_minimum() {
    let records = [
        first_lesson_of("a1", "c-a", true),
        first_lesson_of("b1", "c-b", false),
        first_lesson_of("c1", "c-c", true),
    ]
    .concat();
    assert_eq!(spread(records), no_value(NoValueReason::BelowGroupMinimum));
}

#[test]
fn variance_は母集団が無ければ_below_group_minimum_より先に_no_population() {
    // 期間の中は初回でないレッスンだけ
    let records = vec![lesson("a1", "c-a", false, ago(3))];
    assert_eq!(spread(records), no_value(NoValueReason::NoPopulation));
}

// ---------------------------------------------------------------------------
// slot_fill_rate（期間は p.starts_at の [C-30d, C)）
// ---------------------------------------------------------------------------

/// c-1: 3 枠中 2 枠が埋まった。c-2: 2 枠中 1 枠（取り下げた枠は分母から除く）。期間の外の枠は除く。
fn slot_records() -> Vec<BehaviorEventRecord> {
    vec![
        // c-1
        slot_published("p1", "c-1", ago(10)),
        booking_event("booking.confirmed", "bk1", "p1", ago(13)),
        slot_published("p2", "c-1", ago(5)),
        booking_event("booking.confirmed", "bk2", "p2", ago(8)),
        booking_event("booking.cancelled", "bk2", "p2", ago(7)),
        slot_published("p8", "c-1", ago(8)),
        booking_event("booking.confirmed", "bk8", "p8", ago(9)),
        // c-2
        slot_published("p3", "c-2", ago(20)),
        slot_published("p4", "c-2", ago(3)),
        slot_withdrawn("p4", "c-2", ago(3)),
        slot_published("p5", "c-2", ago(15)),
        booking_event("booking.confirmed", "bk5", "p5", ago(16)),
        // 期間の外（前の期間）の埋まった枠
        slot_published("p6", "c-1", ago(40)),
        booking_event("booking.confirmed", "bk6", "p6", ago(41)),
    ]
}

#[test]
fn slot_fill_rate_は取り下げを除いた期間の枠のうちキャンセルされず埋まった割合() {
    assert_value(
        evaluate_real("slot_fill_rate", KpiPeriod::Current, slot_records()),
        3.0 / 5.0,
        "slot_fill_rate",
    );
}

#[test]
fn slot_fill_rate_は期間の枠がすべて取り下げなら_no_population() {
    let records = vec![
        slot_published("p4", "c-2", ago(3)),
        slot_withdrawn("p4", "c-2", ago(3)),
        slot_published("p6", "c-1", ago(40)),
    ];
    assert_eq!(
        evaluate_real("slot_fill_rate", KpiPeriod::Current, records),
        no_value(NoValueReason::NoPopulation)
    );
}

#[test]
fn ずらしの無い_kpi_は前の期間が空なら期間の後に行があっても_no_population() {
    // slot_fill_rate はずらし 0。前の期間 [C-60d, C-30d) は空で、今の期間にだけ枠がある
    let records = vec![
        slot_published("p1", "c-1", ago(10)),
        booking_event("booking.confirmed", "bk1", "p1", ago(13)),
    ];
    assert_eq!(
        evaluate_real("slot_fill_rate", KpiPeriod::Previous, records),
        no_value(NoValueReason::NoPopulation)
    );
}

#[test]
fn scope_equals_で母集団の属性を絞ると値が変わる() {
    let catalog = real_catalog();
    let all = evaluate_with(
        &catalog,
        slot_records(),
        &request("slot_fill_rate", KpiPeriod::Current),
    );
    assert_value(all, 3.0 / 5.0, "範囲なし");
    let c1 = evaluate_with(
        &catalog,
        slot_records(),
        &scoped("slot_fill_rate", KpiPeriod::Current, "coach_id", txt("c-1")),
    );
    assert_value(c1, 2.0 / 3.0, "coach_id = c-1");
    let c2 = evaluate_with(
        &catalog,
        slot_records(),
        &scoped("slot_fill_rate", KpiPeriod::Current, "coach_id", txt("c-2")),
    );
    assert_value(c2, 1.0 / 2.0, "coach_id = c-2");
    let nobody = evaluate_with(
        &catalog,
        slot_records(),
        &scoped("slot_fill_rate", KpiPeriod::Current, "coach_id", txt("c-9")),
    );
    assert_eq!(
        nobody,
        no_value(NoValueReason::NoPopulation),
        "絞った結果の母集団が 0 行なら no_population"
    );
}

#[test]
fn scope_equals_は真偽の属性でも絞れる() {
    // days_to_first_lesson の母集団（is_trial = true）を、さらに student_id で絞る
    let records = vec![
        booking_created("s1", true, ago(20)),
        lesson("s1", "c-1", true, ago(18)),
        booking_created("s2", true, ago(15)),
        lesson("s2", "c-1", true, ago(11)),
    ];
    let catalog = real_catalog();
    assert_value(
        evaluate_with(
            &catalog,
            records.clone(),
            &scoped(
                "days_to_first_lesson",
                KpiPeriod::Current,
                "student_id",
                txt("s2"),
            ),
        ),
        4.0,
        "student_id = s2",
    );
    assert_eq!(
        evaluate_with(
            &catalog,
            records,
            &scoped(
                "days_to_first_lesson",
                KpiPeriod::Current,
                "is_trial",
                AttributeValue::Bool(false),
            ),
        ),
        no_value(NoValueReason::NoPopulation),
        "is_trial = false に絞ると、式の where と合わせて母集団は 0 行"
    );
}

// ---------------------------------------------------------------------------
// call_quality_score（期間は e.occurred_at の [C-30d, C)）
// ---------------------------------------------------------------------------

#[test]
fn call_quality_score_は通話ごとの減点式を_0_から_100_に収めて平均する() {
    let records = vec![
        // 100（閾値ちょうどは減点なし）
        call_ended(ago(1), 0.0, 30.0, 150.0, 0.0),
        // 100 - 8*2.5 - 2*2 - 3*2 - 10*1 = 60
        call_ended(ago(2), 2.5, 50.0, 250.0, 1.0),
        // 100 - 160 → 0（下限で止まる。閾値の下の jitter・rtt は減点が負にならない）
        call_ended(ago(3), 20.0, 10.0, 100.0, 0.0),
        // 期間の外（入れば 100）
        call_ended(ago(31), 0.0, 0.0, 0.0, 0.0),
    ];
    assert_value(
        evaluate_real("call_quality_score", KpiPeriod::Current, records),
        160.0 / 3.0,
        "call_quality_score",
    );
}

#[test]
fn 境目_期間の_start_ちょうどは入り_end_ちょうどと_start_の_1_秒前は入らない() {
    let records = vec![
        // start ちょうど（C-30d）: 60
        call_ended(ago(30), 2.5, 50.0, 250.0, 1.0),
        // end ちょうど（C）: 入れば平均 80
        call_ended(at(COMPUTED_AT), 0.0, 30.0, 150.0, 0.0),
        // start の 1 秒前: 入れば平均 30
        call_ended(ago(30) - Duration::from_secs(1), 20.0, 10.0, 100.0, 0.0),
    ];
    assert_value(
        evaluate_real("call_quality_score", KpiPeriod::Current, records),
        60.0,
        "[start, end)",
    );
}

#[test]
fn 群で数えない_kpi_は母集団が_1_行でも値が出る() {
    let records = vec![call_ended(ago(2), 2.5, 50.0, 250.0, 1.0)];
    assert_value(
        evaluate_real("call_quality_score", KpiPeriod::Current, records),
        60.0,
        "1 行（below_group_minimum にならない）",
    );
}

#[test]
fn call_quality_score_は期間に通話が無ければ_no_population() {
    let records = vec![
        call_ended(ago(31), 0.0, 30.0, 150.0, 0.0),
        lesson("s1", "c-1", true, ago(1)),
    ];
    assert_eq!(
        evaluate_real("call_quality_score", KpiPeriod::Current, records),
        no_value(NoValueReason::NoPopulation)
    );
}

// ---------------------------------------------------------------------------
// video_review_lead_time（期間は v.occurred_at の [C-30d, C)）
// ---------------------------------------------------------------------------

#[test]
fn video_review_lead_time_は返却までの時間の中央値で未返却は集計時刻までの経過で数える() {
    let records = vec![
        video_submitted("v1", ago(10)),
        video_returned("v1", ago(10), 10),
        video_submitted("v2", ago(8)),
        video_returned("v2", ago(8), 30),
        // 未返却: 集計時刻まで 5 日 = 120 時間
        video_submitted("v3", ago(5)),
        // 期間の外（入れば中央値が 10 になる）
        video_submitted("v4", ago(40)),
        video_returned("v4", ago(40), 1),
        video_submitted("v5", ago(45)),
        video_returned("v5", ago(45), 2),
    ];
    // [10, 30, 120] の中央値。未返却を除けば [10, 30]、平均なら 53.3
    assert_value(
        evaluate_real("video_review_lead_time", KpiPeriod::Current, records),
        30.0,
        "video_review_lead_time",
    );
}

#[test]
fn video_review_lead_time_は期間に送付が無ければ_no_population() {
    let records = vec![
        video_returned("v1", ago(10), 10),
        video_submitted("v9", ago(31)),
    ];
    assert_eq!(
        evaluate_real("video_review_lead_time", KpiPeriod::Current, records),
        no_value(NoValueReason::NoPopulation)
    );
}

#[test]
fn video_review_lead_time_の未返却の経過は集計時刻に従う() {
    let records = vec![video_submitted("v1", ago_plus_hours(2, 6))];
    // 集計時刻まで 2 日 - 6 時間 = 42 時間
    assert_value(
        evaluate_real("video_review_lead_time", KpiPeriod::Current, records),
        42.0,
        "未返却 1 本",
    );
}

// ---------------------------------------------------------------------------
// days_to_first_lesson（期間は b.occurred_at の [C-30d, C)）
// ---------------------------------------------------------------------------

#[test]
fn days_to_first_lesson_は体験予約から初回レッスンまでの日数の中央値で未完了は除く() {
    let records = vec![
        // 2 日（初回でないレッスンは数えない）
        booking_created("s1", true, ago(20)),
        lesson("s1", "c-1", true, ago(18)),
        lesson("s1", "c-1", false, ago(5)),
        // 4 日
        booking_created("s2", true, ago(15)),
        lesson("s2", "c-1", true, ago(11)),
        // 9 日
        booking_created("s3", true, ago(25)),
        lesson("s3", "c-1", true, ago(16)),
        // 初回がまだ（除く。0 日と数えれば中央値が 2 になる）
        booking_created("s4", true, ago(12)),
        booking_created("s9", true, ago(11)),
        // 体験でない予約（入れば中央値が 2 になる）
        booking_created("s5", false, ago(10)),
        lesson("s5", "c-1", true, ago(9)),
        booking_created("s7", false, ago(8)),
        lesson("s7", "c-1", true, ago(7)),
        // 期間の外（入れば中央値が 2 になる）
        booking_created("s6", true, ago(35)),
        lesson("s6", "c-1", true, ago(34)),
        booking_created("s8", true, ago(40)),
        lesson("s8", "c-1", true, ago(39)),
    ];
    assert_value(
        evaluate_real("days_to_first_lesson", KpiPeriod::Current, records),
        4.0,
        "days_to_first_lesson",
    );
}

#[test]
fn days_to_first_lesson_は体験予約があり初回レッスンが_0_件なら_not_observable_yet() {
    let records = vec![
        booking_created("s1", true, ago(20)),
        booking_created("s2", true, ago(3)),
        // 体験予約の生徒の初回でないレッスンと、ほかの生徒の初回は対象にならない
        lesson("s1", "c-1", false, ago(2)),
        lesson("other", "c-1", true, ago(2)),
    ];
    assert_eq!(
        evaluate_real("days_to_first_lesson", KpiPeriod::Current, records),
        no_value(NoValueReason::NotObservableYet)
    );
}

#[test]
fn days_to_first_lesson_は体験予約が無ければ集計の対象があっても_no_population() {
    // ②（母集団 0 行）は ⑤（集計の対象 0 件）より先
    let records = vec![
        booking_created("s1", false, ago(20)),
        lesson("s1", "c-1", true, ago(18)),
    ];
    assert_eq!(
        evaluate_real("days_to_first_lesson", KpiPeriod::Current, records),
        no_value(NoValueReason::NoPopulation)
    );
}

// ---------------------------------------------------------------------------
// reason の順（①〜⑥）: 2 つ以上の条件が同時に成り立つとき、順が先の reason を返す
// ---------------------------------------------------------------------------

#[test]
fn 順_観測待ちの行があり下限を満たす群も無ければ_below_group_minimum_より先に_not_observable_yet() {
    // ③ と ④ が同時に成り立つ: 今の期間の初回は観測待ちで、どのコーチも 5 件に届かない
    let records = vec![
        lesson("s1", "c-a", true, ago(3)),
        lesson("s2", "c-b", true, ago(4)),
        subscription("s1", ago(2)),
    ];
    assert_eq!(
        evaluate_real("coach_retention_variance", KpiPeriod::Current, records),
        no_value(NoValueReason::NotObservableYet)
    );
}

#[test]
fn 順_6_つの_kpi_とも行が無ければ_no_population() {
    // 契約: 合成シードがなく母集団が空なら、6 つとも no_population（②。③〜⑤ より先）
    let catalog = real_catalog();
    for d in real_definitions() {
        for period in [KpiPeriod::Current, KpiPeriod::Previous] {
            assert_eq!(
                evaluate_with(&catalog, Vec::new(), &request(d.id.as_str(), period)),
                no_value(NoValueReason::NoPopulation),
                "{} {period:?}",
                d.id.as_str()
            );
        }
    }
}

#[test]
fn 順_ずらしのある_kpi_の空の期間は後の行で_no_population_から_not_observable_yet_に変わる() {
    // ② の括弧の規則。同じ期間の写しに、期間の後の初回を 1 行足すだけで reason が変わる
    let before = vec![lesson("s1", "c-a", true, ago(100))];
    let mut after = before.clone();
    after.push(lesson("s2", "c-a", true, ago(20)));
    assert_eq!(
        evaluate_real("first_lesson_retention_1m", KpiPeriod::Current, before),
        no_value(NoValueReason::NoPopulation)
    );
    assert_eq!(
        evaluate_real("first_lesson_retention_1m", KpiPeriod::Current, after),
        no_value(NoValueReason::NotObservableYet)
    );
}

#[test]
fn 順_下限を満たす群が_1_つでもあれば_below_group_minimum_でなく値() {
    // ④ は「下限を満たす群が無い」ときだけ。c-a（2 件）だけが満たし、母分散は 0
    let records = [
        first_lesson_of("a1", "c-a", true),
        first_lesson_of("a2", "c-a", false),
        first_lesson_of("b1", "c-b", true),
    ]
    .concat();
    assert_value(spread(records), 0.0, "群 1 つ");
}

#[test]
fn evaluate_は同じ入力に同じ結果を返す() {
    // 純粋な関数（呼ぶたびに揺れない。行の順にも依らない）
    let catalog = real_catalog();
    let req = request("first_lesson_retention_1m", KpiPeriod::Current);
    let first = evaluate_with(&catalog, retention_records(), &req);
    let again = evaluate_with(&catalog, retention_records(), &req);
    let mut reversed = retention_records();
    reversed.reverse();
    let reordered = evaluate_with(&catalog, reversed, &req);
    assert_eq!(first, again);
    assert_eq!(first, reordered);
}

// ---------------------------------------------------------------------------
// EvaluateKpis::run（手書きのモックの BehaviorEventLog と固定の Clock）
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct StubLog {
    records: Vec<BehaviorEventRecord>,
}

impl BehaviorEventLog for StubLog {
    fn events(
        &self,
        names: &[String],
        until: SystemTime,
    ) -> impl Future<Output = Result<Vec<BehaviorEventRecord>, BehaviorEventLogError>> + Send {
        // ポートの約束どおり、名前と期限で絞って返す
        let wanted = names.to_vec();
        let records = self.records.clone();
        async move {
            Ok(records
                .into_iter()
                .filter(|r| wanted.contains(&r.name))
                .filter(|r| {
                    !matches!(
                        r.attributes.get("occurred_at"),
                        Some(AttributeValue::Time(t)) if *t > until
                    )
                })
                .collect())
        }
    }
}

struct FailingLog;

impl BehaviorEventLog for FailingLog {
    async fn events(
        &self,
        _names: &[String],
        _until: SystemTime,
    ) -> Result<Vec<BehaviorEventRecord>, BehaviorEventLogError> {
        Err(BehaviorEventLogError::new("オブジェクトストアが読めない"))
    }
}

#[derive(Debug, Clone, Copy)]
struct StoppedClock(SystemTime);

impl Clock for StoppedClock {
    fn now(&self) -> SystemTime {
        self.0
    }
}

/// 6 つの KPI と両方の期間を混ぜ、重複も入れた要求（順に意味がある）。
fn mixed_requests() -> Vec<KpiRequest> {
    vec![
        request("video_review_lead_time", KpiPeriod::Current),
        request("first_lesson_retention_1m", KpiPeriod::Previous),
        request("coach_retention_variance", KpiPeriod::Current),
        request("slot_fill_rate", KpiPeriod::Previous),
        request("call_quality_score", KpiPeriod::Current),
        request("days_to_first_lesson", KpiPeriod::Previous),
        request("first_lesson_retention_1m", KpiPeriod::Current),
        scoped("slot_fill_rate", KpiPeriod::Current, "coach_id", txt("c-1")),
        request("video_review_lead_time", KpiPeriod::Current),
    ]
}

#[tokio::test]
async fn run_は読み出しに失敗すると要求と同じ数と順で期間つきの_failed_を返す() {
    let catalog = real_catalog();
    let now = at(COMPUTED_AT + 123);
    let usecase = EvaluateKpis::new(FailingLog, catalog.clone(), StoppedClock(now));
    let requests = mixed_requests();
    let evaluation: KpiEvaluation = usecase.run(requests.clone()).await;

    assert_eq!(evaluation.computed_at, now, "computed_at は Clock の時刻");
    assert_eq!(
        evaluation.results.len(),
        requests.len(),
        "要求と同じ数（落とさない・まとめない）"
    );
    for (i, (result, req)) in evaluation.results.iter().zip(&requests).enumerate() {
        assert_eq!(
            result.outcome,
            KpiOutcome::Failed,
            "{i}: {}",
            req.kpi.as_str()
        );
        assert_eq!(
            result.window,
            catalog.window(req, now).expect("要求の KPI はある"),
            "{i}: {} {:?} の期間は window(request, clock の時刻) と同じ",
            req.kpi.as_str(),
            req.period
        );
    }
}

#[tokio::test]
async fn run_は読み出しに失敗しても要求が空なら空の結果と_clock_の時刻を返す() {
    let now = at(COMPUTED_AT);
    let usecase = EvaluateKpis::new(FailingLog, real_catalog(), StoppedClock(now));
    let evaluation = usecase.run(Vec::new()).await;
    assert_eq!(
        evaluation,
        KpiEvaluation {
            computed_at: now,
            results: Vec::new(),
        }
    );
}

#[tokio::test]
async fn run_は読めた行で要求ごとに_evaluate_と同じ結果を同じ順で返す() {
    let records = [
        retention_records(),
        variance_records(),
        slot_records(),
        vec![
            call_ended(ago(2), 2.5, 50.0, 250.0, 1.0),
            video_submitted("v1", ago(10)),
            video_returned("v1", ago(10), 10),
            booking_created("s1", true, ago(20)),
        ],
    ]
    .concat();
    let catalog = real_catalog();
    let now = at(COMPUTED_AT);
    let usecase = EvaluateKpis::new(
        StubLog {
            records: records.clone(),
        },
        catalog.clone(),
        StoppedClock(now),
    );
    let requests = mixed_requests();
    let evaluation = usecase.run(requests.clone()).await;

    assert_eq!(evaluation.computed_at, now, "computed_at は Clock の時刻");
    let snapshot = BehaviorEventSnapshot::new(records);
    let expected: Vec<KpiResult> = requests
        .iter()
        .map(|req| catalog.evaluate(&snapshot, req, now))
        .collect();
    assert_eq!(evaluation.results, expected);
    // 中身の目安（evaluate と揃って間違っていないこと）
    assert_value(evaluation.results[4].outcome, 60.0, "call_quality_score");
    assert_value(
        evaluation.results[6].outcome,
        2.0 / 5.0,
        "first_lesson_retention_1m",
    );
    assert_value(evaluation.results[7].outcome, 2.0 / 3.0, "slot c-1");
    assert_eq!(
        evaluation.results[2].outcome,
        no_value(NoValueReason::NotObservableYet),
        "coach_retention_variance"
    );
}
