use std::time::SystemTime;

use domain::{identity::AccountId, matching::CoachStudentNote, profile::DisplayName};

use super::{CoachStudentLookup, NoteLesson};
use crate::{Unavailable, identity::AccountRepository};

/// 1 人の生徒のメモの詳細（契約の `CoachStudentNoteDetail`）。保存・削除の応答も同じ形。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudentNoteDetail {
    pub student_id: AccountId,
    /// 表示名。アカウントが引けなければ `None`
    pub display_name: Option<DisplayName>,
    /// メモが無ければ `None`
    pub note: Option<CoachStudentNote>,
    /// キャンセル済みでなく、開始が今以降で最も早いレッスン
    pub next_lesson: Option<NoteLesson>,
    /// キャンセル済みでなく、開始が今より前で最も遅いレッスン
    pub previous_lesson: Option<NoteLesson>,
}

impl StudentNoteDetail {
    /// `note` に、表示名（`accounts`）と前後のレッスン（`students`）を添えて組み立てる。3 つのユースケースで共通。
    pub(super) async fn assemble(
        accounts: &impl AccountRepository,
        students: &impl CoachStudentLookup,
        now: SystemTime,
        coach: AccountId,
        student: AccountId,
        note: Option<CoachStudentNote>,
    ) -> Result<Self, Unavailable> {
        let display_name = accounts
            .find(student)
            .await?
            .map(|account| account.display_name().clone());
        let (next_lesson, previous_lesson) = students.lessons_around(coach, student, now).await?;
        Ok(Self {
            student_id: student,
            display_name,
            note,
            next_lesson,
            previous_lesson,
        })
    }
}
