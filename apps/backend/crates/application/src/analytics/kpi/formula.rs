//! kpi.yaml の `formula` の書き方（specs/analytics/kpi.yaml 9〜21 行）を読む字句解析・構文解析。
//! 構文木は [`KpiCatalog`](super::KpiCatalog) が持ち、[`Evaluator`] が行動イベントの行に当てて評価する（t-322）。

mod aggregate;
mod binary_op;
mod bindings;
mod evaluator;
mod expr;
mod function;
mod lexer;
mod parser;
mod scalar;
mod token;

use std::collections::BTreeSet;

pub(crate) use aggregate::Aggregate;
pub(crate) use binary_op::BinaryOp;
pub(crate) use bindings::Bindings;
pub(crate) use evaluator::Evaluator;
pub(crate) use expr::Expr;
pub(crate) use function::Function;
use parser::Parser;
pub(crate) use scalar::Scalar;

/// 1 日の秒数（`days(n)`・`days_between`・期間の日数の換算）。
pub(crate) const SECS_PER_DAY: u64 = 86_400;

/// 構文解析した式 1 本。母集団（`from <イベント> as <別名> [where <条件>]`）と本体の式。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Formula {
    pub(crate) event: String,
    pub(crate) alias: String,
    pub(crate) filter: Option<Expr>,
    pub(crate) body: Expr,
}

impl Formula {
    pub(crate) fn parse(source: &str) -> Result<Self, String> {
        Parser::parse_formula(source)
    }

    fn walk<'a>(&'a self, visit: &mut impl FnMut(&'a Expr)) {
        if let Some(filter) = &self.filter {
            filter.walk(visit);
        }
        self.body.walk(visit);
    }

    /// `variance(<KPI の id> by …)` が参照する KPI の id。
    pub(crate) fn variance_refs(&self) -> BTreeSet<&str> {
        let mut refs = BTreeSet::new();
        self.walk(&mut |e| {
            if let Expr::Variance { kpi, .. } = e {
                refs.insert(kpi.as_str());
            }
        });
        refs
    }

    /// 母集団・exists・first が読むイベントの名前。
    pub(crate) fn event_names(&self) -> BTreeSet<&str> {
        let mut names = BTreeSet::from([self.event.as_str()]);
        self.walk(&mut |e| {
            if let Expr::Exists { event, .. } | Expr::First { event, .. } = e {
                names.insert(event.as_str());
            }
        });
        names
    }

    /// 自身の式にある `別名.属性 + days(n)`（window_on の式）の n の最大（無ければ 0）。
    /// 別名は母集団の別名か exists/first の別名。`now + days(n)` や `.` の無い名前は数えない。
    pub(crate) fn max_days_offset(&self) -> u64 {
        self.days_offsets()
            .into_iter()
            .map(|(_, n)| n)
            .max()
            .unwrap_or(0)
    }

    /// 母集団の行の観測が済む時刻を決める `<母集団の別名>.属性 + days(n)` の組（属性の道・n）。
    /// 行ごとに、どの組でも `属性 + days(n)` が集計した時刻を過ぎていれば観測済み。
    pub(crate) fn observation_offsets(&self) -> Vec<(&str, u64)> {
        self.days_offsets()
            .into_iter()
            .filter(|(path, _)| {
                path.split_once('.')
                    .is_some_and(|(head, _)| head == self.alias)
            })
            .collect()
    }

    /// `別名.属性 + days(n)`（n > 0。別名は母集団か exists/first のもの）の属性の道と n（切り上げ）。
    fn days_offsets(&self) -> Vec<(&str, u64)> {
        let mut aliases: BTreeSet<&str> = BTreeSet::from([self.alias.as_str()]);
        self.walk(&mut |e| {
            if let Expr::Exists { alias, .. } | Expr::First { alias, .. } = e {
                aliases.insert(alias.as_str());
            }
        });
        let mut offsets = Vec::new();
        self.walk(&mut |e| {
            if let Expr::Binary {
                op: BinaryOp::Add,
                left,
                right,
            } = e
                && let Expr::Path(path) = &**left
                && path
                    .split_once('.')
                    .is_some_and(|(head, _)| aliases.contains(head))
                && let Expr::Call {
                    function: Function::Days,
                    args,
                } = &**right
                && let [Expr::Number(n)] = args.as_slice()
                && n.is_finite()
                && *n > 0.0
            {
                offsets.push((path.as_str(), n.ceil() as u64));
            }
        });
        offsets
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ずらしは_別名_属性_プラス_days_の_n_の最大() {
        let f = Formula::parse(
            "from a.b as f\nratio(exists(c.d as x where x.t >= f.t + days(30) and x.t < f.t + days(60)))",
        )
        .unwrap();
        assert_eq!(f.max_days_offset(), 60);
    }

    #[test]
    fn ずらしが無ければ_0() {
        let f = Formula::parse("from a.b as f\navg(f.v)").unwrap();
        assert_eq!(f.max_days_offset(), 0);
    }

    #[test]
    fn now_プラス_days_は数えない() {
        let f = Formula::parse("from a.b as f where f.t < now + days(7)\navg(f.v)").unwrap();
        assert_eq!(f.max_days_offset(), 0);
    }

    #[test]
    fn 別名の無い名前_プラス_days_は数えない() {
        let f =
            Formula::parse("from a.b as f where occurred_at + days(7) > f.t\navg(f.v)").unwrap();
        assert_eq!(f.max_days_offset(), 0);
    }

    #[test]
    fn 別名_属性_プラス_days_は最大を取る() {
        let f = Formula::parse(
            "from a.b as f where f.occurred_at + days(30) < now and f.occurred_at + days(60) < now\navg(f.v)",
        )
        .unwrap();
        assert_eq!(f.max_days_offset(), 60);
    }

    #[test]
    fn 観測の組は母集団の別名のものだけ() {
        let f = Formula::parse(
            "from a.b as f\nratio(exists(c.d as x where x.t < x.u + days(9) and x.t >= f.t + days(30)))",
        )
        .unwrap();
        assert_eq!(f.observation_offsets(), vec![("f.t", 30)]);
        assert_eq!(f.max_days_offset(), 30);
    }

    #[test]
    fn 読むイベントは母集団と_exists_first_のもの() {
        let f = Formula::parse(
            "from a.b as f\nmedian(coalesce(first(x.t for c.d as x where x.k = f.k), 0) + ratio(exists(e.f as y)))",
        )
        .unwrap();
        assert_eq!(f.event_names(), BTreeSet::from(["a.b", "c.d", "e.f"]));
    }

    #[test]
    fn variance_の参照先を集める() {
        let f = Formula::parse("from a.b as f\nvariance(k1 by f.c having count >= 5)").unwrap();
        assert_eq!(f.variance_refs(), BTreeSet::from(["k1"]));
    }
}
