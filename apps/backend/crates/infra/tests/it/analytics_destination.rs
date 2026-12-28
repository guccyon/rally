//! `AnalyticsDestination::behavior_event_log()`: 選んだ sink に合う読み出し側を取り出す。

use application::analytics::{
    AnalyticsSink,
    kpi::{BehaviorEventLog, BehaviorEventRecord},
};
use infra::{AnalyticsDestination, BehaviorEventLogDestination};

use crate::support::behavior_events::{at, registered};

fn destination(vars: &[(&str, &str)]) -> AnalyticsDestination {
    AnalyticsDestination::from_vars(|name| {
        vars.iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.to_string())
    })
    .unwrap()
}

#[test]
fn without_analytics_sink_the_recorded_side_is_returned() {
    let log = destination(&[]).behavior_event_log();

    assert!(matches!(log, BehaviorEventLogDestination::Recorded(_)));
}

#[test]
fn memory_returns_the_recorded_side() {
    let log = destination(&[("ANALYTICS_SINK", "memory")]).behavior_event_log();

    assert!(matches!(log, BehaviorEventLogDestination::Recorded(_)));
}

/// 接続はしない（読み出し側を組み立てるだけ）ので、エンドポイントは使われない値でよい。
#[test]
fn object_store_returns_the_object_store_side() {
    let log = destination(&[
        ("ANALYTICS_SINK", "object_store"),
        ("ANALYTICS_OBJECT_STORE_ENDPOINT", "http://127.0.0.1:9"),
        ("ANALYTICS_OBJECT_STORE_BUCKET", "rally-analytics"),
    ])
    .behavior_event_log();

    assert!(matches!(log, BehaviorEventLogDestination::ObjectStore(_)));
}

#[tokio::test]
async fn memory_destination_reads_back_what_it_emitted() {
    let destination = destination(&[("ANALYTICS_SINK", "memory")]);
    destination.emit(registered(1, at(10))).await;
    destination.emit(registered(2, at(20))).await;

    let records: Vec<BehaviorEventRecord> = destination
        .behavior_event_log()
        .events(&["account.registered".to_string()], at(3600))
        .await
        .unwrap();

    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|r| r.name == "account.registered"));
}

#[tokio::test]
async fn default_destination_reads_back_what_it_emitted() {
    let destination = destination(&[]);
    destination.emit(registered(1, at(10))).await;

    let records = destination
        .behavior_event_log()
        .events(&["account.registered".to_string()], at(3600))
        .await
        .unwrap();

    assert_eq!(records.len(), 1);
}
