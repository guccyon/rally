use std::{
    collections::{BTreeMap, BTreeSet},
    future::ready,
};

use domain::scheduling::{Booking, BookingId, BookingLessonGoal, BookingLessonGoalError};

use super::{BookingLessonGoalRepository, SaveBookingLessonGoalError};
use crate::Unavailable;

/// 「やりたいこと」を 1 つも持たない保存先。一覧のユースケース（[`super::ListMyBookings`]・[`super::ListCoachBookings`]）の
/// 既定で、`with_lesson_goals` で本物の保存先に差し替えるまで、一覧の「やりたいこと」は空になる。
/// 読むだけの用途で、保存は使わない（呼ぶと保存先の障害として返す）。
#[derive(Debug, Clone, Copy, Default)]
pub struct NoBookingLessonGoals;

impl BookingLessonGoalRepository for NoBookingLessonGoals {
    fn find_many(
        &self,
        _booking_ids: &BTreeSet<BookingId>,
    ) -> impl Future<Output = Result<BTreeMap<BookingId, BookingLessonGoal>, Unavailable>> + Send
    {
        ready(Ok(BTreeMap::new()))
    }

    fn save<F>(
        &self,
        _booking_id: BookingId,
        _write: F,
    ) -> impl Future<Output = Result<BookingLessonGoal, SaveBookingLessonGoalError>> + Send
    where
        F: FnOnce(
                &Booking,
                Option<&BookingLessonGoal>,
            ) -> Result<BookingLessonGoal, BookingLessonGoalError>
            + Send,
    {
        ready(Err(SaveBookingLessonGoalError::Unavailable(
            Unavailable::new("「やりたいこと」の保存先が組み立てられていない"),
        )))
    }
}
