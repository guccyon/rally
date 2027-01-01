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
        let _ = (&self.goals, &self.clock, student_id, booking_id, body);
        todo!("t-700 の実装の仕事が書く")
    }
}
