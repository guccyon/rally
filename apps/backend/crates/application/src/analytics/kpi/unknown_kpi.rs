use std::{error::Error, fmt};

use super::KpiId;

/// 定義に無い KPI の id が要求された。
#[derive(Debug, Clone, PartialEq)]
pub struct UnknownKpi(pub KpiId);

impl fmt::Display for UnknownKpi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown KPI: {}", self.0.as_str())
    }
}

impl Error for UnknownKpi {}
