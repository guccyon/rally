use crate::Unavailable;

/// [`super::CoachStudentNoteRepository::apply`] の失敗。
#[derive(Debug)]
pub enum NoteSaveError {
    /// 前の版が合わない・既に行がある（同時に保存した 2 つ目）。何も変えていない
    Conflict,
    /// 保存先の障害
    Unavailable(Unavailable),
}

impl From<Unavailable> for NoteSaveError {
    fn from(error: Unavailable) -> Self {
        Self::Unavailable(error)
    }
}
