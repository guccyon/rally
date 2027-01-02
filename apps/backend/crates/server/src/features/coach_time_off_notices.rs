//! コーチの休みの予告（コーチの `GET`・`POST /coaches/me/time-off-notices`、`PUT`・`DELETE /coaches/me/time-off-notices/{notice_id}`。
//! 生徒の `GET /coaches/{coach_id}/time-off-notices`）。予告の保存先と時計を渡す。生徒の読み取りの 404 は、コーチの紹介
//! （`getCoachProfile`）と同じ判定をユースケースが通して決める。

use application::scheduling::{
    CreateMyCoachTimeOffNotice, ListCoachTimeOffNoticesForStudent, ListMyCoachTimeOffNotices,
    UpdateMyCoachTimeOffNotice, WithdrawMyCoachTimeOffNotice,
};
use axum::Router;

use crate::ports::Ports;

pub(super) fn router<P: Ports>(ports: &P) -> Router {
    interface::coach_time_off_notices_router(
        ListMyCoachTimeOffNotices::new(ports.coach_time_off_notices(), ports.clock()),
        CreateMyCoachTimeOffNotice::new(ports.coach_time_off_notices(), ports.clock()),
        UpdateMyCoachTimeOffNotice::new(ports.coach_time_off_notices(), ports.clock()),
        WithdrawMyCoachTimeOffNotice::new(ports.coach_time_off_notices(), ports.clock()),
        ports.tokens(),
    )
    .merge(interface::student_coach_time_off_notices_router(
        ListCoachTimeOffNoticesForStudent::new(
            ports.coach_time_off_notices(),
            ports.accounts(),
            ports.clock(),
        ),
        ports.tokens(),
    ))
}
