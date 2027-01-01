/// [`super::BookingPractice`] の操作が断る理由。判定の順は、残す側が 自分のスロットでない → キャンセル済み → 開始前、
/// 記録する側が 本人の予約でない → キャンセル済み。利用者に見せる文言・HTTP の状態・契約の code は境界（interface）が変種から決める。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BookingPracticeError {
    /// 自分のスロットの予約でない（コーチが残すとき。予約の有無を明かさないため、境界では「無い」と同じ扱い）
    NotOwnSlot,
    /// 本人の予約でない（生徒が記録するとき。境界では「無い」と同じ扱い）
    NotOwnBooking,
    /// 予約がキャンセル済み（開始後でもキャンセル済みならこちら）
    BookingCancelled,
    /// 開始時刻より前（残せるのは開始時刻ちょうどから）
    NotStarted,
}
