//! 生徒の「次までの練習」の「やった」の記録・取り消し（`PUT`・`DELETE /bookings/{booking_id}/practice/done`）。
//! 「次までの練習」の保存先と時計を渡す。

use application::scheduling::MarkMyBookingPracticeDone;
use axum::Router;

use crate::ports::Ports;

pub(super) fn router<P: Ports>(ports: &P) -> Router {
    interface::my_booking_practices_router(
        MarkMyBookingPracticeDone::new(ports.booking_practices(), ports.clock()),
        ports.tokens(),
    )
}
