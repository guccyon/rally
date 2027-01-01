//! 予約の「やりたいこと」の保存（`PUT /bookings/{booking_id}/lesson-goal`）。
//! 「やりたいこと」の保存先と時計を渡す。

use application::scheduling::SaveMyBookingLessonGoal;
use axum::Router;

use crate::ports::Ports;

pub(super) fn router<P: Ports>(ports: &P) -> Router {
    interface::my_booking_lesson_goals_router(
        SaveMyBookingLessonGoal::new(ports.booking_lesson_goals(), ports.clock()),
        ports.tokens(),
    )
}
