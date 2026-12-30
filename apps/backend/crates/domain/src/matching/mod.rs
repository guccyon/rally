//! matching: マッチング（specs/context-map.yaml。検索・推薦・リクエスト・担当コーチの確定）。
//!
//! 生徒が気に入ったコーチを残しておくお気に入り（[`FavoriteCoach`]。glossary の favorite_coach）。お気に入りに入れられるのは
//! 生徒だけで、入れる相手はコーチだけ。同じ生徒と同じコーチの組は 1 つ（何度入れても 1 件）で、保存先がその組で守る。
//!
//! コーチが生徒ごとに残す自分だけのメモ（[`CoachStudentNote`]。glossary の coach_student_note）。保存・削除の判定
//! （[`CoachStudentNote::decide_save`]・[`CoachStudentNote::decide_delete`]）は版を送り返す楽観的な排他で、DB に触れない。

mod coach_student_note;
mod coach_student_note_body;
mod coach_student_note_change;
mod coach_student_note_revision;
mod favorite_coach;
mod matching_error;

pub use coach_student_note::CoachStudentNote;
pub use coach_student_note_body::CoachStudentNoteBody;
pub use coach_student_note_change::CoachStudentNoteChange;
pub use coach_student_note_revision::CoachStudentNoteRevision;
pub use favorite_coach::FavoriteCoach;
pub use matching_error::MatchingError;
