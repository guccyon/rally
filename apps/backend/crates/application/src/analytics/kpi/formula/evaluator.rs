use std::time::SystemTime;

use super::{
    super::{
        AttributeValue, BehaviorEventRecord, KpiScope, KpiWindow, compiled_kpi::CompiledKpi,
        evidence::Evidence,
    },
    Aggregate, BinaryOp, Bindings, Expr, Formula, Function, SECS_PER_DAY, Scalar,
};

/// `first` が「最も早い」を決めるイベントの時刻の属性（events.yaml がすべての行動イベントの必須属性に決めているもの）。
const EVENT_TIME: &str = "occurred_at";
const SECS_PER_HOUR: f64 = 3_600.0;

/// 構文木を行動イベントの写しに当てる評価器（式を Rust・SQL に写さない。KPI ごとの分岐を持たない）。
pub(crate) struct Evaluator<'a> {
    kpis: &'a [CompiledKpi],
    records: &'a [BehaviorEventRecord],
    now: SystemTime,
}

impl<'a> Evaluator<'a> {
    pub(crate) fn new(
        kpis: &'a [CompiledKpi],
        records: &'a [BehaviorEventRecord],
        now: SystemTime,
    ) -> Self {
        Self { kpis, records, now }
    }

    /// 要求 1 件の事実を集める。母集団は `from` のイベントのうち式の `where` と範囲を満たし、
    /// `window_on` の時刻が [start, end) に入る行。
    pub(crate) fn assess(
        &self,
        kpi: &'a CompiledKpi,
        scope: &KpiScope,
        window: KpiWindow,
    ) -> Evidence {
        let formula = &kpi.formula;
        let shifted = formula.max_days_offset() > 0;
        let window_on = kpi.definition.window_on.as_str();
        let mut population = Vec::new();
        let mut pending_after = false;
        for record in self.records.iter().filter(|r| self.admits(formula, r)) {
            if let KpiScope::Equals { attribute, value } = scope
                && record.attributes.get(attribute) != Some(value)
            {
                continue;
            }
            let Some(Scalar::Time(t)) = Bindings::root(&formula.alias, record)
                .attribute(window_on)
                .map(Scalar::from)
            else {
                continue;
            };
            if t >= window.end {
                pending_after |= shifted && self.unobserved(kpi, record, 0);
            } else if t >= window.start {
                population.push(record);
            }
        }
        Evidence::Read {
            population: population.len(),
            pending_after,
            unobserved: population.iter().any(|r| self.unobserved(kpi, r, 0)),
            aggregate: self.aggregate(&formula.body, &formula.alias, &population, 0),
        }
    }

    fn kpi(&self, id: &str) -> Option<&'a CompiledKpi> {
        self.kpis.iter().find(|k| k.definition.id.as_str() == id)
    }

    /// 参照の深さの上限（`variance` が互いを参照し合う定義でも止まる）。
    fn too_deep(&self, depth: usize) -> bool {
        depth > self.kpis.len()
    }

    /// 行が式の母集団（`from <イベント> as <別名> where <条件>`）に入るか。
    fn admits(&self, formula: &Formula, record: &'a BehaviorEventRecord) -> bool {
        record.name == formula.event
            && formula.filter.as_ref().is_none_or(|f| {
                self.scalar(f, &Bindings::root(&formula.alias, record))
                    .is_true()
            })
    }

    /// 行の観測が済んでいないか。`<母集団の別名>.属性 + days(n)` が集計した時刻より後なら済んでいない。
    /// `variance` の参照先の式の組も、同じ行で見る。
    fn unobserved(&self, kpi: &CompiledKpi, record: &'a BehaviorEventRecord, depth: usize) -> bool {
        if self.too_deep(depth) {
            return false;
        }
        let bindings = Bindings::root(&kpi.formula.alias, record);
        let own = kpi
            .formula
            .observation_offsets()
            .into_iter()
            .any(
                |(path, n)| match bindings.attribute(path).map(Scalar::from) {
                    Some(Scalar::Time(t)) => match Scalar::shifted(t, (n * SECS_PER_DAY) as f64) {
                        Scalar::Time(done) => done > self.now,
                        _ => true,
                    },
                    _ => false,
                },
            );
        own || kpi
            .formula
            .variance_refs()
            .into_iter()
            .filter_map(|id| self.kpi(id))
            .any(|target| self.unobserved(target, record, depth + 1))
    }

    /// 母集団（または群）の行に本体の式を当てた集計。
    fn aggregate(
        &self,
        expr: &Expr,
        alias: &str,
        rows: &[&'a BehaviorEventRecord],
        depth: usize,
    ) -> Aggregate {
        let per_row = |e: &Expr| -> Vec<Scalar<'a>> {
            rows.iter()
                .map(|r| self.scalar(e, &Bindings::root(alias, r)))
                .collect()
        };
        match expr {
            Expr::Call { function, args } => match (function, args.as_slice()) {
                (Function::Ratio, [cond]) if !rows.is_empty() => {
                    let hits = per_row(cond).into_iter().filter(|s| s.is_true()).count();
                    Aggregate::Value(hits as f64 / rows.len() as f64)
                }
                (Function::Avg | Function::Median, [e]) => {
                    let values: Vec<f64> = per_row(e)
                        .into_iter()
                        .filter_map(Scalar::as_number)
                        .collect();
                    if *function == Function::Avg {
                        Aggregate::mean(&values)
                    } else {
                        Aggregate::median(&values)
                    }
                }
                _ => Aggregate::NoTarget,
            },
            Expr::Variance {
                kpi,
                key,
                min_count,
            } => self.variance(kpi, key, *min_count, alias, rows, depth),
            Expr::Number(n) => Aggregate::Value(*n),
            Expr::Neg(e) => self
                .aggregate(e, alias, rows, depth)
                .zip(Aggregate::Value(0.0), |v, _| -v),
            Expr::Binary { op, left, right } => {
                let l = self.aggregate(left, alias, rows, depth);
                let r = self.aggregate(right, alias, rows, depth);
                match op {
                    BinaryOp::Add => l.zip(r, |a, b| a + b),
                    BinaryOp::Sub => l.zip(r, |a, b| a - b),
                    BinaryOp::Mul => l.zip(r, |a, b| a * b),
                    BinaryOp::Div => l.zip(r, |a, b| a / b),
                    _ => Aggregate::NoTarget,
                }
            }
            _ => Aggregate::NoTarget,
        }
    }

    /// `variance(<KPI> by <キー> having count >= n)`: 行をキーで群に分け、n 行以上の群ごとに参照先の KPI を
    /// その群の行で集計し、値の母分散をとる。
    fn variance(
        &self,
        kpi: &str,
        key: &str,
        min_count: u64,
        alias: &str,
        rows: &[&'a BehaviorEventRecord],
        depth: usize,
    ) -> Aggregate {
        let Some(target) = self.kpi(kpi).filter(|_| !self.too_deep(depth)) else {
            return Aggregate::NoTarget;
        };
        let mut groups: Vec<(Scalar<'a>, Vec<&'a BehaviorEventRecord>)> = Vec::new();
        for &record in rows {
            let Some(k) = Bindings::root(alias, record)
                .attribute(key)
                .map(Scalar::from)
            else {
                continue;
            };
            match groups.iter_mut().find(|(g, _)| *g == k) {
                Some((_, members)) => members.push(record),
                None => groups.push((k, vec![record])),
            }
        }
        groups.retain(|(_, members)| members.len() as u64 >= min_count);
        if groups.is_empty() {
            return Aggregate::BelowGroupMinimum;
        }
        let values: Vec<f64> = groups
            .into_iter()
            .filter_map(|(_, members)| {
                let members: Vec<_> = members
                    .into_iter()
                    .filter(|r| self.admits(&target.formula, r))
                    .collect();
                match self.aggregate(
                    &target.formula.body,
                    &target.formula.alias,
                    &members,
                    depth + 1,
                ) {
                    Aggregate::Value(v) => Some(v),
                    _ => None,
                }
            })
            .collect();
        Aggregate::population_variance(&values)
    }

    /// `event` の行のうち、`alias` に束縛して `filter` を満たすもの。
    fn matching<'c>(
        &'c self,
        event: &'c str,
        alias: &'c str,
        filter: Option<&'c Expr>,
        bindings: &'c Bindings<'a, '_>,
    ) -> impl Iterator<Item = &'a BehaviorEventRecord> + 'c {
        self.records.iter().filter(move |r| {
            r.name == event
                && filter.is_none_or(|f| self.scalar(f, &bindings.bind(alias, r)).is_true())
        })
    }

    /// 1 行（束縛）に式を当てた値。
    fn scalar(&self, expr: &Expr, bindings: &Bindings<'a, '_>) -> Scalar<'a> {
        match expr {
            Expr::Number(n) => Scalar::number(*n),
            Expr::Bool(b) => Scalar::Bool(*b),
            Expr::Now => Scalar::Time(self.now),
            Expr::Path(path) => bindings.attribute(path).map_or(Scalar::Null, Scalar::from),
            Expr::Not(e) => match self.scalar(e, bindings) {
                Scalar::Bool(b) => Scalar::Bool(!b),
                _ => Scalar::Null,
            },
            Expr::Neg(e) => match self.scalar(e, bindings) {
                Scalar::Number(n) => Scalar::Number(-n),
                Scalar::Span(s) => Scalar::Span(-s),
                _ => Scalar::Null,
            },
            Expr::Binary { op, left, right } => self.binary(*op, left, right, bindings),
            Expr::Exists {
                event,
                alias,
                filter,
            } => Scalar::Bool(
                self.matching(event, alias, filter.as_deref(), bindings)
                    .next()
                    .is_some(),
            ),
            Expr::First {
                value,
                event,
                alias,
                filter,
            } => self
                .matching(event, alias, filter.as_deref(), bindings)
                .filter_map(|r| match r.attributes.get(EVENT_TIME) {
                    Some(&AttributeValue::Time(t)) => Some((t, r)),
                    _ => None,
                })
                .min_by_key(|(t, _)| *t)
                .map_or(Scalar::Null, |(_, r)| {
                    self.scalar(value, &bindings.bind(alias, r))
                }),
            Expr::Variance { .. } => Scalar::Null,
            Expr::Call { function, args } => {
                let values: Vec<Scalar<'a>> =
                    args.iter().map(|a| self.scalar(a, bindings)).collect();
                call(*function, &values)
            }
        }
    }

    /// 二項演算。`and`・`or` は 3 値（`Null` は不明）で、左で決まれば右を評価しない。
    fn binary(
        &self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        bindings: &Bindings<'a, '_>,
    ) -> Scalar<'a> {
        let l = self.scalar(left, bindings);
        match op {
            BinaryOp::And | BinaryOp::Or => {
                let decisive = Scalar::Bool(op == BinaryOp::Or);
                if l == decisive {
                    return decisive;
                }
                match (l, self.scalar(right, bindings)) {
                    (_, r) if r == decisive => decisive,
                    (Scalar::Bool(_), Scalar::Bool(_)) => Scalar::Bool(op == BinaryOp::And),
                    _ => Scalar::Null,
                }
            }
            BinaryOp::Eq
            | BinaryOp::Ne
            | BinaryOp::Lt
            | BinaryOp::Le
            | BinaryOp::Gt
            | BinaryOp::Ge => Scalar::compare(op, l, self.scalar(right, bindings)),
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div => {
                Scalar::arithmetic(op, l, self.scalar(right, bindings))
            }
        }
    }
}

/// 1 行に当てる関数。集計の関数（ratio・avg・median）は行の値にならないので `Null`。
fn call<'a>(function: Function, args: &[Scalar<'a>]) -> Scalar<'a> {
    match (function, args) {
        (Function::Clamp, [Scalar::Number(x), Scalar::Number(lo), Scalar::Number(hi)]) => {
            Scalar::number(x.max(*lo).min(*hi))
        }
        (Function::Max, [Scalar::Number(a), Scalar::Number(b)]) => Scalar::number(a.max(*b)),
        (Function::Coalesce, [Scalar::Null, b]) => *b,
        (Function::Coalesce, [a, _]) => *a,
        (Function::HoursBetween, [Scalar::Time(a), Scalar::Time(b)]) => {
            Scalar::number(Scalar::seconds_between(*a, *b) / SECS_PER_HOUR)
        }
        (Function::DaysBetween, [Scalar::Time(a), Scalar::Time(b)]) => {
            Scalar::number(Scalar::seconds_between(*a, *b) / SECS_PER_DAY as f64)
        }
        (Function::Days, [Scalar::Number(n)]) => Scalar::Span(n * SECS_PER_DAY as f64),
        _ => Scalar::Null,
    }
}
