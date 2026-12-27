use std::{error::Error, fmt};

use super::KpiId;

/// KPI の定義（式など）が読めない。
#[derive(Debug, Clone, PartialEq)]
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
