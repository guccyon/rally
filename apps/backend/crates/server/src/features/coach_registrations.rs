//! コーチの登録（`POST /coaches`。本部）。行動イベントは、コーチの登録では発火しない（`RegisterAccount` が生徒のときだけ発火する）。

use application::identity::RegisterAccount;
use axum::Router;

use crate::ports::Ports;

pub(super) fn router<P: Ports>(ports: &P) -> Router {
    interface::coach_registrations_router(
        RegisterAccount::new(ports.accounts(), ports.analytics(), ports.clock()),
        ports.tokens(),
    )
}
