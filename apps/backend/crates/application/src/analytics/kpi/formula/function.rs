/// 引数を式の並びで取る関数。`exists`・`first`・`variance` は書き方が違うので [`Expr`](super::Expr) の別の枝。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Function {
    Ratio,
    Avg,
    Median,
    Clamp,
    Max,
    Coalesce,
    HoursBetween,
    DaysBetween,
    Days,
}

impl Function {
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "ratio" => Self::Ratio,
            "avg" => Self::Avg,
            "median" => Self::Median,
            "clamp" => Self::Clamp,
            "max" => Self::Max,
            "coalesce" => Self::Coalesce,
            "hours_between" => Self::HoursBetween,
            "days_between" => Self::DaysBetween,
            "days" => Self::Days,
            _ => return None,
        })
    }

    pub(crate) fn arity(self) -> usize {
        match self {
            Self::Ratio | Self::Avg | Self::Median | Self::Days => 1,
            Self::Max | Self::Coalesce | Self::HoursBetween | Self::DaysBetween => 2,
            Self::Clamp => 3,
        }
    }
}
