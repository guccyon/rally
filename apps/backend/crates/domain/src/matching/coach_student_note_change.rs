use super::CoachStudentNote;

/// 保存・削除の判定の結果（保存先に何をするか）。DB に触れない判定の出力で、保存先が前の版を条件に実行する。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoachStudentNoteChange {
    /// 新しく作る（版 1）
    Create(CoachStudentNote),
    /// 直す（版 n+1）
    Update(CoachStudentNote),
    /// 消す
    Delete,
    /// 何もしない
    Unchanged,
}
