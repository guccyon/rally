use crate::Unavailable;

/// [`super::CoachReplyPhraseRepository::apply`] の失敗。
#[derive(Debug)]
pub enum ReplyPhraseSaveError {
    /// 前の版が合わない・行が無い（同時に直した 2 つ目）。何も変えていない
    Conflict,
    /// 保存先の障害
    Unavailable(Unavailable),
}

impl From<Unavailable> for ReplyPhraseSaveError {
    fn from(error: Unavailable) -> Self {
        Self::Unavailable(error)
    }
}
