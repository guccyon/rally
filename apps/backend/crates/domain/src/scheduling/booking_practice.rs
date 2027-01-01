use std::time::SystemTime;

use crate::identity::AccountId;

use super::{Booking, BookingId, BookingPracticeBody, BookingPracticeError, BookingStatus};

/// 予約 1 件に、コーチがレッスンのあとに残す「次までの練習」（用語 `booking_practice`）。予約（[`Booking`]）とは別の集約で、
/// 予約に 0 か 1 つ。直しは本文を置き換える（後勝ち。`created_at` と `done_at` は残す）。生徒が「やった」を記録した時刻が `done_at`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookingPractice {
    booking_id: BookingId,
    body: BookingPracticeBody,
    created_at: SystemTime,
    updated_at: SystemTime,
    done_at: Option<SystemTime>,
}

impl BookingPractice {
    /// 残せる境目（予約の開始時刻。ちょうどから残せる）。キャンセル済みなら `None`。「残せるか」の規則はこれと [`Self::is_writable`] の 1 か所だけに置く。
    /// 確定待ちのまま開始を過ぎた予約も残せる。
    pub fn editable_from(booking: &Booking) -> Option<SystemTime> {
        match booking.status() {
            BookingStatus::Cancelled => None,
            _ => Some(booking.starts_at()),
        }
    }

    /// [`Self::editable_from`] があり、`now` がそれ以降（開始時刻ちょうどから書ける）。
    pub fn is_writable(booking: &Booking, now: SystemTime) -> bool {
        Self::editable_from(booking).is_some_and(|from| now >= from)
    }

    /// コーチ `coach_id` が `booking` に本文を残す。前の分 `previous` があれば `created_at` と `done_at` を引き継いで本文を置き換える。
    /// 断る順は [`BookingPracticeError::NotOwnSlot`] → [`BookingPracticeError::BookingCancelled`] → [`BookingPracticeError::NotStarted`]。
    pub fn write(
        booking: &Booking,
        coach_id: AccountId,
        previous: Option<&Self>,
        body: BookingPracticeBody,
        now: SystemTime,
    ) -> Result<Self, BookingPracticeError> {
        if booking.coach_id() != coach_id {
            return Err(BookingPracticeError::NotOwnSlot);
        }
        if booking.status() == BookingStatus::Cancelled {
            return Err(BookingPracticeError::BookingCancelled);
        }
        if !Self::is_writable(booking, now) {
            return Err(BookingPracticeError::NotStarted);
        }
        Ok(Self {
            booking_id: booking.id(),
            body,
            created_at: previous.map_or(now, |p| p.created_at),
            updated_at: now,
            done_at: previous.and_then(|p| p.done_at),
        })
    }

    /// 生徒 `student_id` が「やった」を記録する。記録済みなら `done_at` を変えない（冪等）。`body`・`updated_at` には触れない。
    /// 断る順は [`BookingPracticeError::NotOwnBooking`] → [`BookingPracticeError::BookingCancelled`]。
    pub fn mark_done(
        &self,
        booking: &Booking,
        student_id: AccountId,
        now: SystemTime,
    ) -> Result<Self, BookingPracticeError> {
        Self::ensure_markable(booking, student_id)?;
        Ok(Self {
            done_at: self.done_at.or(Some(now)),
            ..self.clone()
        })
    }

    /// 生徒 `student_id` が「やった」を取り消す。未記録なら何も変えない（冪等）。断る順は [`Self::mark_done`] と同じ。
    pub fn unmark_done(
        &self,
        booking: &Booking,
        student_id: AccountId,
    ) -> Result<Self, BookingPracticeError> {
        Self::ensure_markable(booking, student_id)?;
        Ok(Self {
            done_at: None,
            ..self.clone()
        })
    }

    /// 生徒 `student_id` が `booking` の練習に記録・取り消しできる予約か。練習の有無は見ない（練習が無い予約でも、
    /// 先に本人の予約か・キャンセル済みでないかを確かめるために公開する）。断る順は
    /// [`BookingPracticeError::NotOwnBooking`] → [`BookingPracticeError::BookingCancelled`]。
    pub fn ensure_markable(
        booking: &Booking,
        student_id: AccountId,
    ) -> Result<(), BookingPracticeError> {
        if booking.student_id() != student_id {
            return Err(BookingPracticeError::NotOwnBooking);
        }
        if booking.status() == BookingStatus::Cancelled {
            return Err(BookingPracticeError::BookingCancelled);
        }
        Ok(())
    }

    /// 保存先から戻す（規則は確かめない）。
    pub const fn restore(
        booking_id: BookingId,
        body: BookingPracticeBody,
        created_at: SystemTime,
        updated_at: SystemTime,
        done_at: Option<SystemTime>,
    ) -> Self {
        Self {
            booking_id,
            body,
            created_at,
            updated_at,
            done_at,
        }
    }

    pub const fn booking_id(&self) -> BookingId {
        self.booking_id
    }

    pub const fn body(&self) -> &BookingPracticeBody {
        &self.body
    }

    pub const fn created_at(&self) -> SystemTime {
        self.created_at
    }

    pub const fn updated_at(&self) -> SystemTime {
        self.updated_at
    }

    pub const fn done_at(&self) -> Option<SystemTime> {
        self.done_at
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use crate::{
        catalog::Sport,
        identity::AccountId,
        scheduling::{
            Booking, BookingId, BookingPracticeBody, BookingPracticeError, BookingStatus, Slot,
            SlotId, SlotSeats, SlotStatus,
        },
    };

    use super::*;

    const STUDENT: AccountId = AccountId::from_u128(1);
    const OTHER_STUDENT: AccountId = AccountId::from_u128(2);
    const COACH: AccountId = AccountId::from_u128(7);
    const OTHER_COACH: AccountId = AccountId::from_u128(8);

    fn at(hour: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(hour * 3600)
    }

    /// 10 時開始のレッスンの予約（`STUDENT` のもの、コーチは `COACH`）。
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
        Booking::restore(
            BookingId::from_u128(100),
            STUDENT,
            &slot,
            false,
            status,
            at(0),
            None,
            (status == BookingStatus::Cancelled).then(|| at(3)),
        )
    }

    fn body(text: &str) -> BookingPracticeBody {
        BookingPracticeBody::parse(text).unwrap()
    }

    fn practice(done_at: Option<SystemTime>) -> BookingPractice {
        BookingPractice::restore(
            BookingId::from_u128(100),
            body("前の練習"),
            at(11),
            at(12),
            done_at,
        )
    }

    #[test]
    fn editable_from_is_the_start_unless_cancelled() {
        for status in [BookingStatus::Pending, BookingStatus::Confirmed] {
            assert_eq!(
                BookingPractice::editable_from(&booking(status)),
                Some(at(10))
            );
        }
        assert_eq!(
            BookingPractice::editable_from(&booking(BookingStatus::Cancelled)),
            None
        );
    }

    #[test]
    fn is_writable_from_the_start_inclusive() {
        let booking = booking(BookingStatus::Confirmed);
        assert!(!BookingPractice::is_writable(&booking, at(0)));
        assert!(!BookingPractice::is_writable(
            &booking,
            at(10) - Duration::from_nanos(1)
        ));
        // 開始時刻ちょうどから書ける（やりたいことと向きが逆）
        assert!(BookingPractice::is_writable(&booking, at(10)));
        assert!(BookingPractice::is_writable(&booking, at(500)));
        // キャンセル済みは開始後でも書けない
        assert!(!BookingPractice::is_writable(
            &self::booking(BookingStatus::Cancelled),
            at(12)
        ));
        // 確定待ちのまま開始を過ぎた予約も書ける（設計書 R-3）
        assert!(BookingPractice::is_writable(
            &self::booking(BookingStatus::Pending),
            at(12)
        ));
    }

    #[test]
    fn first_write_sets_both_times_to_now_and_no_done_at() {
        let p = BookingPractice::write(
            &booking(BookingStatus::Confirmed),
            COACH,
            None,
            body("素振りを 50 回"),
            at(12),
        )
        .unwrap();
        assert_eq!(p.booking_id(), BookingId::from_u128(100));
        assert_eq!(p.body().as_str(), "素振りを 50 回");
        assert_eq!((p.created_at(), p.updated_at()), (at(12), at(12)));
        assert_eq!(p.done_at(), None);
    }

    #[test]
    fn write_at_the_exact_start_is_accepted_and_just_before_is_not_started() {
        let booking = booking(BookingStatus::Confirmed);
        assert!(BookingPractice::write(&booking, COACH, None, body("a"), at(10)).is_ok());
        assert_eq!(
            BookingPractice::write(
                &booking,
                COACH,
                None,
                body("a"),
                at(10) - Duration::from_nanos(1)
            ),
            Err(BookingPracticeError::NotStarted)
        );
        assert_eq!(
            BookingPractice::write(&booking, COACH, None, body("a"), at(1)),
            Err(BookingPracticeError::NotStarted)
        );
    }

    #[test]
    fn rewrite_keeps_created_at_and_done_at_and_replaces_body_and_updated_at() {
        let booking = booking(BookingStatus::Confirmed);
        let done = practice(Some(at(20)));
        let p = BookingPractice::write(&booking, COACH, Some(&done), body("新しい練習"), at(30))
            .unwrap();
        assert_eq!(p.body().as_str(), "新しい練習");
        assert_eq!(
            p.created_at(),
            at(11),
            "created_at は最初に残した時刻のまま"
        );
        assert_eq!(p.updated_at(), at(30));
        assert_eq!(p.done_at(), Some(at(20)), "直しても「やった」は残る");
        // まだのものを直してもまだのまま
        let not_done = practice(None);
        let p =
            BookingPractice::write(&booking, COACH, Some(&not_done), body("x"), at(30)).unwrap();
        assert_eq!(p.done_at(), None);
    }

    #[test]
    fn cancelled_is_rejected_even_before_the_start_and_before_not_started() {
        let booking = booking(BookingStatus::Cancelled);
        for now in [1, 12] {
            assert_eq!(
                BookingPractice::write(&booking, COACH, None, body("a"), at(now)),
                Err(BookingPracticeError::BookingCancelled),
                "now={now}"
            );
        }
    }

    #[test]
    fn another_coach_is_rejected_first_whatever_else_is_wrong() {
        // 自分のスロットでない判定が、キャンセル済み・開始前より先
        for (status, now) in [
            (BookingStatus::Confirmed, 1),
            (BookingStatus::Confirmed, 12),
            (BookingStatus::Cancelled, 1),
            (BookingStatus::Cancelled, 12),
        ] {
            assert_eq!(
                BookingPractice::write(&booking(status), OTHER_COACH, None, body("a"), at(now)),
                Err(BookingPracticeError::NotOwnSlot),
                "{status:?} at {now}"
            );
        }
        // 生徒本人でもコーチでなければ書けない
        assert_eq!(
            BookingPractice::write(
                &booking(BookingStatus::Confirmed),
                STUDENT,
                None,
                body("a"),
                at(12)
            ),
            Err(BookingPracticeError::NotOwnSlot)
        );
    }

    #[test]
    fn mark_done_stamps_now_and_touches_nothing_else() {
        let before = practice(None);
        let after = before
            .mark_done(&booking(BookingStatus::Confirmed), STUDENT, at(40))
            .unwrap();
        assert_eq!(after.done_at(), Some(at(40)));
        assert_eq!(after.body(), before.body());
        assert_eq!(after.created_at(), before.created_at());
        assert_eq!(
            after.updated_at(),
            before.updated_at(),
            "記録は updated_at に触れない"
        );
    }

    #[test]
    fn mark_done_twice_keeps_the_first_done_at() {
        let done = practice(Some(at(40)));
        let again = done
            .mark_done(&booking(BookingStatus::Confirmed), STUDENT, at(99))
            .unwrap();
        assert_eq!(again, done);
    }

    #[test]
    fn unmark_done_clears_and_is_a_noop_when_not_done() {
        let booking = booking(BookingStatus::Confirmed);
        let done = practice(Some(at(40)));
        let cleared = done.unmark_done(&booking, STUDENT).unwrap();
        assert_eq!(cleared.done_at(), None);
        assert_eq!(cleared.body(), done.body());
        assert_eq!(cleared.updated_at(), done.updated_at());
        let not_done = practice(None);
        assert_eq!(not_done.unmark_done(&booking, STUDENT).unwrap(), not_done);
    }

    #[test]
    fn mark_and_unmark_reject_other_students_and_cancelled_bookings() {
        let p = practice(Some(at(40)));
        let confirmed = booking(BookingStatus::Confirmed);
        assert_eq!(
            p.mark_done(&confirmed, OTHER_STUDENT, at(41)),
            Err(BookingPracticeError::NotOwnBooking)
        );
        assert_eq!(
            p.unmark_done(&confirmed, OTHER_STUDENT),
            Err(BookingPracticeError::NotOwnBooking)
        );
        // コーチは記録できない
        assert_eq!(
            p.mark_done(&confirmed, COACH, at(41)),
            Err(BookingPracticeError::NotOwnBooking)
        );
        let cancelled = booking(BookingStatus::Cancelled);
        assert_eq!(
            p.mark_done(&cancelled, STUDENT, at(41)),
            Err(BookingPracticeError::BookingCancelled)
        );
        assert_eq!(
            p.unmark_done(&cancelled, STUDENT),
            Err(BookingPracticeError::BookingCancelled)
        );
        // 本人でない判定が先
        assert_eq!(
            p.mark_done(&cancelled, OTHER_STUDENT, at(41)),
            Err(BookingPracticeError::NotOwnBooking)
        );
    }
}
