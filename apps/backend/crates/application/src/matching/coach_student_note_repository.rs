use std::future::Future;

use domain::{
    identity::AccountId,
    matching::{CoachStudentNote, CoachStudentNoteChange, CoachStudentNoteRevision},
};

use super::NoteSaveError;
use crate::Unavailable;

/// コーチの生徒のメモの保存先のポート。実装はテスト・ローカル起動用の
/// [`crate::in_memory::InMemoryCoachStudentNoteRepository`]、Postgres の実装は `infra::PgCoachStudentNoteRepository`。
///
/// コーチと生徒の組に 1 行。読むのも書くのも、呼んだコーチの行だけ（コーチの ID で引く）。
pub trait CoachStudentNoteRepository: Send + Sync {
    /// コーチ `coach` の、生徒 `student` のメモ。
    fn find(
        &self,
        coach: AccountId,
        student: AccountId,
    ) -> impl Future<Output = Result<Option<CoachStudentNote>, Unavailable>> + Send;

    /// コーチ `coach` のメモすべて（並びは決めない）。
    fn list_by_coach(
        &self,
        coach: AccountId,
    ) -> impl Future<Output = Result<Vec<CoachStudentNote>, Unavailable>> + Send;

    /// 判定の結果 `change` を、コーチ `coach` の生徒 `student` の行に反映する。`previous` は判定のもとにした今の版
    /// （メモが無かったなら `None`）。
    ///
    /// Create は行が無いときだけ入れ（`INSERT ... ON CONFLICT DO NOTHING`）、Update・Delete は行の版が `previous`
    /// のときだけ反映する（`WHERE revision = 前の版`）。条件に合わず 0 行なら [`NoteSaveError::Conflict`]
    /// （同時に保存した 2 つ目を断る）。Unchanged は何もしない。
    fn apply(
        &self,
        coach: AccountId,
        student: AccountId,
        change: &CoachStudentNoteChange,
        previous: Option<CoachStudentNoteRevision>,
    ) -> impl Future<Output = Result<(), NoteSaveError>> + Send;
}
