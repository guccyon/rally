use super::NoValueReason;

/// 評価の結果。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KpiOutcome {
    Value(f64),
    NoValue(NoValueReason),
    /// 行動イベントが読めなかった（契約の `unavailable`）。
    Failed,
}
