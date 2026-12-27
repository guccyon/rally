/// 値が出ない理由（契約の `reason` から `unavailable` を除いたもの。`unavailable` は [`KpiOutcome::Failed`](super::KpiOutcome::Failed)）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoValueReason {
    NoPopulation,
    BelowGroupMinimum,
    NotObservableYet,
}
