/// [`super::BookingLateness::notify`]・[`super::BookingLateness::ensure_withdrawable`] が断る理由。
/// 知らせる側の判定の順は 本人でない → 状態 → 開始後 → 2 時間前より前。
/// 利用者に見せる文言・HTTP の状態・契約の code は境界（interface）が変種から決める。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookingLatenessError {
    /// 本人の予約でない（予約の有無を明かさないため、境界では「無い」と同じ扱い）
    NotOwner,
    /// 確定した予約でない（知らせる: 確定待ち・キャンセル済み。取り消す: キャンセル済み）
    InvalidBookingState,
    /// 開始時刻ちょうど以降
    AlreadyStarted,
    /// 開始の 2 時間前より前
    NotYetNotifiable,
}
