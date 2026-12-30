use domain::messaging::MessagingError;

use crate::Unavailable;

/// [`super::CoachReplyPhraseRepository::create`] の失敗。
#[derive(Debug)]
pub enum ReplyPhraseCreateError {
    /// 判定の違反。持てる件数に達していれば [`MessagingError::ReplyPhraseLimitReached`]。何も足していない
    Rejected(MessagingError),
    /// 保存先の障害
    Unavailable(Unavailable),
}

impl From<Unavailable> for ReplyPhraseCreateError {
    fn from(error: Unavailable) -> Self {
        Self::Unavailable(error)
    }
}

impl From<MessagingError> for ReplyPhraseCreateError {
    fn from(error: MessagingError) -> Self {
        Self::Rejected(error)
    }
}
