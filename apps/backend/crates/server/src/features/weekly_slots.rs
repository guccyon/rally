//! 毎週のまとめ公開（`POST /slots/weekly-preview`・`POST /slots/weekly`）。

use application::{
    catalog::CatalogLessonMenuLookup,
    scheduling::{PreviewWeeklySlots, PublishWeeklySlots},
};
use axum::Router;

use crate::ports::Ports;

pub(super) fn router<P: Ports>(ports: &P) -> Router {
    interface::weekly_slots_router(
        PreviewWeeklySlots::new(
            ports.slots(),
            CatalogLessonMenuLookup::new(ports.lesson_menus()),
            ports.clock(),
        ),
        PublishWeeklySlots::new(
            ports.slots(),
            CatalogLessonMenuLookup::new(ports.lesson_menus()),
            ports.analytics(),
            ports.clock(),
        ),
        ports.tokens(),
    )
}
