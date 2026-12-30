use super::BookingCancelReason;

/// 本部が見るキャンセルされた予約の一覧を、キャンセルした理由で絞る指定（[`super::Booking::matches_cancel_reason`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CancelReasonFilter {
    /// この理由のキャンセルだけ
    Reason(BookingCancelReason),
    /// 理由の記録がないキャンセルだけ（生徒が答えなかった・理由を残し始める前。お休みの記録から理由が戻るものは入らない）
    None,
}
