use std::time::SystemTime;

use application::{
    analytics::kpi::{BehaviorEventLog, BehaviorEventLogError, BehaviorEventRecord},
    in_memory::RecordingAnalyticsSink,
};

use crate::{
    analytics_event_payload::attributes,
    behavior_event_row::{occurred_until, record},
};

/// [`BehaviorEventLog`] の実装。memory の [`RecordingAnalyticsSink`] が貯めた発火を、オブジェクトストアに書く行と同じ
/// 属性の表（[`attributes`]）を通して読む（変換は `behavior_event_row` の 1 か所）。
#[derive(Debug, Clone)]
pub struct RecordedBehaviorEventLog {
    sink: RecordingAnalyticsSink,
}

impl RecordedBehaviorEventLog {
    pub fn new(sink: RecordingAnalyticsSink) -> Self {
        Self { sink }
    }
}

impl BehaviorEventLog for RecordedBehaviorEventLog {
    async fn events(
        &self,
        names: &[String],
        until: SystemTime,
    ) -> Result<Vec<BehaviorEventRecord>, BehaviorEventLogError> {
        let mut rows = Vec::new();
        for event in self.sink.events() {
            if !names.iter().any(|n| n == event.name()) {
                continue;
            }
            let attributes = attributes(&event).map_err(BehaviorEventLogError::new)?;
            let row = record(event.name(), &attributes).map_err(BehaviorEventLogError::new)?;
            if occurred_until(&row, until) {
                rows.push(row);
            }
        }
        Ok(rows)
    }
}
