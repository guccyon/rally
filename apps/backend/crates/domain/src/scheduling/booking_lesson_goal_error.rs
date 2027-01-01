/// [`super::BookingLessonGoal::write`] が断る理由。判定の順は 本人でない → キャンセル済み → 開始後。
/// 利用者に見せる文言・HTTP の状態・契約の code は境界（interface）が変種から決める。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BookingLessonGoalError {
    /// 本人の予約でない（予約の有無を明かさないため、境界では「無い」と同じ扱い）
    NotOwnBooking,
    /// 予約がキャンセル済み（開始後でもキャンセル済みならこちら）
    BookingCancelled,
    /// 開始時刻ちょうど以降
    LessonStarted,
}
