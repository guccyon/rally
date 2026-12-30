use std::fmt;

/// matching（マッチング）の不変条件の違反。お気に入りに入れるとき・生徒のメモを保存するときに返す。
///
/// 利用者に見せる文言と HTTP の状態は境界（interface）が変種から決める。[`fmt::Display`] はデバッグ用。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatchingError {
    /// お気に入りに入れようとしたアカウントが生徒でない（お気に入りを持てるのは生徒だけ）
    NotAStudent,
    /// お気に入りに入れようとした相手がコーチでない
    NotACoach,
    /// コーチの生徒のメモの本文が 2000 コードポイントを超えた
    NoteTooLong,
    /// コーチの生徒のメモの版が、ほかの画面で変わっている（古い版での保存・削除）
    NoteRevisionConflict,
}

impl fmt::Display for MatchingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

impl std::error::Error for MatchingError {}
