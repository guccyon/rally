use domain::scheduling::CoachTimeOffNotice;
use time::Date;

/// コーチの自分の休みの予告の一覧（[`super::ListMyCoachTimeOffNotices`]）。画面が送る前に確かめるための、入力の境目を添える。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoachTimeOffNoticeOverview {
    /// 終わっていない予告（始まりの早い順）
    pub notices: Vec<CoachTimeOffNotice>,
    /// 始まりの日の下限（今日。日本時間）
    pub earliest_starts_on: Date,
    /// 始まりの日の上限（今日 + 365 日）
    pub latest_starts_on: Date,
    /// 期間の日数の上限（`BookingPeriod::MAX_DAYS`）
    pub max_days: u16,
    /// ひとことの字数の上限（`CoachTimeOffMessage::MAX_CHARS`）
    pub max_message_length: usize,
}
