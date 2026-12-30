/// 生徒のメモの一覧の絞り込み（契約の query `note`）。省けば全員。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteFilter {
    /// メモのある生徒だけ
    With,
    /// メモの無い生徒だけ
    Without,
}
