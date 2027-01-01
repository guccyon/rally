// 受け入れの試験（実装より先に書いた。本体の `SaveMyCoachBookingPractice<R, C>` は実装の担当がこの試験の上に足す。
// 倣う先は `save_my_booking_lesson_goal.rs`）。期待する振る舞い:
// `execute(coach_id, booking_id, body)` は、保存先の `save_body` に「予約と今の練習を `BookingPractice::write` に渡す」
// クロージャを渡し、時刻は `Clock` から取る。断りは `SaveBookingPracticeError::Rejected(..)`（domain の順 NotOwnSlot →
// BookingCancelled → NotStarted）・予約が無ければ `BookingNotFound`。断られたら保存済みの練習は変わらない。
// 直しても `done_at` は残る。

#[cfg(test)]
mod tests {
    use std::{
        collections::{BTreeMap, BTreeSet},
        sync::Mutex,
        time::{Duration, SystemTime},
    };

    use domain::{
        catalog::Sport,
        identity::AccountId,
        scheduling::{
            Booking, BookingId, BookingPractice, BookingPracticeBody, BookingPracticeError,
            BookingStatus, Slot, SlotId, SlotSeats, SlotStatus,
        },
    };

    use super::*;
    use crate::{
        Unavailable,
        in_memory::FixedClock,
        scheduling::{
            BookingPracticeRepository, MarkBookingPracticeError, SaveBookingPracticeError,
        },
    };

    const STUDENT: AccountId = AccountId::from_u128(1);
    const COACH: AccountId = AccountId::from_u128(7);
    const OTHER_COACH: AccountId = AccountId::from_u128(8);
    const BOOKING: BookingId = BookingId::from_u128(100);

    fn at(hour: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(hour * 3600)
    }

    /// 10 時開始の枠の予約（コーチは `COACH`）を 1 件だけ持つ保存先。`save_body` は予約と今の練習を `write` に渡し、
    /// `Ok` なら置き換える。
    struct FakePractices {
        booking: Booking,
        practice: Mutex<Option<BookingPractice>>,
    }

    impl FakePractices {
        fn new(status: BookingStatus, practice: Option<BookingPractice>) -> Self {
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
            let booking = Booking::restore(
                BOOKING,
                STUDENT,
                &slot,
                false,
                status,
                at(0),
                None,
                (status == BookingStatus::Cancelled).then(|| at(2)),
            );
            Self {
                booking,
                practice: Mutex::new(practice),
            }
        }
    }

    impl BookingPracticeRepository for FakePractices {
        async fn find_many(
            &self,
            _ids: &BTreeSet<BookingId>,
        ) -> Result<BTreeMap<BookingId, BookingPractice>, Unavailable> {
            unreachable!("保存では引かない")
        }

        async fn save_body<F>(
            &self,
            booking_id: BookingId,
            write: F,
        ) -> Result<BookingPractice, SaveBookingPracticeError>
        where
            F: FnOnce(
                    &Booking,
                    Option<&BookingPractice>,
                ) -> Result<BookingPractice, BookingPracticeError>
                + Send,
        {
            if self.booking.id() != booking_id {
                return Err(SaveBookingPracticeError::BookingNotFound);
            }
            let mut slot = self.practice.lock().unwrap();
            let practice =
                write(&self.booking, slot.as_ref()).map_err(SaveBookingPracticeError::Rejected)?;
            *slot = Some(practice.clone());
            Ok(practice)
        }

        async fn save_done<F>(
            &self,
            _booking_id: BookingId,
            _change: F,
        ) -> Result<BookingPractice, MarkBookingPracticeError>
        where
            F: FnOnce(&Booking, &BookingPractice) -> Result<BookingPractice, BookingPracticeError>
                + Send,
        {
            unreachable!("本文の保存では記録を触らない")
        }
    }

    fn body(text: &str) -> BookingPracticeBody {
        BookingPracticeBody::parse(text).unwrap()
    }

    fn use_case(
        practices: FakePractices,
        now_hour: u64,
    ) -> SaveMyCoachBookingPractice<FakePractices, FixedClock> {
        SaveMyCoachBookingPractice::new(practices, FixedClock(at(now_hour)))
    }

    #[tokio::test]
    async fn first_save_stamps_the_clock_time_without_done_at() {
        let p = use_case(FakePractices::new(BookingStatus::Confirmed, None), 12)
            .execute(COACH, BOOKING, body("素振りを 50 回"))
            .await
            .unwrap();
        assert_eq!(p.booking_id(), BOOKING);
        assert_eq!(p.body().as_str(), "素振りを 50 回");
        assert_eq!((p.created_at(), p.updated_at()), (at(12), at(12)));
        assert_eq!(p.done_at(), None);
    }

    #[tokio::test]
    async fn saving_exactly_at_the_start_is_accepted() {
        assert!(
            use_case(FakePractices::new(BookingStatus::Confirmed, None), 10)
                .execute(COACH, BOOKING, body("a"))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn rewrite_keeps_created_at_and_done_at_and_is_saved() {
        let previous = BookingPractice::restore(BOOKING, body("前"), at(11), at(11), Some(at(20)));
        let use_case = use_case(
            FakePractices::new(BookingStatus::Confirmed, Some(previous)),
            30,
        );
        let p = use_case.execute(COACH, BOOKING, body("後")).await.unwrap();
        assert_eq!(p.body().as_str(), "後");
        assert_eq!((p.created_at(), p.updated_at()), (at(11), at(30)));
        assert_eq!(p.done_at(), Some(at(20)));
        assert_eq!(use_case.practices_saved(), Some(p));
    }

    #[tokio::test]
    async fn rejections_come_from_the_domain_in_order_and_leave_the_saved_practice() {
        let previous = BookingPractice::restore(BOOKING, body("前"), at(11), at(11), None);
        for (status, coach, now, expected) in [
            (
                BookingStatus::Confirmed,
                OTHER_COACH,
                12,
                BookingPracticeError::NotOwnSlot,
            ),
            (
                BookingStatus::Cancelled,
                OTHER_COACH,
                3,
                BookingPracticeError::NotOwnSlot,
            ),
            (
                BookingStatus::Cancelled,
                COACH,
                12,
                BookingPracticeError::BookingCancelled,
            ),
            (
                BookingStatus::Cancelled,
                COACH,
                3,
                BookingPracticeError::BookingCancelled,
            ),
            (
                BookingStatus::Confirmed,
                COACH,
                9,
                BookingPracticeError::NotStarted,
            ),
        ] {
            let use_case = use_case(FakePractices::new(status, Some(previous.clone())), now);
            let result = use_case.execute(coach, BOOKING, body("後")).await;
            assert!(
                matches!(&result, Err(SaveBookingPracticeError::Rejected(e)) if *e == expected),
                "{status:?} {coach:?} {now}: {result:?}"
            );
            assert_eq!(use_case.practices_saved(), Some(previous.clone()));
        }
    }

    #[tokio::test]
    async fn unknown_booking_is_not_found() {
        let result = use_case(FakePractices::new(BookingStatus::Confirmed, None), 12)
            .execute(COACH, BookingId::from_u128(999), body("x"))
            .await;
        assert!(matches!(
            result,
            Err(SaveBookingPracticeError::BookingNotFound)
        ));
    }

    // 試験のための読み口。本体のフィールド名（`practices`）は実装の担当が `self.practices` で持つ前提（倣う先の `goals` と同じ）。
    impl SaveMyCoachBookingPractice<FakePractices, FixedClock> {
        fn practices_saved(&self) -> Option<BookingPractice> {
            self.practices.practice.lock().unwrap().clone()
        }
    }
}
