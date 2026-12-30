use std::fmt;

/// 生徒のキャンセルの答え（[`super::StudentCancelAnswer`]・[`super::BookingCancelReasonNote`]）を作るときの違反。
///
/// キャンセルの成否の規則（[`super::SchedulingError`]）とは分ける（答えはキャンセルの成否・回数の消費に効かない）。
/// 利用者に見せる文言と HTTP の状態は境界（interface）が変種から決める。[`fmt::Display`] はデバッグ用。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StudentCancelAnswerError {
    /// 生徒が付けられない理由（[`super::BookingCancelReason::is_student_selectable`] が false）
    NotStudentSelectable,
    /// 理由が「そのほか」でないのに一言がある
    NoteWithoutOther,
    /// 一言が長すぎる（`max` 文字まで）
    NoteTooLong { max: usize },
}

impl fmt::Display for StudentCancelAnswerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for StudentCancelAnswerError {}
