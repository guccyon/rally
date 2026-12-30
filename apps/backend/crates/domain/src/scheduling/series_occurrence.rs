use std::time::SystemTime;

use super::SeriesOccurrenceOutcome;

/// まとめ公開の並びの 1 回と、その判定の結果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeriesOccurrence {
    pub starts_at: SystemTime,
    pub ends_at: SystemTime,
    pub outcome: SeriesOccurrenceOutcome,
}
