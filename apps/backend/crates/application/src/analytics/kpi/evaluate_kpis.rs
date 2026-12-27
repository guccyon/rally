use super::{BehaviorEventLog, KpiCatalog, KpiEvaluation, KpiRequest};
use crate::clock::Clock;

/// 要求をまとめて評価するユースケース。行動イベントを `L` から読み、`C` の時刻を評価の時刻にする。
pub struct EvaluateKpis<L, C> {
    #[expect(dead_code, reason = "t-322 で読む")]
    log: L,
    #[expect(dead_code, reason = "t-322 で読む")]
    catalog: KpiCatalog,
    #[expect(dead_code, reason = "t-322 で読む")]
    clock: C,
}

impl<L, C> EvaluateKpis<L, C>
where
    L: BehaviorEventLog,
    C: Clock,
{
    pub fn new(log: L, catalog: KpiCatalog, clock: C) -> Self {
        Self {
            log,
            catalog,
            clock,
        }
    }

    /// 要求と同じ順に結果を返す。読めないときは要求ごとに期間と `Failed` を返す。本体は t-322（c3）で入れる。
    pub async fn run(&self, _requests: Vec<KpiRequest>) -> KpiEvaluation {
        todo!("t-322（c3）で入れる")
    }
}
