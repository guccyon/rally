//! KPI 評価（`specs/analytics/kpi.yaml` の式を backend の 1 か所で評価する）の公開の型とポート。
//! 方式は docs/adr/0017-kpi-semantic-layer-evaluator.md。
//!
//! `KpiCatalog::parse`（式の構文解析）と `window`（期間）は入っている（t-321・c2。字句・構文の型は `formula` の下で
//! `pub(crate)`）。`KpiCatalog::evaluate`・`EvaluateKpis::run` は t-322（c3）で本体を入れる（それまで `todo!`）。
//! どこからも呼ばない。

mod attribute_value;
mod behavior_event_log;
mod behavior_event_log_error;
mod behavior_event_record;
mod behavior_event_snapshot;
mod compiled_kpi;
mod evaluate_kpis;
#[expect(dead_code, reason = "構文木の全体は t-322 の評価器が読む")]
mod formula;
mod kpi_catalog;
mod kpi_definition;
mod kpi_definition_error;
mod kpi_evaluation;
mod kpi_id;
mod kpi_outcome;
mod kpi_period;
mod kpi_request;
mod kpi_result;
mod kpi_scope;
mod kpi_window;
mod no_value_reason;
mod unknown_kpi;

pub use attribute_value::AttributeValue;
pub use behavior_event_log::BehaviorEventLog;
pub use behavior_event_log_error::BehaviorEventLogError;
pub use behavior_event_record::BehaviorEventRecord;
pub use behavior_event_snapshot::BehaviorEventSnapshot;
pub use evaluate_kpis::EvaluateKpis;
pub use kpi_catalog::KpiCatalog;
pub use kpi_definition::KpiDefinition;
pub use kpi_definition_error::KpiDefinitionError;
pub use kpi_evaluation::KpiEvaluation;
pub use kpi_id::KpiId;
pub use kpi_outcome::KpiOutcome;
pub use kpi_period::KpiPeriod;
pub use kpi_request::KpiRequest;
pub use kpi_result::KpiResult;
pub use kpi_scope::KpiScope;
pub use kpi_window::KpiWindow;
pub use no_value_reason::NoValueReason;
pub use unknown_kpi::UnknownKpi;
