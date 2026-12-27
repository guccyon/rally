//! KPI 評価の公開の型・ポートのスケルトン（t-320・t-259 c1）の形を固める試験。
//!
//! 型・フィールド・derive・シグネチャは、`application::analytics::kpi` の定義（docs/adr/0017-kpi-semantic-layer-evaluator.md の「公開の口」）のとおり。
//! 定義がずれるとコンパイルが落ちる（網羅の match・関数ポインタの型注釈・trait 境界）。
//!
//! 本体が `todo!` の `KpiCatalog::evaluate` と `EvaluateKpis::run` は、ここでは実行しない
//! （シグネチャをコンパイルで固めるだけ。中身の試験は t-322 が足す。`parse`・`window` は kpi_evaluation.rs）。
//! repo の外のファイル・DB・`specs/analytics/kpi.yaml` は読まない。

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    error::Error,
    fmt::{Debug, Display},
    future::Future,
    io,
    time::{Duration, SystemTime},
};

use application::analytics::kpi::{
    AttributeValue, BehaviorEventLog, BehaviorEventLogError, BehaviorEventRecord,
    BehaviorEventSnapshot, EvaluateKpis, KpiCatalog, KpiDefinition, KpiDefinitionError,
    KpiEvaluation, KpiId, KpiOutcome, KpiPeriod, KpiRequest, KpiResult, KpiScope, KpiWindow,
    NoValueReason, UnknownKpi,
};
use application::clock::Clock;

fn at(secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
}

fn window(start: u64, end: u64) -> KpiWindow {
    KpiWindow {
        start: at(start),
        end: at(end),
    }
}

fn record(name: &str, attributes: &[(&str, AttributeValue)]) -> BehaviorEventRecord {
    BehaviorEventRecord {
        name: name.to_owned(),
        attributes: attributes
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect::<BTreeMap<_, _>>(),
    }
}

fn request(kpi: &str, period: KpiPeriod, scope: KpiScope) -> KpiRequest {
    KpiRequest {
        kpi: KpiId::new(kpi),
        period,
        scope,
    }
}

fn assert_debug_clone_eq<T: Debug + Clone + PartialEq>(value: &T) {
    let copy = value.clone();
    assert_eq!(value, &copy);
    assert!(!format!("{value:?}").is_empty());
}

fn assert_send<T: Send>(_: &T) {}

fn assert_error<E: Error>(error: &E) {
    assert!(
        !error.to_string().is_empty(),
        "Display が空: 利用者向けの文は呼ぶ側が決めるが、空では原因が読めない"
    );
}

// ---------------------------------------------------------------------------
// (1) 公開のフィールドで組み立てられる・往復する
// ---------------------------------------------------------------------------

#[test]
fn kpi_id_は_new_と_as_str_で往復する() {
    assert_eq!(
        KpiId::new("first_lesson_retention_1m").as_str(),
        "first_lesson_retention_1m"
    );
    assert_eq!(KpiId::new(String::from("x")).as_str(), "x");
    // 検証はしない（存在しない id は KpiCatalog が UnknownKpi で返す）。空でも作れ、そのまま返る。
    assert_eq!(KpiId::new("").as_str(), "");
}

#[test]
fn kpi_id_は_等しさと順序とハッシュを持つ() {
    assert_eq!(KpiId::new("a"), KpiId::new("a"));
    assert_ne!(KpiId::new("a"), KpiId::new("b"));
    assert!(KpiId::new("a") < KpiId::new("b"));
    let ordered: BTreeSet<KpiId> = [KpiId::new("b"), KpiId::new("a"), KpiId::new("a")]
        .into_iter()
        .collect();
    assert_eq!(
        ordered.iter().map(KpiId::as_str).collect::<Vec<_>>(),
        ["a", "b"]
    );
    let hashed: HashSet<KpiId> = [KpiId::new("a"), KpiId::new("a")].into_iter().collect();
    assert_eq!(hashed.len(), 1);
}

#[test]
fn kpi_definition_は_kpi_yaml_の項目と_1_対_1_のフィールドで組み立てられる() {
    let with_note = KpiDefinition {
        id: KpiId::new("days_to_first_lesson"),
        ja: "初回レッスンまでの日数".to_owned(),
        north_star: false,
        formula: "avg(l.occurred_at - t.occurred_at)".to_owned(),
        inputs: vec!["trial.booked".to_owned(), "lesson.completed".to_owned()],
        window: "30d".to_owned(),
        window_on: "t.occurred_at".to_owned(),
        direction: "down".to_owned(),
        note: Some("備考".to_owned()),
    };
    let without_note = KpiDefinition {
        note: None,
        ..with_note.clone()
    };
    assert_eq!(with_note.id.as_str(), "days_to_first_lesson");
    assert!(!with_note.north_star);
    assert_eq!(with_note.inputs.len(), 2);
    assert_eq!(with_note, with_note.clone());
    assert_ne!(with_note, without_note);
    assert_eq!(without_note.note, None);
    assert!(!format!("{with_note:?}").is_empty());
}

#[test]
fn kpi_request_は_すべての範囲と_equals_の範囲を公開のフィールドで組み立てられる() {
    let all = request("a", KpiPeriod::Current, KpiScope::All);
    assert_eq!(all.kpi.as_str(), "a");
    assert_eq!(all.period, KpiPeriod::Current);
    assert_eq!(all.scope, KpiScope::All);

    let equals = request(
        "a",
        KpiPeriod::Previous,
        KpiScope::Equals {
            attribute: "sport".to_owned(),
            value: AttributeValue::Text("tennis".to_owned()),
        },
    );
    match &equals.scope {
        KpiScope::Equals { attribute, value } => {
            assert_eq!(attribute, "sport");
            assert_eq!(value, &AttributeValue::Text("tennis".to_owned()));
        }
        KpiScope::All => panic!("Equals で組み立てたのに All になった"),
    }
    assert_ne!(all, equals);
    // 範囲の中身が違えば別の要求（属性・値のどちらも比べる）
    let other_value = request(
        "a",
        KpiPeriod::Previous,
        KpiScope::Equals {
            attribute: "sport".to_owned(),
            value: AttributeValue::Text("golf".to_owned()),
        },
    );
    let other_attribute = request(
        "a",
        KpiPeriod::Previous,
        KpiScope::Equals {
            attribute: "level".to_owned(),
            value: AttributeValue::Text("tennis".to_owned()),
        },
    );
    assert_ne!(equals, other_value);
    assert_ne!(equals, other_attribute);
}

#[test]
fn kpi_window_と_kpi_result_と_kpi_evaluation_を公開のフィールドで組み立てられる() {
    let w = window(100, 200);
    assert_eq!(w.start, at(100));
    assert_eq!(w.end, at(200));
    let copied = w; // Copy
    assert_eq!(w, copied);

    let result = KpiResult {
        window: w,
        outcome: KpiOutcome::Value(0.5),
    };
    assert_eq!(result.window, w);
    assert_eq!(result.outcome, KpiOutcome::Value(0.5));
    let copied = result; // Copy
    assert_eq!(result, copied);

    let evaluation = KpiEvaluation {
        computed_at: at(300),
        results: vec![
            result,
            KpiResult {
                window: window(0, 100),
                outcome: KpiOutcome::Failed,
            },
        ],
    };
    assert_eq!(evaluation.computed_at, at(300));
    // 要求と同じ順に並ぶ（順序は意味を持つので、並べ替えれば別の値）
    let reversed = KpiEvaluation {
        computed_at: evaluation.computed_at,
        results: evaluation.results.iter().rev().copied().collect(),
    };
    assert_ne!(evaluation, reversed);
}

#[test]
fn behavior_event_record_は_名前と属性の表を公開のフィールドで組み立てられる() {
    let when = at(42);
    let r = record(
        "lesson.completed",
        &[
            ("coach_id", AttributeValue::Text("c-1".to_owned())),
            ("rating", AttributeValue::Number(4.5)),
            ("first", AttributeValue::Bool(true)),
            ("occurred_at", AttributeValue::Time(when)),
        ],
    );
    assert_eq!(r.name, "lesson.completed");
    assert_eq!(r.attributes.len(), 4);
    assert_eq!(r.attributes["occurred_at"], AttributeValue::Time(when));
    // 属性が空でも作れる
    assert!(record("x", &[]).attributes.is_empty());
}

#[test]
fn behavior_event_snapshot_は_new_と_records_で往復する() {
    let records = vec![
        record("a", &[("n", AttributeValue::Number(1.0))]),
        record("b", &[]),
        record("a", &[("n", AttributeValue::Number(2.0))]),
    ];
    let snapshot = BehaviorEventSnapshot::new(records.clone());
    // 順序も件数も保たれる（重複する名前も潰さない）
    assert_eq!(snapshot.records(), records.as_slice());
    assert_debug_clone_eq(&snapshot);
}

#[test]
fn behavior_event_snapshot_は_空でも作れ_既定値は空() {
    assert!(BehaviorEventSnapshot::new(Vec::new()).records().is_empty());
    assert!(BehaviorEventSnapshot::default().records().is_empty());
    assert_eq!(
        BehaviorEventSnapshot::default(),
        BehaviorEventSnapshot::new(Vec::new())
    );
}

// ---------------------------------------------------------------------------
// (2) 網羅の match（ワイルドカード無し。変種が増減・改名されるとコンパイルが落ちる）
// ---------------------------------------------------------------------------

fn period_label(period: KpiPeriod) -> &'static str {
    match period {
        KpiPeriod::Current => "current",
        KpiPeriod::Previous => "previous",
    }
}

fn scope_label(scope: &KpiScope) -> &'static str {
    match scope {
        KpiScope::All => "all",
        KpiScope::Equals {
            attribute: _,
            value: _,
        } => "equals",
    }
}

fn reason_label(reason: NoValueReason) -> &'static str {
    match reason {
        NoValueReason::NoPopulation => "no_population",
        NoValueReason::BelowGroupMinimum => "below_group_minimum",
        NoValueReason::NotObservableYet => "not_observable_yet",
    }
}

fn outcome_label(outcome: KpiOutcome) -> &'static str {
    match outcome {
        KpiOutcome::Value(_) => "value",
        KpiOutcome::NoValue(reason) => reason_label(reason),
        KpiOutcome::Failed => "failed",
    }
}

fn attribute_label(value: &AttributeValue) -> &'static str {
    match value {
        AttributeValue::Text(_) => "text",
        AttributeValue::Number(_) => "number",
        AttributeValue::Bool(_) => "bool",
        AttributeValue::Time(_) => "time",
    }
}

#[test]
fn 列挙の変種は_網羅の_match_で_ずれずに区別できる() {
    assert_eq!(period_label(KpiPeriod::Current), "current");
    assert_eq!(period_label(KpiPeriod::Previous), "previous");

    assert_eq!(scope_label(&KpiScope::All), "all");
    assert_eq!(
        scope_label(&KpiScope::Equals {
            attribute: "a".to_owned(),
            value: AttributeValue::Bool(false),
        }),
        "equals"
    );

    assert_eq!(outcome_label(KpiOutcome::Value(0.0)), "value");
    assert_eq!(outcome_label(KpiOutcome::Failed), "failed");
    assert_eq!(
        outcome_label(KpiOutcome::NoValue(NoValueReason::NoPopulation)),
        "no_population"
    );
    assert_eq!(
        outcome_label(KpiOutcome::NoValue(NoValueReason::BelowGroupMinimum)),
        "below_group_minimum"
    );
    assert_eq!(
        outcome_label(KpiOutcome::NoValue(NoValueReason::NotObservableYet)),
        "not_observable_yet"
    );

    assert_eq!(
        attribute_label(&AttributeValue::Text(String::new())),
        "text"
    );
    assert_eq!(attribute_label(&AttributeValue::Number(0.0)), "number");
    assert_eq!(attribute_label(&AttributeValue::Bool(true)), "bool");
    assert_eq!(attribute_label(&AttributeValue::Time(at(0))), "time");
}

#[test]
fn 値と値が出ない理由は_互いに区別される() {
    assert_ne!(KpiOutcome::Value(1.0), KpiOutcome::Value(2.0));
    assert_ne!(KpiOutcome::Value(0.0), KpiOutcome::Failed);
    assert_ne!(
        KpiOutcome::NoValue(NoValueReason::NoPopulation),
        KpiOutcome::NoValue(NoValueReason::NotObservableYet)
    );
    assert_ne!(
        KpiOutcome::NoValue(NoValueReason::BelowGroupMinimum),
        KpiOutcome::Failed
    );
    // 属性値は変種が違えば、中身が見かけ上同じでも別
    assert_ne!(AttributeValue::Number(1.0), AttributeValue::Bool(true));
    assert_ne!(
        AttributeValue::Text("1".to_owned()),
        AttributeValue::Number(1.0)
    );
    assert_ne!(KpiPeriod::Current, KpiPeriod::Previous);
}

// ---------------------------------------------------------------------------
// (3) Debug・Clone・PartialEq
// ---------------------------------------------------------------------------

#[test]
fn 要求と結果と評価と記録は_debug_clone_partial_eq_を持つ() {
    let req = request(
        "a",
        KpiPeriod::Current,
        KpiScope::Equals {
            attribute: "sport".to_owned(),
            value: AttributeValue::Time(at(7)),
        },
    );
    assert_debug_clone_eq(&req);

    let result = KpiResult {
        window: window(1, 2),
        outcome: KpiOutcome::NoValue(NoValueReason::BelowGroupMinimum),
    };
    assert_debug_clone_eq(&result);

    let evaluation = KpiEvaluation {
        computed_at: at(3),
        results: vec![result],
    };
    assert_debug_clone_eq(&evaluation);

    let rec = record("x", &[("k", AttributeValue::Number(1.5))]);
    assert_debug_clone_eq(&rec);

    // clone は元と独立（片方を変えても他方に響かない）
    let mut changed = evaluation.clone();
    changed.results.clear();
    assert_eq!(evaluation.results.len(), 1);
    assert_ne!(evaluation, changed);
}

// ---------------------------------------------------------------------------
// (4) KpiCatalog のシグネチャ（実行しない。代入できなければコンパイルが落ちる）
// ---------------------------------------------------------------------------

#[test]
fn kpi_catalog_の_parse_window_evaluate_のシグネチャが定義のとおり() {
    let _: fn(Vec<KpiDefinition>) -> Result<KpiCatalog, KpiDefinitionError> = KpiCatalog::parse;
    let _: fn(&KpiCatalog, &KpiRequest, SystemTime) -> Result<KpiWindow, UnknownKpi> =
        KpiCatalog::window;
    let _: fn(&KpiCatalog, &BehaviorEventSnapshot, &KpiRequest, SystemTime) -> KpiResult =
        KpiCatalog::evaluate;
}

#[test]
fn kpi_catalog_は_debug_と_clone_を持つ() {
    fn needs<T: Debug + Clone>() {}
    needs::<KpiCatalog>();
}

// ---------------------------------------------------------------------------
// (5) EvaluateKpis の形（generic な関数で固定。呼ばないので todo! は走らない）
// ---------------------------------------------------------------------------

#[allow(dead_code)]
fn pin_evaluate_kpis_new<L: BehaviorEventLog, C: Clock>() {
    let _: fn(L, KpiCatalog, C) -> EvaluateKpis<L, C> = EvaluateKpis::<L, C>::new;
}

/// `run` は `&self` と `Vec<KpiRequest>` を取り、`KpiEvaluation` を返す Future（エラーは返さない）。
#[allow(dead_code)]
fn pin_evaluate_kpis_run<L: BehaviorEventLog, C: Clock>(
    usecase: &EvaluateKpis<L, C>,
    requests: Vec<KpiRequest>,
) -> impl Future<Output = KpiEvaluation> + '_ {
    usecase.run(requests)
}

#[derive(Debug, Clone, Default)]
struct FakeLog {
    records: Vec<BehaviorEventRecord>,
}

impl BehaviorEventLog for FakeLog {
    fn events(
        &self,
        names: &[String],
        until: SystemTime,
    ) -> impl Future<Output = Result<Vec<BehaviorEventRecord>, BehaviorEventLogError>> + Send {
        // 名前と期限で絞る偽物（引数がポート越しに届くことも確かめる）。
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

struct BrokenLog;

impl BehaviorEventLog for BrokenLog {
    async fn events(
        &self,
        _names: &[String],
        _until: SystemTime,
    ) -> Result<Vec<BehaviorEventRecord>, BehaviorEventLogError> {
        Err(BehaviorEventLogError::new("オブジェクトストアが読めない"))
    }
}

#[derive(Debug, Clone, Copy)]
struct FixedClock(SystemTime);

impl Clock for FixedClock {
    fn now(&self) -> SystemTime {
        self.0
    }
}

#[test]
fn evaluate_kpis_は_偽の_log_と_clock_で_trait_境界を満たす() {
    fn bounded<L: BehaviorEventLog, C: Clock>() {}
    bounded::<FakeLog, FixedClock>();
    bounded::<BrokenLog, FixedClock>();
    // 型引数を埋めた形の関数ポインタにできる（new の引数の順は events・catalog・clock）
    let _: fn(FakeLog, KpiCatalog, FixedClock) -> EvaluateKpis<FakeLog, FixedClock> =
        EvaluateKpis::new;
    // 呼ばないが、コンパイルは通る形（実行すると todo! に当たるので走らせない）
    let _ = pin_evaluate_kpis_new::<FakeLog, FixedClock>;
    let _ = pin_evaluate_kpis_run::<FakeLog, FixedClock>;
}

// ---------------------------------------------------------------------------
// (6) BehaviorEventLog ポート・エラー型
// ---------------------------------------------------------------------------

/// ポートの trait の約束として、どんな実装でも `events` の Future は Send。
fn assert_events_future_is_send<L: BehaviorEventLog>(log: &L) {
    let names = vec!["a".to_owned()];
    let future = log.events(&names, SystemTime::UNIX_EPOCH);
    assert_send(&future);
}

#[tokio::test]
async fn 偽の_behavior_event_log_は_events_で固定のレコードを返す() {
    let log = FakeLog {
        records: vec![
            record(
                "lesson.completed",
                &[("occurred_at", AttributeValue::Time(at(10)))],
            ),
            record("booking.cancelled", &[]),
            record(
                "lesson.completed",
                &[("occurred_at", AttributeValue::Time(at(99)))],
            ),
        ],
    };
    assert_events_future_is_send(&log);

    let names = vec!["lesson.completed".to_owned()];
    let future = log.events(&names, at(50));
    assert_send(&future);
    let got = future.await.expect("偽の log は失敗しない");
    // 名前で絞られ、期限より後の行は含まれない（until を越えた先は読まない約束）
    assert_eq!(
        got,
        vec![record(
            "lesson.completed",
            &[("occurred_at", AttributeValue::Time(at(10)))]
        )]
    );

    // 名前が空なら何も返らない（境目）
    let none = log.events(&[], at(50)).await.expect("失敗しない");
    assert!(none.is_empty());
}

#[tokio::test]
async fn 読み出しに失敗する_log_は_behavior_event_log_error_を返す() {
    assert_events_future_is_send(&BrokenLog);
    let names = vec!["a".to_owned()];
    let error = BrokenLog
        .events(&names, at(0))
        .await
        .expect_err("壊れた log は失敗する");
    assert_error(&error);
    assert!(!format!("{error:?}").is_empty());
}

#[test]
fn behavior_event_log_error_は_display_と_error_を持ち_source_を辿れる() {
    let from_str = BehaviorEventLogError::new("読めない");
    assert_error(&from_str);

    let from_string = BehaviorEventLogError::new(String::from("読めない"));
    assert_error(&from_string);

    let cause = io::Error::new(io::ErrorKind::TimedOut, "boom");
    let error = BehaviorEventLogError::new(cause);
    assert_error(&error);
    let source = error
        .source()
        .expect("渡した原因を source で辿れる（握りつぶさない）");
    assert_eq!(source.to_string(), "boom");
    // 原因は io::Error のまま辿れる
    let io_error = source
        .downcast_ref::<io::Error>()
        .expect("原因の型が保たれる");
    assert_eq!(io_error.kind(), io::ErrorKind::TimedOut);

    // dyn Error として扱える（Send + Sync の箱に入れて持ち回れる）
    let boxed: Box<dyn Error + Send + Sync> = Box::new(error);
    assert!(boxed.source().is_some());
}

#[test]
fn unknown_kpi_と_kpi_definition_error_は_display_と_error_を持つ() {
    let unknown = UnknownKpi(KpiId::new("no_such_kpi"));
    assert_eq!(unknown.0.as_str(), "no_such_kpi");
    assert_error(&unknown);
    assert_debug_clone_eq(&unknown);
    assert_eq!(unknown, UnknownKpi(KpiId::new("no_such_kpi")));
    assert_ne!(unknown, UnknownKpi(KpiId::new("other")));
    let _: &dyn Error = &unknown;

    let definition_error = KpiDefinitionError {
        kpi: KpiId::new("broken"),
        detail: "式が読めない".to_owned(),
    };
    assert_eq!(definition_error.kpi.as_str(), "broken");
    assert_eq!(definition_error.detail, "式が読めない");
    assert_error(&definition_error);
    assert_debug_clone_eq(&definition_error);
    let _: &dyn Error = &definition_error;

    fn needs_display<T: Display>() {}
    needs_display::<UnknownKpi>();
    needs_display::<KpiDefinitionError>();
    needs_display::<BehaviorEventLogError>();
}
