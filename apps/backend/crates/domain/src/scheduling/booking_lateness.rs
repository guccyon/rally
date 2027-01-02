use std::time::SystemTime;

use crate::identity::AccountId;

use super::{Booking, BookingId, BookingLatenessError, LatenessMinutes};

/// 予約 1 件に、生徒が任意で付ける「遅れの知らせ」（用語 `booking_lateness`）。予約（[`Booking`]）とは別の集約で、
/// 予約に 0 か 1 つ。知らせ直しは置き換える（後勝ち）。取り消したら消す（履歴は持たない）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookingLateness {
    booking_id: BookingId,
    minutes: LatenessMinutes,
    notified_at: SystemTime,
}

impl BookingLateness {
    /// 知らせられる時間の始まり（この時刻ちょうど以降）。確定した予約なら開始の 2 時間前、それ以外は `None`。
    pub fn notifiable_from(_booking: &Booking) -> Option<SystemTime> {
        todo!("implement: Confirmed なら starts_at - 2h")
    }

    /// 知らせられる・取り消せる時間の終わり（この時刻より前）。確定した予約なら開始時刻、それ以外は `None`。
    pub fn notifiable_until(_booking: &Booking) -> Option<SystemTime> {
        todo!("implement: Confirmed なら starts_at")
    }

    /// 生徒 `student_id` が `booking` に遅れを知らせる。
    /// 断る順は [`BookingLatenessError::NotOwner`] → [`BookingLatenessError::InvalidBookingState`]
    /// → [`BookingLatenessError::AlreadyStarted`] → [`BookingLatenessError::NotYetNotifiable`]。
    pub fn notify(
        _booking: &Booking,
        _student_id: AccountId,
        _minutes: LatenessMinutes,
        _now: SystemTime,
    ) -> Result<Self, BookingLatenessError> {
        todo!("implement: 判定の順は NotOwner → 状態 → 開始後 → 2 時間前より前")
    }

    /// 生徒 `student_id` が取り消せるか。確定待ちは `Ok`、キャンセル済みは
    /// [`BookingLatenessError::InvalidBookingState`]、開始時刻ちょうど以降は [`BookingLatenessError::AlreadyStarted`]。
    pub fn ensure_withdrawable(
        _booking: &Booking,
        _student_id: AccountId,
        _now: SystemTime,
    ) -> Result<(), BookingLatenessError> {
        todo!("implement: NotOwner → キャンセル済み → 開始後")
    }

    /// 保存先から戻す（規則は確かめない）。
    pub const fn restore(
        booking_id: BookingId,
        minutes: LatenessMinutes,
        notified_at: SystemTime,
    ) -> Self {
        Self {
            booking_id,
            minutes,
            notified_at,
        }
    }

    pub const fn booking_id(&self) -> BookingId {
        self.booking_id
    }

    pub const fn minutes(&self) -> LatenessMinutes {
        self.minutes
    }

    pub const fn notified_at(&self) -> SystemTime {
        self.notified_at
    }
}
