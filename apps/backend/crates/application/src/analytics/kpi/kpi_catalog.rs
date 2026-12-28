use std::{
    collections::BTreeSet,
    time::{Duration, SystemTime},
};

use super::{
    BehaviorEventSnapshot, KpiDefinition, KpiDefinitionError, KpiId, KpiPeriod, KpiRequest,
    KpiResult, KpiWindow, UnknownKpi,
    compiled_kpi::CompiledKpi,
    evidence::Evidence,
    formula::{Evaluator, Formula, SECS_PER_DAY},
};

/// 構文を確かめた KPI の定義の集まり。`window`・`evaluate` が評価の 1 か所になる（式を Rust・SQL に写さない）。
#[derive(Debug, Clone)]
pub struct KpiCatalog {
    kpis: Vec<CompiledKpi>,
}

impl KpiCatalog {
    /// 定義の式を構文解析して確かめる。式が読めない・未知の関数・参照先の無い `variance`・読めない `window` は
    /// [`KpiDefinitionError`]（その定義の id つき）。
    pub fn parse(definitions: Vec<KpiDefinition>) -> Result<Self, KpiDefinitionError> {
        let ids: BTreeSet<String> = definitions
            .iter()
            .map(|d| d.id.as_str().to_owned())
            .collect();
        let mut kpis = Vec::with_capacity(definitions.len());
        for definition in definitions {
            let fail = |detail: String| KpiDefinitionError {
                kpi: definition.id.clone(),
                detail,
            };
            let formula = Formula::parse(&definition.formula).map_err(fail)?;
            if let Some(missing) = formula
                .variance_refs()
                .into_iter()
                .find(|r| !ids.contains(*r))
            {
                return Err(fail(format!("variance の参照先の KPI が無い: {missing}")));
            }
            let window_days = parse_window_days(&definition.window).map_err(fail)?;
            kpis.push(CompiledKpi {
                definition,
                formula,
                window_days,
            });
        }
        Ok(Self { kpis })
    }

    /// 要求の期間（純粋。`computed_at` からの暦の計算だけ）。今の期間は `computed_at` から、その KPI 自身の式の
    /// `<名前> + days(n)` の n の最大だけ前に終わる `window` 日間。前の期間はその直前の同じ長さ。
    pub fn window(
        &self,
        request: &KpiRequest,
        computed_at: SystemTime,
    ) -> Result<KpiWindow, UnknownKpi> {
        let kpi = self
            .find(&request.kpi)
            .ok_or_else(|| UnknownKpi(request.kpi.clone()))?;
        Ok(Self::window_of(kpi, request.period, computed_at))
    }

    /// 写しから値か値が出ない理由を求める（純粋）。期間は [`window`](Self::window) と同じ [start, end)。
    /// reason の順は [`Evidence::outcome`] の 1 か所で決める。定義に無い KPI は panic せず、
    /// `computed_at` で始まり終わる期間と `Failed` を返す。
    pub fn evaluate(
        &self,
        snapshot: &BehaviorEventSnapshot,
        request: &KpiRequest,
        computed_at: SystemTime,
    ) -> KpiResult {
        self.judge(request, computed_at, |kpi, window| {
            Evaluator::new(&self.kpis, snapshot.records(), computed_at).assess(
                kpi,
                &request.scope,
                window,
            )
        })
    }

    /// 行動イベントが読めなかったときの結果（期間つきの `Failed`）。
    pub(crate) fn unreadable(&self, request: &KpiRequest, computed_at: SystemTime) -> KpiResult {
        self.judge(request, computed_at, |_, _| Evidence::Unreadable)
    }

    /// 要求の KPI（`variance` の参照先を含む）の式が読むイベントの名前。
    pub(crate) fn input_events(&self, requests: &[KpiRequest]) -> Vec<String> {
        let mut names = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut pending: Vec<&str> = requests.iter().map(|r| r.kpi.as_str()).collect();
        while let Some(id) = pending.pop() {
            if !seen.insert(id) {
                continue;
            }
            if let Some(kpi) = self.kpis.iter().find(|k| k.definition.id.as_str() == id) {
                names.extend(kpi.formula.event_names());
                pending.extend(kpi.formula.variance_refs());
            }
        }
        names.into_iter().map(str::to_owned).collect()
    }

    fn find(&self, id: &KpiId) -> Option<&CompiledKpi> {
        self.kpis.iter().find(|k| k.definition.id == *id)
    }

    fn judge(
        &self,
        request: &KpiRequest,
        computed_at: SystemTime,
        evidence: impl FnOnce(&CompiledKpi, KpiWindow) -> Evidence,
    ) -> KpiResult {
        let Some(kpi) = self.find(&request.kpi) else {
            return KpiResult {
                window: KpiWindow {
                    start: computed_at,
                    end: computed_at,
                },
                outcome: Evidence::Unreadable.outcome(),
            };
        };
        let window = Self::window_of(kpi, request.period, computed_at);
        KpiResult {
            window,
            outcome: evidence(kpi, window).outcome(),
        }
    }

    fn window_of(kpi: &CompiledKpi, period: KpiPeriod, computed_at: SystemTime) -> KpiWindow {
        let days = |n: u64| Duration::from_secs(n.saturating_mul(SECS_PER_DAY));
        let length = days(kpi.window_days);
        let mut end = back(computed_at, days(kpi.formula.max_days_offset()));
        if period == KpiPeriod::Previous {
            end = back(end, length);
        }
        KpiWindow {
            start: back(end, length),
            end,
        }
    }
}

/// `<日数>d`（1 日以上）を日数に読む。
fn parse_window_days(window: &str) -> Result<u64, String> {
    window
        .strip_suffix('d')
        .and_then(|n| n.parse::<u64>().ok())
        .filter(|n| *n > 0)
        .ok_or_else(|| format!("window は <日数>d の書き方（{window:?}）"))
}

/// 引いた時刻（UNIX_EPOCH より前には行かない）。
fn back(t: SystemTime, d: Duration) -> SystemTime {
    t.checked_sub(d).unwrap_or(SystemTime::UNIX_EPOCH)
}
