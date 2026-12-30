use crate::Unavailable;

#[derive(Debug)]
pub enum GetMyStudentNoteError {
    /// 自分の生徒でない（いない生徒も同じ。生徒の存在を明かさない）かつメモも無い
    NotFound,
    /// 保存先の障害
    Unavailable(Unavailable),
}

impl From<Unavailable> for GetMyStudentNoteError {
    fn from(error: Unavailable) -> Self {
        Self::Unavailable(error)
    }
}
