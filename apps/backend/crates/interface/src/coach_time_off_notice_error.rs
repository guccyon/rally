//! 休みの予告（admin-web の `createMyCoachTimeOffNotice`・`updateMyCoachTimeOffNotice`・`withdrawMyCoachTimeOffNotice`）の
//! 失敗を、OpenAPI の `Error` の応答に写す。HTTP の状態・`code` の文字列・文言はここだけで決める（domain・application は
//! 文字列を持たない。ハンドラーは変種を個別に拾わない）。どの写しも変種を漏れなく並べる（変種を足したらここで決める）。
//!
//! - 入力の誤り（`EndsBeforeStart`・`TooLong`・`StartsInPast`・`TooFarAhead`・`EndsBeforeToday`・`MessageTooLong`）は 422
//!   `validation_failed`（`message` に理由。ひとこと本体は載せない）
//! - 今ある予告で断るもの: 重なり（`Overlaps`）は 409 `time_off_notice_overlaps`、お休み中に直せる範囲の外を変えた
//!   （`StartLockedInProgress`）は 409 `time_off_notice_started`、終わった予告（`Ended`）は 409 `time_off_notice_ended`
//! - 無い・ほかのコーチの予告（`SaveCoachTimeOffNoticeError::NotFound`）は 404 `not_found`、保存先の障害は 500

use application::scheduling::SaveCoachTimeOffNoticeError;
use domain::scheduling::CoachTimeOffNoticeError;

use crate::error::ApiError;

impl From<CoachTimeOffNoticeError> for ApiError {
    fn from(error: CoachTimeOffNoticeError) -> Self {
        match error {
            CoachTimeOffNoticeError::EndsBeforeStart => {
                Self::validation_failed("ends_on は starts_on 以降の日にする")
            }
            CoachTimeOffNoticeError::TooLong => {
                Self::validation_failed("休みは始まりと終わりを含めて 31 日まで")
            }
            CoachTimeOffNoticeError::StartsInPast => {
                Self::validation_failed("starts_on は今日以降の日にする")
            }
            CoachTimeOffNoticeError::TooFarAhead => {
                Self::validation_failed("starts_on は今日から 365 日先までの日にする")
            }
            CoachTimeOffNoticeError::EndsBeforeToday => {
                Self::validation_failed("お休み中は ends_on を今日より前にできない")
            }
            CoachTimeOffNoticeError::MessageTooLong => {
                Self::validation_failed("message は 100 字まで")
            }
            CoachTimeOffNoticeError::Overlaps => Self::conflict(
                "time_off_notice_overlaps",
                "ほかの休みの予告と期間が重なっている",
            ),
            CoachTimeOffNoticeError::StartLockedInProgress => Self::conflict(
                "time_off_notice_started",
                "お休み中は starts_on と message を変えられない",
            ),
            CoachTimeOffNoticeError::Ended => {
                Self::conflict("time_off_notice_ended", "終わった休みの予告は変えられない")
            }
        }
    }
}

impl From<SaveCoachTimeOffNoticeError> for ApiError {
    fn from(error: SaveCoachTimeOffNoticeError) -> Self {
        match error {
            SaveCoachTimeOffNoticeError::Rejected(error) => Self::from(error),
            SaveCoachTimeOffNoticeError::NotFound => Self::not_found("休みの予告がない"),
            SaveCoachTimeOffNoticeError::Unavailable(error) => Self::internal(error),
        }
    }
}
