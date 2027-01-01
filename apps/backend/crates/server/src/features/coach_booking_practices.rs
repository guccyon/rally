//! コーチの「次までの練習」の保存（`PUT /coaches/me/bookings/{booking_id}/practice`）。
//! 「次までの練習」の保存先と時計を渡す。

use application::scheduling::SaveMyCoachBookingPractice;
use axum::Router;

use crate::ports::Ports;

pub(super) fn router<P: Ports>(ports: &P) -> Router {
    interface::coach_booking_practices_router(
        SaveMyCoachBookingPractice::new(ports.booking_practices(), ports.clock()),
        ports.tokens(),
    )
}
