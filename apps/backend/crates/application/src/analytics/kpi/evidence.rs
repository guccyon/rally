use super::{KpiOutcome, NoValueReason, formula::Aggregate};

/// 1 件の要求について評価器が集めた事実。[`Evidence::outcome`] が値か reason を決める唯一の場所
/// （docs/adr/0017-kpi-semantic-layer-evaluator.md の ①〜⑥ の順）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Evidence {
    /// 行動イベントが読めなかった（または定義に無い KPI で評価できない）。
    Unreadable,
    Read {
        /// 期間の母集団の行の数（式の `where` と要求の範囲で絞った後）。
        population: usize,
        /// 期間のずらしがある KPI で、期間の後に観測が済んでいない母集団の行がある。
        pending_after: bool,
        /// 期間の母集団に観測が済んでいない行がある。
        unobserved: bool,
        /// 本体の式の集計。
        aggregate: Aggregate,
    },
}

impl Evidence {
    pub(crate) fn outcome(&self) -> KpiOutcome {
        use NoValueReason::{BelowGroupMinimum, NoPopulation, NotObservableYet};
        let Self::Read {
            population,
            pending_after,
            unobserved,
            aggregate,
        } = *self
        else {
            // ① unavailable
            return KpiOutcome::Failed;
        };
        let reason = if population == 0 {
            // ② 母集団が 0 行（ずらしがあり期間の後に観測待ちの行があれば観測待ち）
            if pending_after {
                NotObservableYet
            } else {
                NoPopulation
            }
        } else if unobserved {
            // ③ 観測が済んでいない行がある
            NotObservableYet
        } else {
            match aggregate {
                // ④ 下限を満たす群が無い
                Aggregate::BelowGroupMinimum => BelowGroupMinimum,
                // ⑤ 母集団はあるが集計の対象が 0 件
                Aggregate::NoTarget => NotObservableYet,
                // ⑥ 値
                Aggregate::Value(v) => return KpiOutcome::Value(v),
            }
        };
        KpiOutcome::NoValue(reason)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(
        population: usize,
        pending_after: bool,
        unobserved: bool,
        aggregate: Aggregate,
    ) -> KpiOutcome {
        Evidence::Read {
            population,
            pending_after,
            unobserved,
            aggregate,
        }
        .outcome()
    }

    #[test]
    fn 読めなければ_failed() {
        assert_eq!(Evidence::Unreadable.outcome(), KpiOutcome::Failed);
    }

    #[test]
    fn 母集団が_0_行なら期間の後の観測待ちの有無で決まる() {
        let all = Aggregate::BelowGroupMinimum;
        assert_eq!(
            read(0, false, true, all),
            KpiOutcome::NoValue(NoValueReason::NoPopulation)
        );
        assert_eq!(
            read(0, true, true, all),
            KpiOutcome::NoValue(NoValueReason::NotObservableYet)
        );
    }

    #[test]
    fn 観測待ちは下限より先で_下限と対象_0_件は集計の結果で分かれる() {
        let pending = KpiOutcome::NoValue(NoValueReason::NotObservableYet);
        assert_eq!(read(3, false, true, Aggregate::BelowGroupMinimum), pending);
        assert_eq!(
            read(3, false, false, Aggregate::BelowGroupMinimum),
            KpiOutcome::NoValue(NoValueReason::BelowGroupMinimum)
        );
        assert_eq!(read(3, false, false, Aggregate::NoTarget), pending);
        assert_eq!(
            read(3, true, false, Aggregate::Value(0.5)),
            KpiOutcome::Value(0.5)
        );
    }
}
