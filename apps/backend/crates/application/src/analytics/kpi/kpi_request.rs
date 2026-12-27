use super::{KpiId, KpiPeriod, KpiScope};

/// 評価の要求 1 件。
#[derive(Debug, Clone, PartialEq)]
pub struct KpiRequest {
    pub kpi: KpiId,
    pub period: KpiPeriod,
    pub scope: KpiScope,
}
