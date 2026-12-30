use domain::matching::MatchingError;

use crate::Unavailable;

#[derive(Debug)]
pub enum DeleteMyStudentNoteError {
    /// 自分の生徒でない（いない生徒も同じ）かつメモも無い
    NotFound,
    /// 判定の違反。版の衝突（保存先が断った同時の 2 つ目も）は [`MatchingError::NoteRevisionConflict`]、長すぎは
    /// [`MatchingError::NoteTooLong`]。境界が 409 / 422 にする所を 1 か所にするため揃える
    Rejected(MatchingError),
    /// 保存先の障害
    Unavailable(Unavailable),
}

impl From<Unavailable> for DeleteMyStudentNoteError {
    fn from(error: Unavailable) -> Self {
        Self::Unavailable(error)
    }
}

impl From<MatchingError> for DeleteMyStudentNoteError {
    fn from(error: MatchingError) -> Self {
        Self::Rejected(error)
    }
}
