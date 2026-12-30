//! 本部が見るキャンセルされた予約の一覧（`GET /bookings/cancelled`）。コーチと生徒の表示名をアカウントの保存先から読んで
//! 添え、競技で絞るときはコーチのアカウントも同じ保存先から読む。本部がキャンセルして理由の記録がない予約のお休みの記録
//! （理由 `coach_leave` を戻す）は予約の保存先（`CoachLeaveRepository` を兼ねる `ports.bookings()`）から読む。

use application::{
    profile::{
        ProfileCoachAccountLookup, ProfileCoachDisplayNameLookup, ProfileStudentDisplayNameLookup,
    },
    scheduling::ListCancelledBookings,
};
use axum::Router;

use crate::ports::Ports;

pub(super) fn router<P: Ports>(ports: &P) -> Router {
    interface::headquarters_cancelled_bookings_router(
        ListCancelledBookings::new(
            ports.bookings(),
            ProfileCoachAccountLookup::new(ports.accounts()),
            ProfileCoachDisplayNameLookup::new(ports.accounts()),
            ProfileStudentDisplayNameLookup::new(ports.accounts()),
            ports.clock(),
        ),
        ports.tokens(),
    )
}
