use domain::{identity::AccountId, matching::CoachStudentNote, profile::DisplayName};

/// 生徒のメモの一覧の 1 件。一覧の冒頭は境界が `note.body().excerpt()` で作る。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudentNoteListing {
    pub student_id: AccountId,
    /// 表示名。アカウントが引けなければ `None`
    pub display_name: Option<DisplayName>,
    /// メモがあるときだけ
    pub note: Option<CoachStudentNote>,
}
