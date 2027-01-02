//! 生徒の「遅れの知らせ」の保存・取り消し（`PUT`・`DELETE /bookings/{booking_id}/lateness`）。
//! 「遅れの知らせ」の保存先と時計を渡す。

use application::scheduling::{NotifyMyBookingLateness, WithdrawMyBookingLateness};
use axum::Router;

use crate::ports::Ports;

pub(super) fn router<P: Ports>(ports: &P) -> Router {
    interface::my_booking_latenesses_router(
        NotifyMyBookingLateness::new(ports.booking_latenesses(), ports.clock()),
        WithdrawMyBookingLateness::new(ports.booking_latenesses(), ports.clock()),
        ports.tokens(),
    )
}
