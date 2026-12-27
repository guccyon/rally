use std::time::SystemTime;

use super::KpiResult;

/// [`EvaluateKpis::run`](super::EvaluateKpis::run) の答え。`results` は要求と同じ順。
#[derive(Debug, Clone, PartialEq)]
pub struct KpiEvaluation {
    pub computed_at: SystemTime,
    pub results: Vec<KpiResult>,
}
