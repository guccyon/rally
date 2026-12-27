use std::{error::Error, fmt};

use super::KpiId;

/// KPI の定義（式など）が読めない。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KpiDefinitionError {
    pub kpi: KpiId,
    pub detail: String,
}

impl fmt::Display for KpiDefinitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid KPI definition {}: {}",
            self.kpi.as_str(),
            self.detail
        )
    }
}

impl Error for KpiDefinitionError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_eq_impl<T: Eq>() {}

    #[test]
    fn kpi_definition_error_is_eq() {
        assert_eq_impl::<KpiDefinitionError>();
    }
}
