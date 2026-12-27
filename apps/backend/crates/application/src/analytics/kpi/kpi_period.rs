/// 評価する期間。`Current` は今の期間、`Previous` はその 1 つ前。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KpiPeriod {
    Current,
    Previous,
}
