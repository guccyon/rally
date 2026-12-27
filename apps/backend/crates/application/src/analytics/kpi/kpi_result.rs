use super::{KpiOutcome, KpiWindow};

/// 要求 1 件の結果。失敗のときも期間を持つ（呼ぶ側が期間を自分で計算しない）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KpiResult {
    pub window: KpiWindow,
    pub outcome: KpiOutcome,
}
