use domain::{
    identity::AccountId,
    scheduling::{BookingId, BookingPractice},
};

use super::{BookingPracticeRepository, MarkBookingPracticeError};
use crate::clock::Clock;

/// 生徒が自分の予約の「次までの練習」に「やった」を記録する（`done: true`）・取り消す（`done: false`）ユースケース。
/// どちらも冪等で、反転の操作は持たない。規則は domain の [`BookingPractice::mark_done`]・[`BookingPractice::unmark_done`]。
pub struct MarkMyBookingPracticeDone<R, C> {
    practices: R,
    clock: C,
}

impl<R, C> MarkMyBookingPracticeDone<R, C>
where
    R: BookingPracticeRepository,
    C: Clock,
{
    pub fn new(practices: R, clock: C) -> Self {
        Self { practices, clock }
    }

    pub async fn execute(
        &self,
        student_id: AccountId,
        booking_id: BookingId,
        done: bool,
    ) -> Result<BookingPractice, MarkBookingPracticeError> {
        let now = self.clock.now();
        self.practices
            .save_done(booking_id, move |booking, practice| {
                // 練習が無くても、先に本人の予約か・キャンセル済みでないかを確かめる（契約の判定順）
                BookingPractice::ensure_markable(booking, student_id)
                    .map_err(MarkBookingPracticeError::Rejected)?;
                let practice = practice.ok_or(MarkBookingPracticeError::PracticeNotFound)?;
                if done {
                    practice.mark_done(booking, student_id, now)
                } else {
                    practice.unmark_done(booking, student_id)
                }
                .map_err(MarkBookingPracticeError::Rejected)
            })
            .await
    }
}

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
    const OTHER_STUDENT: AccountId = AccountId::from_u128(2);
    const COACH: AccountId = AccountId::from_u128(7);
    const BOOKING: BookingId = BookingId::from_u128(100);

    fn at(hour: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(hour * 3600)
    }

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
            unreachable!("記録では引かない")
        }

        async fn save_body<F>(
            &self,
            _booking_id: BookingId,
            _write: F,
        ) -> Result<BookingPractice, SaveBookingPracticeError>
        where
            F: FnOnce(
                    &Booking,
                    Option<&BookingPractice>,
                ) -> Result<BookingPractice, BookingPracticeError>
                + Send,
        {
            unreachable!("記録では本文を保存しない")
        }

        async fn save_done<F>(
            &self,
            booking_id: BookingId,
            change: F,
        ) -> Result<BookingPractice, MarkBookingPracticeError>
        where
            F: FnOnce(
                    &Booking,
                    Option<&BookingPractice>,
                ) -> Result<BookingPractice, MarkBookingPracticeError>
                + Send,
        {
            if self.booking.id() != booking_id {
                return Err(MarkBookingPracticeError::BookingNotFound);
            }
            let mut slot = self.practice.lock().unwrap();
            let changed = change(&self.booking, slot.as_ref())?;
            *slot = Some(changed.clone());
            Ok(changed)
        }
    }

    fn body(text: &str) -> BookingPracticeBody {
        BookingPracticeBody::parse(text).unwrap()
    }

    fn practice(done_at: Option<SystemTime>) -> BookingPractice {
        BookingPractice::restore(BOOKING, body("素振り"), at(11), at(12), done_at)
    }

    fn use_case(
        status: BookingStatus,
        practice: Option<BookingPractice>,
        now_hour: u64,
    ) -> MarkMyBookingPracticeDone<FakePractices, FixedClock> {
        MarkMyBookingPracticeDone::new(
            FakePractices::new(status, practice),
            FixedClock(at(now_hour)),
        )
    }

    fn saved(u: &MarkMyBookingPracticeDone<FakePractices, FixedClock>) -> Option<BookingPractice> {
        u.practices.practice.lock().unwrap().clone()
    }

    #[tokio::test]
    async fn marking_stamps_now_and_leaves_body_and_updated_at() {
        let u = use_case(BookingStatus::Confirmed, Some(practice(None)), 40);
        let p = u.execute(STUDENT, BOOKING, true).await.unwrap();
        assert_eq!(p.done_at(), Some(at(40)));
        assert_eq!(p.body().as_str(), "素振り");
        assert_eq!((p.created_at(), p.updated_at()), (at(11), at(12)));
        assert_eq!(saved(&u), Some(p));
    }

    #[tokio::test]
    async fn marking_twice_keeps_the_first_done_at() {
        let u = use_case(BookingStatus::Confirmed, Some(practice(Some(at(20)))), 40);
        let p = u.execute(STUDENT, BOOKING, true).await.unwrap();
        assert_eq!(p.done_at(), Some(at(20)));
        assert_eq!(saved(&u).unwrap().done_at(), Some(at(20)));
    }

    #[tokio::test]
    async fn unmarking_clears_and_is_idempotent() {
        let u = use_case(BookingStatus::Confirmed, Some(practice(Some(at(20)))), 40);
        let p = u.execute(STUDENT, BOOKING, false).await.unwrap();
        assert_eq!(p.done_at(), None);
        assert_eq!(p.body().as_str(), "素振り");
        assert_eq!(p.updated_at(), at(12));
        // 未記録への取り消しは何も変えず成功
        let again = u.execute(STUDENT, BOOKING, false).await.unwrap();
        assert_eq!(again, p);
    }

    #[tokio::test]
    async fn marking_is_allowed_before_the_next_lesson_and_after_the_start_alike() {
        // 生徒はいつでも記録・取り消しできる（開始前・後を問わない）
        for now in [1, 12, 500] {
            let u = use_case(BookingStatus::Confirmed, Some(practice(None)), now);
            assert!(u.execute(STUDENT, BOOKING, true).await.is_ok(), "now={now}");
        }
    }

    #[tokio::test]
    async fn another_student_is_not_own_booking_and_nothing_changes() {
        let before = practice(Some(at(20)));
        for done in [true, false] {
            let u = use_case(BookingStatus::Confirmed, Some(before.clone()), 40);
            let result = u.execute(OTHER_STUDENT, BOOKING, done).await;
            assert!(
                matches!(
                    result,
                    Err(MarkBookingPracticeError::Rejected(
                        BookingPracticeError::NotOwnBooking
                    ))
                ),
                "done={done}: {result:?}"
            );
            assert_eq!(saved(&u), Some(before.clone()));
        }
    }

    #[tokio::test]
    async fn cancelled_booking_is_rejected() {
        let before = practice(None);
        for done in [true, false] {
            let u = use_case(BookingStatus::Cancelled, Some(before.clone()), 40);
            let result = u.execute(STUDENT, BOOKING, done).await;
            assert!(
                matches!(
                    result,
                    Err(MarkBookingPracticeError::Rejected(
                        BookingPracticeError::BookingCancelled
                    ))
                ),
                "done={done}: {result:?}"
            );
            assert_eq!(saved(&u), Some(before.clone()));
        }
    }

    #[tokio::test]
    async fn without_a_practice_the_booking_is_checked_first_then_practice_not_found() {
        for done in [true, false] {
            // 練習の無いキャンセル済み予約 → BookingCancelled
            let u = use_case(BookingStatus::Cancelled, None, 40);
            let result = u.execute(STUDENT, BOOKING, done).await;
            assert!(
                matches!(
                    result,
                    Err(MarkBookingPracticeError::Rejected(
                        BookingPracticeError::BookingCancelled
                    ))
                ),
                "done={done}: {result:?}"
            );
            // 練習の無いほかの生徒の予約 → NotOwnBooking（キャンセル済みでも本人確認が先）
            for status in [BookingStatus::Confirmed, BookingStatus::Cancelled] {
                let u = use_case(status, None, 40);
                let result = u.execute(OTHER_STUDENT, BOOKING, done).await;
                assert!(
                    matches!(
                        result,
                        Err(MarkBookingPracticeError::Rejected(
                            BookingPracticeError::NotOwnBooking
                        ))
                    ),
                    "done={done} {status:?}: {result:?}"
                );
            }
            // 練習の無い本人のキャンセル済みでない予約 → PracticeNotFound
            let u = use_case(BookingStatus::Confirmed, None, 40);
            assert!(matches!(
                u.execute(STUDENT, BOOKING, done).await,
                Err(MarkBookingPracticeError::PracticeNotFound)
            ));
            assert!(saved(&u).is_none());
        }
    }

    #[tokio::test]
    async fn no_practice_is_practice_not_found_and_unknown_booking_is_booking_not_found() {
        for done in [true, false] {
            let u = use_case(BookingStatus::Confirmed, None, 40);
            assert!(matches!(
                u.execute(STUDENT, BOOKING, done).await,
                Err(MarkBookingPracticeError::PracticeNotFound)
            ));
            assert!(saved(&u).is_none(), "練習は作らない");
            assert!(matches!(
                u.execute(STUDENT, BookingId::from_u128(999), done).await,
                Err(MarkBookingPracticeError::BookingNotFound)
            ));
        }
    }
}
