//! コーチの定型文（`GET`・`POST /coaches/me/reply-phrases`、`PUT`・`DELETE /coaches/me/reply-phrases/{phrase_id}`）。
//! 定型文の保存先と時計を渡す。

use application::messaging::{
    CreateMyReplyPhrase, DeleteMyReplyPhrase, ListMyReplyPhrases, UpdateMyReplyPhrase,
};
use axum::Router;

use crate::ports::Ports;

pub(super) fn router<P: Ports>(ports: &P) -> Router {
    interface::coach_reply_phrases_router(
        ListMyReplyPhrases::new(ports.coach_reply_phrases()),
        CreateMyReplyPhrase::new(ports.coach_reply_phrases(), ports.clock()),
        UpdateMyReplyPhrase::new(ports.coach_reply_phrases(), ports.clock()),
        DeleteMyReplyPhrase::new(ports.coach_reply_phrases()),
        ports.tokens(),
    )
}
