//! kpi.yaml の `formula` の書き方（specs/analytics/kpi.yaml 9〜21 行）を読む字句解析・構文解析。
//! 式の意味づけ（評価）はここに無い。構文木を [`KpiCatalog`](super::KpiCatalog) が持ち、評価器が読む（t-322）。

mod binary_op;
mod expr;
mod function;
mod lexer;
mod parser;
mod token;

use std::collections::BTreeSet;

pub(crate) use binary_op::BinaryOp;
pub(crate) use expr::Expr;
pub(crate) use function::Function;
use parser::Parser;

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

    /// 自身の式にある `<名前> + days(n)` の n の最大（無ければ 0）。`now` に対する `now + days(n)` も同じに数える。
    pub(crate) fn max_days_offset(&self) -> u64 {
        let mut max = 0;
        self.walk(&mut |e| {
            if let Expr::Binary {
                op: BinaryOp::Add,
                left,
                right,
            } = e
                && matches!(**left, Expr::Path(_) | Expr::Now)
                && let Expr::Call {
                    function: Function::Days,
                    args,
                } = &**right
                && let [Expr::Number(n)] = args.as_slice()
                && n.is_finite()
                && *n > 0.0
            {
                max = max.max(n.ceil() as u64);
            }
        });
        max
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
    fn variance_の参照先を集める() {
        let f = Formula::parse("from a.b as f\nvariance(k1 by f.c having count >= 5)").unwrap();
        assert_eq!(f.variance_refs(), BTreeSet::from(["k1"]));
    }
}
