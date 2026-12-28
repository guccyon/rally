use super::{BehaviorEventLog, BehaviorEventSnapshot, KpiCatalog, KpiEvaluation, KpiRequest};
use crate::clock::Clock;

/// 要求をまとめて評価するユースケース。行動イベントを `L` から読み、`C` の時刻を評価の時刻にする。
pub struct EvaluateKpis<L, C> {
    log: L,
    catalog: KpiCatalog,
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

    /// 要求と同じ順に結果を返す。評価の時刻（`computed_at`）は `C` の時刻。読めないときは要求ごとに
    /// [`KpiCatalog::window`] の期間と `Failed` を返す（呼ぶ側が期間を計算しない）。
    pub async fn run(&self, requests: Vec<KpiRequest>) -> KpiEvaluation {
        let computed_at = self.clock.now();
        let names = self.catalog.input_events(&requests);
        let results = match self.log.events(&names, computed_at).await {
            Ok(records) => {
                let snapshot = BehaviorEventSnapshot::new(records);
                requests
                    .iter()
                    .map(|r| self.catalog.evaluate(&snapshot, r, computed_at))
                    .collect()
            }
            Err(_) => requests
                .iter()
                .map(|r| self.catalog.unreadable(r, computed_at))
                .collect(),
        };
        KpiEvaluation {
            computed_at,
            results,
        }
    }
}
