/// 休みの予告の状態（[`super::CoachTimeOffNotice::status`]）。保存せず、今の時刻と期間から導く。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoachTimeOffStatus {
    /// 始まりの日の 0 時（日本時間）より前
    Upcoming,
    /// 始まりの日の 0 時から、終わりの日の翌日の 0 時より前まで（お休み中）
    InProgress,
    /// 終わりの日の翌日の 0 時ちょうど以降（生徒にも見えない）
    Ended,
}
