use domain::{
    identity::AccountId,
    scheduling::{BookingId, BookingLessonGoal, BookingLessonGoalBody},
};

use super::{BookingLessonGoalRepository, SaveBookingLessonGoalError};
use crate::clock::Clock;

/// 生徒が自分の予約の「やりたいこと」を書く（書き直す）ユースケース。`student_id` は認証した生徒のアカウント
/// （役割の確認は境界が行う）。書けるかの規則は domain の [`BookingLessonGoal::write`] の 1 か所。
pub struct SaveMyBookingLessonGoal<R, C> {
    goals: R,
    clock: C,
}

impl<R, C> SaveMyBookingLessonGoal<R, C>
where
    R: BookingLessonGoalRepository,
    C: Clock,
{
    pub fn new(goals: R, clock: C) -> Self {
        Self { goals, clock }
    }

    pub async fn execute(
        &self,
        student_id: AccountId,
        booking_id: BookingId,
        body: BookingLessonGoalBody,
    ) -> Result<BookingLessonGoal, SaveBookingLessonGoalError> {
        let now = self.clock.now();
        self.goals
            .save(booking_id, move |booking, previous| {
                BookingLessonGoal::write(booking, student_id, previous, body, now)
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
        scheduling::{
            Booking, BookingLessonGoalError, BookingStatus, Slot, SlotId, SlotSeats, SlotStatus,
        },
    };

    use super::*;
    use crate::{Unavailable, in_memory::FixedClock};

    const STUDENT: AccountId = AccountId::from_u128(1);
    const OTHER_STUDENT: AccountId = AccountId::from_u128(2);
    const COACH: AccountId = AccountId::from_u128(7);
    const BOOKING: BookingId = BookingId::from_u128(100);

    fn at(hour: u64) -> std::time::SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(hour * 3600)
    }

    /// 10 時開始の枠の予約（`STUDENT` のもの）を 1 件だけ持つ保存先。`save` は予約と今の分を `write` に渡し、`Ok` なら置き換える。
    struct FakeGoals {
        booking: Option<Booking>,
        goal: Mutex<Option<BookingLessonGoal>>,
    }

    impl FakeGoals {
        fn new(status: BookingStatus, goal: Option<BookingLessonGoal>) -> Self {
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
                booking: Some(booking),
                goal: Mutex::new(goal),
            }
        }
    }

    impl BookingLessonGoalRepository for FakeGoals {
        async fn find_many(
            &self,
            _booking_ids: &BTreeSet<BookingId>,
        ) -> Result<BTreeMap<BookingId, BookingLessonGoal>, Unavailable> {
            unreachable!("保存では引かない")
        }

        async fn save<F>(
            &self,
            booking_id: BookingId,
            write: F,
        ) -> Result<BookingLessonGoal, SaveBookingLessonGoalError>
        where
            F: FnOnce(
                    &Booking,
                    Option<&BookingLessonGoal>,
                ) -> Result<BookingLessonGoal, BookingLessonGoalError>
                + Send,
        {
            let booking = self
                .booking
                .as_ref()
                .filter(|b| b.id() == booking_id)
                .ok_or(SaveBookingLessonGoalError::BookingNotFound)?;
            let mut slot = self.goal.lock().unwrap();
            let goal =
                write(booking, slot.as_ref()).map_err(SaveBookingLessonGoalError::Rejected)?;
            *slot = Some(goal.clone());
            Ok(goal)
        }
    }

    fn body(text: &str) -> BookingLessonGoalBody {
        BookingLessonGoalBody::parse(text).unwrap()
    }

    fn use_case(goals: FakeGoals, now_hour: u64) -> SaveMyBookingLessonGoal<FakeGoals, FixedClock> {
        SaveMyBookingLessonGoal::new(goals, FixedClock(at(now_hour)))
    }

    #[tokio::test]
    async fn first_save_stamps_the_clock_time() {
        let goal = use_case(FakeGoals::new(BookingStatus::Confirmed, None), 3)
            .execute(STUDENT, BOOKING, body("サーブを見てほしい"))
            .await
            .unwrap();
        assert_eq!(goal.booking_id(), BOOKING);
        assert_eq!(goal.body().as_str(), "サーブを見てほしい");
        assert_eq!((goal.created_at(), goal.updated_at()), (at(3), at(3)));
    }

    #[tokio::test]
    async fn rewrite_keeps_created_at_and_is_saved() {
        let previous = BookingLessonGoal::restore(BOOKING, body("前"), at(1), at(1));
        let use_case = use_case(FakeGoals::new(BookingStatus::Pending, Some(previous)), 4);
        let goal = use_case
            .execute(STUDENT, BOOKING, body("後"))
            .await
            .unwrap();
        assert_eq!(goal.body().as_str(), "後");
        assert_eq!((goal.created_at(), goal.updated_at()), (at(1), at(4)));
        let saved = use_case.goals.goal.lock().unwrap().clone().unwrap();
        assert_eq!(saved, goal);
    }

    #[tokio::test]
    async fn rejections_come_from_the_domain_and_leave_the_saved_goal_as_it_was() {
        let previous = BookingLessonGoal::restore(BOOKING, body("前"), at(1), at(1));
        for (status, student, now, expected) in [
            (
                BookingStatus::Confirmed,
                OTHER_STUDENT,
                3,
                BookingLessonGoalError::NotOwnBooking,
            ),
            (
                BookingStatus::Cancelled,
                STUDENT,
                3,
                BookingLessonGoalError::BookingCancelled,
            ),
            (
                BookingStatus::Cancelled,
                STUDENT,
                12,
                BookingLessonGoalError::BookingCancelled,
            ),
            (
                BookingStatus::Confirmed,
                STUDENT,
                10,
                BookingLessonGoalError::LessonStarted,
            ),
        ] {
            let use_case = use_case(FakeGoals::new(status, Some(previous.clone())), now);
            let result = use_case.execute(student, BOOKING, body("後")).await;
            assert!(
                matches!(&result, Err(SaveBookingLessonGoalError::Rejected(e)) if *e == expected),
                "{status:?} {student:?} {now}: {result:?}"
            );
            assert_eq!(
                use_case.goals.goal.lock().unwrap().as_ref(),
                Some(&previous)
            );
        }
    }

    #[tokio::test]
    async fn unknown_booking_is_not_found() {
        let result = use_case(FakeGoals::new(BookingStatus::Confirmed, None), 3)
            .execute(STUDENT, BookingId::from_u128(999), body("x"))
            .await;
        assert!(matches!(
            result,
            Err(SaveBookingLessonGoalError::BookingNotFound)
        ));
    }
}
