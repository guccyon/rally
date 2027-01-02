use domain::scheduling::{
    BookingPeriod, CoachTimeOffMessage, CoachTimeOffNoticeError, SchedulingError,
};
use time::Date;

use super::calendar_day;

/// 休みの予告を残す・直す（[`super::CreateMyCoachTimeOffNotice`]・[`super::UpdateMyCoachTimeOffNotice`]）の入力。
/// 日付は日本時間で、始まりの日と終わりの日を含む。直すときは全部を置き換える。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveCoachTimeOffNoticeCommand {
    pub starts_on: Date,
    pub ends_on: Date,
    pub message: Option<String>,
}

impl SaveCoachTimeOffNoticeCommand {
    /// 始まりの日の 0 時から終わりの日の翌日の 0 時まで（日本時間。[`calendar_day::days`]）。
    pub(super) fn period(&self) -> Result<BookingPeriod, CoachTimeOffNoticeError> {
        calendar_day::days(self.starts_on, self.ends_on).map_err(|error| match error {
            SchedulingError::BookingPeriodTooLong { .. } => CoachTimeOffNoticeError::TooLong,
            // BookingPeriod::new が返すのは、長すぎるか終わりが始まりより前かの 2 つだけ
            _ => CoachTimeOffNoticeError::EndsBeforeStart,
        })
    }

    pub(super) fn message(&self) -> Result<CoachTimeOffMessage, CoachTimeOffNoticeError> {
        CoachTimeOffMessage::parse(self.message.clone())
    }
}
