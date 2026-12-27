use super::KpiId;

/// `specs/analytics/kpi.yaml` の 1 項目。フィールドは yaml の項目と 1 対 1（読み込みは infra が行う。t-323）。
#[derive(Debug, Clone, PartialEq)]
pub struct KpiDefinition {
    pub id: KpiId,
    pub ja: String,
    pub north_star: bool,
    pub formula: String,
    pub inputs: Vec<String>,
    pub window: String,
    pub window_on: String,
    pub direction: String,
    pub note: Option<String>,
}
