//! 休みの予告のユースケース・保存先の試験が共有する準備（試験だけ。`mod.rs` に `#[cfg(test)] mod coach_time_off_test_support;`）。
//!
//! 受け入れの試験（作り手より先に書いた）が当てにする、作り手が満たす形:
//! - `InMemoryCoachTimeOffNoticeRepository`（`in_memory.rs`）: `Default + Clone + Send + Sync`（複製は同じ中身を共有）。`change` はミューテックスで直列
//! - ポート `CoachTimeOffNoticeRepository`: `list_active(coach, now)`（`ends_at > now`、`starts_at` の早い順、そのコーチのだけ）、
//!   `change(coach, decide)`（`decide` にはそのコーチの保存済みの予告を全部渡す。終わったものも含む。`list_active` だけが終わったものを除く）。
//!   答えは `Save`（同じ ID があれば置き換え）・`Delete`（無くても `Ok`）・`Nothing`。`decide` の断りは `Rejected` で、何も変えない
//! - ユースケースの `new`: `ListMyCoachTimeOffNotices::new(repo, clock)`・`CreateMyCoachTimeOffNotice::new(repo, clock)`・
//!   `UpdateMyCoachTimeOffNotice::new(repo, clock)`・`WithdrawMyCoachTimeOffNotice::new(repo, clock)`・
//!   `ListCoachTimeOffNoticesForStudent::new(repo, accounts, clock)`（`accounts` は `getCoachProfile` と同じ `AccountRepository + CoachProfileRepository`）。
//!   どれも `execute`（今のユースケースの呼び名）
//! - `CoachTimeOffNoticeOverview { notices, earliest_starts_on, latest_starts_on, max_days, max_message_length }`
//! - 作る予告の ID はユースケースが決める（UUID v4。試験は決まった値を当てにしない）
//! - 日付 ⇔ 時刻は `calendar_day`（日本時間）。試験は `calendar_day::start`・`calendar_day::end` と突き合わせる

use std::time::{Duration, SystemTime};

use domain::{
    identity::AccountId,
    scheduling::{
        BookingPeriod, CoachTimeOffMessage, CoachTimeOffNotice, CoachTimeOffNoticeId, TimeOffWindow,
    },
};
use time::{Date, Month};

use super::{
    CoachTimeOffNoticeRepository, SaveCoachTimeOffNoticeCommand, TimeOffChange, calendar_day,
};
use crate::in_memory::{FixedClock, InMemoryCoachTimeOffNoticeRepository};

pub(super) const COACH: AccountId = AccountId::from_u128(1);
pub(super) const OTHER_COACH: AccountId = AccountId::from_u128(2);

/// 2027 年 1 月 `day` 日。
pub(super) fn jan(day: u8) -> Date {
    Date::from_calendar_date(2027, Month::January, day).unwrap()
}

/// 日本時間の `date` の昼の 12 時に止めた時計。
pub(super) fn clock_on(date: Date) -> FixedClock {
    FixedClock(calendar_day::start(date) + Duration::from_secs(12 * 3600))
}

pub(super) fn command(
    starts_on: Date,
    ends_on: Date,
    message: Option<&str>,
) -> SaveCoachTimeOffNoticeCommand {
    SaveCoachTimeOffNoticeCommand {
        starts_on,
        ends_on,
        message: message.map(str::to_owned),
    }
}

/// 日付（日本時間）の `starts_on` から `ends_on` まで（両端を含む）の期間。
pub(super) fn period(starts_on: Date, ends_on: Date) -> BookingPeriod {
    calendar_day::days(starts_on, ends_on).unwrap()
}

fn window(today: Date) -> TimeOffWindow {
    TimeOffWindow {
        today_start: calendar_day::start(today),
        latest_start: calendar_day::start(today + time::Duration::days(365)),
        now: calendar_day::start(today) + Duration::from_secs(12 * 3600),
    }
}

/// ユースケースを通さず、`today`（日本時間）に `coach` が `[starts_on, ends_on]` の予告を残した状態にする。
pub(super) async fn seed(
    repo: &InMemoryCoachTimeOffNoticeRepository,
    coach: AccountId,
    id: u128,
    today: Date,
    starts_on: Date,
    ends_on: Date,
) -> CoachTimeOffNotice {
    let notice = CoachTimeOffNotice::create(
        CoachTimeOffNoticeId::from_u128(id),
        coach,
        period(starts_on, ends_on),
        CoachTimeOffMessage::parse(Some("旅行です".to_owned())).unwrap(),
        &window(today),
        &[],
    )
    .unwrap();
    repo.change(coach, |_| Ok(TimeOffChange::Save(notice.clone())))
        .await
        .unwrap();
    notice
}

pub(super) fn instant(secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
}
