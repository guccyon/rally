use std::time::SystemTime;

use application::analytics::kpi::{BehaviorEventLog, BehaviorEventLogError, BehaviorEventRecord};

use crate::{ObjectStoreBehaviorEventLog, RecordedBehaviorEventLog};

/// 行動イベントの読み出し側。[`AnalyticsDestination::behavior_event_log`](crate::AnalyticsDestination::behavior_event_log)
/// が、書く側（`ANALYTICS_SINK`）に合うほうを返す。
#[derive(Debug, Clone)]
pub enum BehaviorEventLogDestination {
    ObjectStore(ObjectStoreBehaviorEventLog),
    Recorded(RecordedBehaviorEventLog),
}

impl BehaviorEventLog for BehaviorEventLogDestination {
    async fn events(
        &self,
        names: &[String],
        until: SystemTime,
    ) -> Result<Vec<BehaviorEventRecord>, BehaviorEventLogError> {
        match self {
            Self::ObjectStore(log) => log.events(names, until).await,
            Self::Recorded(log) => log.events(names, until).await,
        }
    }
}
