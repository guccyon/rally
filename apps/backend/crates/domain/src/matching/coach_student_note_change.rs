// 受け入れの試験は `coach_student_note.rs` の判定の試験が使う。型の本体は作り手がここに足す。
// 形は design/architecture.md §3.2:
// `pub enum CoachStudentNoteChange { Create(CoachStudentNote), Update(CoachStudentNote), Delete, Unchanged }`
// 派生は `Debug, Clone, PartialEq, Eq`（試験が `assert_eq!` で比べる）。
