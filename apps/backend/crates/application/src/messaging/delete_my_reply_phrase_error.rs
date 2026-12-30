use domain::messaging::MessagingError;

use crate::Unavailable;

#[derive(Debug)]
pub enum DeleteMyReplyPhraseError {
    /// 判定の違反（題・本文の誤り・件数の上限・無い定型文・版の衝突。保存先が断った同時の 2 つ目の衝突も
    /// [`MessagingError::ReplyPhraseRevisionConflict`]）。境界が 409 / 422 / 404 にする所を 1 か所にするため揃える
    Rejected(MessagingError),
    /// 保存先の障害
    Unavailable(Unavailable),
}

impl From<Unavailable> for DeleteMyReplyPhraseError {
    fn from(error: Unavailable) -> Self {
        Self::Unavailable(error)
    }
}

impl From<MessagingError> for DeleteMyReplyPhraseError {
    fn from(error: MessagingError) -> Self {
        Self::Rejected(error)
    }
}
