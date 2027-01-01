use std::time::SystemTime;

use crate::identity::AccountId;

use super::{Booking, BookingId, BookingLessonGoalBody, BookingLessonGoalError, BookingStatus};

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
        match booking.status() {
            BookingStatus::Cancelled => None,
            _ => Some(booking.starts_at()),
        }
    }

    /// [`Self::editable_until`] があり、`now` がそれより前（開始時刻ちょうどは書けない）。
    pub fn is_writable(booking: &Booking, now: SystemTime) -> bool {
        Self::editable_until(booking).is_some_and(|until| now < until)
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
        if booking.student_id() != student_id {
            return Err(BookingLessonGoalError::NotOwnBooking);
        }
        if booking.status() == BookingStatus::Cancelled {
            return Err(BookingLessonGoalError::BookingCancelled);
        }
        if !Self::is_writable(booking, now) {
            return Err(BookingLessonGoalError::LessonStarted);
        }
        Ok(Self {
            booking_id: booking.id(),
            body,
            created_at: previous.map_or(now, |p| p.created_at),
            updated_at: now,
        })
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use crate::{
        catalog::Sport,
        scheduling::{BookingStatus, Slot, SlotId, SlotSeats, SlotStatus},
    };

    use super::*;

    const STUDENT: AccountId = AccountId::from_u128(1);
    const OTHER_STUDENT: AccountId = AccountId::from_u128(2);
    const COACH: AccountId = AccountId::from_u128(7);

    fn at(hour: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(hour * 3600)
    }

    /// 10 時開始のレッスンの予約（`STUDENT` のもの）。
    fn booking(status: BookingStatus) -> Booking {
        let slot = Slot::restore(
            SlotId::from_u128(1),
            COACH,
            Sport::Tennis,
            at(10),
            at(11),
            SlotStatus::Open,
            SlotSeats::default(),
        )
        .unwrap();
        let cancelled_at = (status == BookingStatus::Cancelled).then(|| at(3));
        Booking::restore(
            BookingId::from_u128(100),
            STUDENT,
            &slot,
            false,
            status,
            at(0),
            None,
            cancelled_at,
        )
    }

    fn body(text: &str) -> BookingLessonGoalBody {
        BookingLessonGoalBody::parse(text).unwrap()
    }

    #[test]
    fn editable_until_is_the_start_unless_cancelled() {
        assert_eq!(
            BookingLessonGoal::editable_until(&booking(BookingStatus::Pending)),
            Some(at(10))
        );
        assert_eq!(
            BookingLessonGoal::editable_until(&booking(BookingStatus::Confirmed)),
            Some(at(10))
        );
        assert_eq!(
            BookingLessonGoal::editable_until(&booking(BookingStatus::Cancelled)),
            None
        );
    }

    #[test]
    fn is_writable_until_the_start_exclusive() {
        let booking = booking(BookingStatus::Confirmed);
        assert!(BookingLessonGoal::is_writable(&booking, at(0)));
        assert!(BookingLessonGoal::is_writable(
            &booking,
            at(10) - Duration::from_nanos(1)
        ));
        // 開始時刻ちょうどは書けない
        assert!(!BookingLessonGoal::is_writable(&booking, at(10)));
        assert!(!BookingLessonGoal::is_writable(&booking, at(11)));
        // キャンセル済みは開始前でも書けない
        assert!(!BookingLessonGoal::is_writable(
            &self::booking(BookingStatus::Cancelled),
            at(0)
        ));
    }

    #[test]
    fn first_write_sets_both_times_to_now() {
        let goal = BookingLessonGoal::write(
            &booking(BookingStatus::Pending),
            STUDENT,
            None,
            body("サーブを見てほしい"),
            at(2),
        )
        .unwrap();
        assert_eq!(goal.booking_id(), BookingId::from_u128(100));
        assert_eq!(goal.body().as_str(), "サーブを見てほしい");
        assert_eq!(goal.created_at(), at(2));
        assert_eq!(goal.updated_at(), at(2));
    }

    #[test]
    fn rewrite_keeps_created_at_and_replaces_body_and_updated_at() {
        let booking = booking(BookingStatus::Confirmed);
        let previous = BookingLessonGoal::restore(booking.id(), body("前の本文"), at(1), at(2));
        let goal = BookingLessonGoal::write(
            &booking,
            STUDENT,
            Some(&previous),
            body("新しい本文"),
            at(5),
        )
        .unwrap();
        assert_eq!(goal.body().as_str(), "新しい本文");
        assert_eq!(goal.created_at(), at(1));
        assert_eq!(goal.updated_at(), at(5));
    }

    #[test]
    fn write_at_the_exact_start_is_rejected_and_just_before_is_accepted() {
        let booking = booking(BookingStatus::Confirmed);
        assert_eq!(
            BookingLessonGoal::write(&booking, STUDENT, None, body("a"), at(10)),
            Err(BookingLessonGoalError::LessonStarted)
        );
        assert_eq!(
            BookingLessonGoal::write(&booking, STUDENT, None, body("a"), at(11)),
            Err(BookingLessonGoalError::LessonStarted)
        );
        assert!(
            BookingLessonGoal::write(
                &booking,
                STUDENT,
                None,
                body("a"),
                at(10) - Duration::from_nanos(1)
            )
            .is_ok()
        );
    }

    #[test]
    fn cancelled_booking_is_rejected_even_after_the_start() {
        let booking = booking(BookingStatus::Cancelled);
        assert_eq!(
            BookingLessonGoal::write(&booking, STUDENT, None, body("a"), at(1)),
            Err(BookingLessonGoalError::BookingCancelled)
        );
        // 開始後でもキャンセル済みならこちら
        assert_eq!(
            BookingLessonGoal::write(&booking, STUDENT, None, body("a"), at(12)),
            Err(BookingLessonGoalError::BookingCancelled)
        );
    }

    #[test]
    fn another_student_is_rejected_first() {
        // 本人でない判定が、キャンセル済み・開始後より先
        for (status, now) in [
            (BookingStatus::Confirmed, 1),
            (BookingStatus::Confirmed, 12),
            (BookingStatus::Cancelled, 1),
            (BookingStatus::Cancelled, 12),
        ] {
            assert_eq!(
                BookingLessonGoal::write(&booking(status), OTHER_STUDENT, None, body("a"), at(now)),
                Err(BookingLessonGoalError::NotOwnBooking),
                "{status:?} at {now}"
            );
        }
    }
}
