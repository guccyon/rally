//! 行動イベントの読み戻しの試験の固定の入力（リポの中の値だけ。K-0186）。

use std::time::{Duration, SystemTime};

use application::analytics::AnalyticsEvent;
use domain::{
    catalog::Sport,
    identity::AccountId,
    live_lesson::SessionId,
    scheduling::{BookingId, SlotId},
};
use infra::{AnalyticsCommonAttributes, analytics_event_payload::line};
use object_store::{ObjectStore, path::Path};

/// 2026-10-26T00:00:00Z からの `secs` 秒後（整数秒。RFC 3339 で往復しても変わらない）。
pub fn at(secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_792_972_800 + secs)
}

pub fn registered(student: u128, occurred_at: SystemTime) -> AnalyticsEvent {
    AnalyticsEvent::AccountRegistered {
        student_id: AccountId::from_u128(student),
        sport: Sport::Tennis,
        occurred_at,
    }
}

pub fn published(occurred_at: SystemTime) -> AnalyticsEvent {
    AnalyticsEvent::SlotPublished {
        coach_id: AccountId::from_u128(2),
        slot_id: SlotId::from_u128(3),
        starts_at: at(7200),
        occurred_at,
    }
}

pub fn booking_created(occurred_at: SystemTime) -> AnalyticsEvent {
    AnalyticsEvent::BookingCreated {
        student_id: AccountId::from_u128(1),
        coach_id: AccountId::from_u128(2),
        booking_id: BookingId::from_u128(4),
        slot_id: SlotId::from_u128(3),
        is_trial: true,
        occurred_at,
    }
}

pub fn call_ended(occurred_at: SystemTime) -> AnalyticsEvent {
    AnalyticsEvent::CallEnded {
        student_id: AccountId::from_u128(1),
        coach_id: AccountId::from_u128(2),
        booking_id: BookingId::from_u128(4),
        session_id: SessionId::from_u128(5),
        duration_sec: 1800,
        packet_loss_rate: 1.5,
        jitter_ms: 12,
        round_trip_ms: 80,
        disconnect_count: 2,
        occurred_at,
    }
}

/// `events/<name>/dt=2026-10-26/<file>.jsonl` に、`event` の 1 行を直に置く。置いたキーを返す。
/// `file` が同じなら同じキー（上書き）で、キーを試験が決められる。
pub async fn put_event(store: &dyn ObjectStore, event: &AnalyticsEvent, file: &str) -> String {
    let key = format!("events/{}/dt=2026-10-26/{file}.jsonl", event.name());
    let body = format!(
        "{}\n",
        line(event, &AnalyticsCommonAttributes::default()).unwrap()
    );
    store
        .put_opts(&Path::from(key.as_str()), body.into(), Default::default())
        .await
        .unwrap();
    key
}
