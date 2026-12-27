//! `RecordedBehaviorEventLog`: `RecordingAnalyticsSink`（memory の sink）が貯めた発火を `BehaviorEventRecord` として読む。

use application::{
    analytics::{
        AnalyticsSink,
        kpi::{AttributeValue, BehaviorEventLog},
    },
    in_memory::RecordingAnalyticsSink,
};
use infra::RecordedBehaviorEventLog;

use crate::support::behavior_events::{at, booking_created, call_ended, published, registered};

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

fn text(value: &str) -> AttributeValue {
    AttributeValue::Text(value.to_string())
}

#[tokio::test]
async fn emitted_events_are_read_as_typed_records() {
    let sink = RecordingAnalyticsSink::default();
    sink.emit(booking_created(at(60))).await;
    sink.emit(call_ended(at(900))).await;
    let log = RecordedBehaviorEventLog::new(sink);

    let records = log
        .events(&names(&["booking.created", "call.ended"]), at(3600))
        .await
        .unwrap();

    assert_eq!(records.len(), 2);
    let booking = records
        .iter()
        .find(|r| r.name == "booking.created")
        .unwrap();
    assert_eq!(booking.attributes["is_trial"], AttributeValue::Bool(true));
    assert_eq!(
        booking.attributes["occurred_at"],
        AttributeValue::Time(at(60))
    );
    assert_eq!(
        booking.attributes["student_id"],
        text(&uuid::Uuid::from_u128(1).hyphenated().to_string())
    );
    let call = records.iter().find(|r| r.name == "call.ended").unwrap();
    assert_eq!(
        call.attributes["duration_sec"],
        AttributeValue::Number(1800.0)
    );
    assert_eq!(
        call.attributes["packet_loss_rate"],
        AttributeValue::Number(1.5)
    );
    assert_eq!(
        call.attributes["disconnect_count"],
        AttributeValue::Number(2.0)
    );
    assert_eq!(
        call.attributes["occurred_at"],
        AttributeValue::Time(at(900))
    );
}

#[tokio::test]
async fn text_and_time_attributes_of_a_registration_are_typed() {
    let sink = RecordingAnalyticsSink::default();
    sink.emit(published(at(10))).await;
    let log = RecordedBehaviorEventLog::new(sink);

    let records = log
        .events(&names(&["slot.published"]), at(3600))
        .await
        .unwrap();

    assert_eq!(records.len(), 1);
    assert_eq!(
        records[0].attributes["starts_at"],
        AttributeValue::Time(at(7200))
    );
    assert_eq!(
        records[0].attributes["occurred_at"],
        AttributeValue::Time(at(10))
    );
}

#[tokio::test]
async fn events_not_in_names_and_after_until_are_not_returned() {
    let sink = RecordingAnalyticsSink::default();
    sink.emit(registered(1, at(100))).await;
    sink.emit(registered(2, at(201))).await;
    sink.emit(published(at(100))).await;
    let log = RecordedBehaviorEventLog::new(sink);

    let records = log
        .events(&names(&["account.registered"]), at(200))
        .await
        .unwrap();

    assert_eq!(records.len(), 1);
    assert_eq!(records[0].name, "account.registered");
    assert_eq!(
        records[0].attributes["student_id"],
        text(&uuid::Uuid::from_u128(1).hyphenated().to_string())
    );
}

/// 照会のあとに発火したイベントも、次の照会で読める（sink と記録を共有する）。
#[tokio::test]
async fn events_emitted_after_a_query_are_read_by_the_next_one() {
    let sink = RecordingAnalyticsSink::default();
    let log = RecordedBehaviorEventLog::new(sink.clone());
    let wanted = names(&["account.registered"]);
    assert!(log.events(&wanted, at(3600)).await.unwrap().is_empty());

    sink.emit(registered(1, at(10))).await;

    assert_eq!(log.events(&wanted, at(3600)).await.unwrap().len(), 1);
}
