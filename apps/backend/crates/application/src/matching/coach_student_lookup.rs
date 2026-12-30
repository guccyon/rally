use std::{future::Future, time::SystemTime};

use domain::identity::AccountId;

use super::{CoachStudentContact, NoteLesson};
use crate::Unavailable;

/// コーチの「自分の生徒」と、メモに添えるレッスンの日時を読むポート（scheduling・async-lesson を読むだけ）。
/// 「自分の生徒」の判定はここ 1 か所: そのコーチのスロットへの予約（状態を問わない）があるか、そのコーチに動画を
/// 送った生徒。一度成り立てば消えない。実装はテスト・ローカル起動用の
/// [`crate::in_memory::InMemoryCoachStudentLookup`]、Postgres の実装は `infra::PgCoachStudentLookup`。
pub trait CoachStudentLookup: Send + Sync {
    /// コーチ `coach` の生徒と、それぞれの直近の接点の時刻（並びは決めない。並べるのはユースケース）。
    fn list_students(
        &self,
        coach: AccountId,
    ) -> impl Future<Output = Result<Vec<CoachStudentContact>, Unavailable>> + Send;

    /// `student` はコーチ `coach` の生徒か。
    fn is_student_of(
        &self,
        coach: AccountId,
        student: AccountId,
    ) -> impl Future<Output = Result<bool, Unavailable>> + Send;

    /// 今 `now` の前後のレッスン（次, 前回）。次はキャンセル済みでなく開始が `now` 以降で最も早いもの（`now` と
    /// 同じ開始は次）、前回は開始が `now` より前で最も遅いもの。
    fn lessons_around(
        &self,
        coach: AccountId,
        student: AccountId,
        now: SystemTime,
    ) -> impl Future<Output = Result<(Option<NoteLesson>, Option<NoteLesson>), Unavailable>> + Send;
}
