use std::time::SystemTime;

/// 休みの予告の日付の境目（[`super::CoachTimeOffNotice::create`]・[`super::CoachTimeOffNotice::revise`] に渡す）。
/// 日付（日本時間）から時刻への変換は application が行い（`calendar_day`）、domain は時刻で比べるだけ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeOffWindow {
    /// 今日の始まり（日本時間の 0 時）。始まりの日の下限と、お休み中の終わりの日の下限
    pub today_start: SystemTime,
    /// 今日から 365 日後の始まり。始まりの日の上限（含む）
    pub latest_start: SystemTime,
    /// 今。状態の導出と、作った・直した時刻
    pub now: SystemTime,
}
