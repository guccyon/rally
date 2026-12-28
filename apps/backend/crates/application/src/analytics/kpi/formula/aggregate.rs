/// 母集団（または群）に集計（ratio・avg・median・variance）を当てた結果。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Aggregate {
    Value(f64),
    /// 集計の対象が 0 件（null でない値が無い・行が無い）。
    NoTarget,
    /// `variance` の `having count >= n` を満たす群が無い。
    BelowGroupMinimum,
}

impl Aggregate {
    /// 有限なら `Value`、そうでなければ `NoTarget`。
    fn finite(v: f64) -> Self {
        if v.is_finite() {
            Self::Value(v)
        } else {
            Self::NoTarget
        }
    }

    pub(crate) fn mean(values: &[f64]) -> Self {
        if values.is_empty() {
            return Self::NoTarget;
        }
        Self::finite(values.iter().sum::<f64>() / values.len() as f64)
    }

    /// 中央値（偶数件なら真ん中の 2 つの平均）。
    pub(crate) fn median(values: &[f64]) -> Self {
        let mut sorted = values.to_vec();
        sorted.sort_by(f64::total_cmp);
        let mid = sorted.len() / 2;
        match sorted.len() {
            0 => Self::NoTarget,
            n if n % 2 == 1 => Self::finite(sorted[mid]),
            _ => Self::finite((sorted[mid - 1] + sorted[mid]) / 2.0),
        }
    }

    /// 母分散（n で割る）。
    pub(crate) fn population_variance(values: &[f64]) -> Self {
        let Self::Value(mean) = Self::mean(values) else {
            return Self::NoTarget;
        };
        let squares: Vec<f64> = values.iter().map(|v| (v - mean).powi(2)).collect();
        Self::mean(&squares)
    }

    /// 2 つの集計を `f` で組む。どちらかが群の下限に届かなければ `BelowGroupMinimum`、対象が無ければ `NoTarget`。
    pub(crate) fn zip(self, other: Self, f: impl FnOnce(f64, f64) -> f64) -> Self {
        match (self, other) {
            (Self::Value(a), Self::Value(b)) => Self::finite(f(a, b)),
            (Self::BelowGroupMinimum, _) | (_, Self::BelowGroupMinimum) => Self::BelowGroupMinimum,
            _ => Self::NoTarget,
        }
    }
}
