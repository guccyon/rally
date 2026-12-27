use std::{error::Error, fmt};

use super::KpiId;

/// 定義に無い KPI の id が要求された。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownKpi(pub KpiId);

impl fmt::Display for UnknownKpi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown KPI: {}", self.0.as_str())
    }
}

impl Error for UnknownKpi {}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_eq_impl<T: Eq>() {}

    #[test]
    fn unknown_kpi_is_eq() {
        assert_eq_impl::<UnknownKpi>();
    }
}
