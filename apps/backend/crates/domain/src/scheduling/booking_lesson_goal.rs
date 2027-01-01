use std::time::SystemTime;

use crate::identity::AccountId;

use super::{Booking, BookingId, BookingLessonGoalBody, BookingLessonGoalError};

/// 予約 1 件に、生徒が任意で付ける「やりたいこと」（用語 `booking_lesson_goal`）。予約（[`Booking`]）とは別の集約で、
/// 予約に 0 か 1 つ。書き直しは前の本文を置き換える（後勝ち。`created_at` は最初に書いた時刻を引き継ぐ）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookingLessonGoal {
    booking_id: BookingId,
    body: BookingLessonGoalBody,
    created_at: SystemTime,
    updated_at: SystemTime,
}

impl BookingLessonGoal {
    /// 書ける境目（今は予約の開始時刻）。キャンセル済みなら `None`。「書けるか」の規則はこれと [`Self::is_writable`] の 1 か所だけに置く。
    pub fn editable_until(booking: &Booking) -> Option<SystemTime> {
        let _ = booking;
        todo!("t-700 の実装の仕事が書く")
    }

    /// [`Self::editable_until`] があり、`now` がそれより前（開始時刻ちょうどは書けない）。
    pub fn is_writable(booking: &Booking, now: SystemTime) -> bool {
        let _ = (booking, now);
        todo!("t-700 の実装の仕事が書く")
    }

    /// 生徒 `student_id` が `booking` に本文を書く。前の分 `previous` があれば `created_at` を引き継いで置き換える。
    /// 断る順は [`BookingLessonGoalError::NotOwnBooking`] → [`BookingLessonGoalError::BookingCancelled`] → [`BookingLessonGoalError::LessonStarted`]。
    pub fn write(
        booking: &Booking,
        student_id: AccountId,
        previous: Option<&Self>,
        body: BookingLessonGoalBody,
        now: SystemTime,
    ) -> Result<Self, BookingLessonGoalError> {
        let _ = (booking, student_id, previous, body, now);
        todo!("t-700 の実装の仕事が書く")
    }

    /// 保存先から戻す（規則は確かめない）。
    pub const fn restore(
        booking_id: BookingId,
        body: BookingLessonGoalBody,
        created_at: SystemTime,
        updated_at: SystemTime,
    ) -> Self {
        Self {
            booking_id,
            body,
            created_at,
            updated_at,
        }
    }

    pub const fn booking_id(&self) -> BookingId {
        self.booking_id
    }

    pub const fn body(&self) -> &BookingLessonGoalBody {
        &self.body
    }

    pub const fn created_at(&self) -> SystemTime {
        self.created_at
    }

    pub const fn updated_at(&self) -> SystemTime {
        self.updated_at
    }
}
