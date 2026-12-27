use super::{KpiDefinition, formula::Formula};

/// 構文解析を終えた KPI 1 件。定義・構文木・期間の日数。
#[derive(Debug, Clone)]
pub(crate) struct CompiledKpi {
    pub(crate) definition: KpiDefinition,
    pub(crate) formula: Formula,
    /// `definition.window`（`30d`）の日数。
    pub(crate) window_days: u64,
}
