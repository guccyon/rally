use domain::{
    identity::AccountId,
    matching::{CoachStudentNote, CoachStudentNoteRevision, MatchingError},
};

use super::{
    CoachStudentLookup, CoachStudentNoteRepository, DeleteMyStudentNoteError, NoteSaveError,
    StudentNoteDetail,
};
use crate::{clock::Clock, identity::AccountRepository};

/// 生徒のメモを消すユースケース（admin-web の `deleteMyStudentNote`。コーチが呼ぶ）。行動イベントも境界間イベントも
/// 発火しない。
///
/// 判定は domain の [`CoachStudentNote::decide_delete`]。メモが無ければ何もせず成功（何度消しても同じ）。版が違えば
/// [`MatchingError::NoteRevisionConflict`]（保存先が断った衝突も同じ）。自分の生徒でなく（いない生徒も同じ）メモも
/// 無ければ [`DeleteMyStudentNoteError::NotFound`]。応答は消したあとの詳細（`note` は `None`）。
pub struct DeleteMyStudentNote<N, S, R, C> {
    notes: N,
    students: S,
    accounts: R,
    clock: C,
}

impl<N, S, R, C> DeleteMyStudentNote<N, S, R, C>
where
    N: CoachStudentNoteRepository,
    S: CoachStudentLookup,
    R: AccountRepository,
    C: Clock,
{
    pub fn new(notes: N, students: S, accounts: R, clock: C) -> Self {
        Self {
            notes,
            students,
            accounts,
            clock,
        }
    }

    pub async fn execute(
        &self,
        coach: AccountId,
        student: AccountId,
        expected_revision: u32,
    ) -> Result<StudentNoteDetail, DeleteMyStudentNoteError> {
        // 版は 1 から。0 はどのメモの版でもないので、衝突として断る
        let expected = CoachStudentNoteRevision::new(expected_revision)
            .ok_or(MatchingError::NoteRevisionConflict)?;
        let current = self.notes.find(coach, student).await?;
        if current.is_none() && !self.students.is_student_of(coach, student).await? {
            return Err(DeleteMyStudentNoteError::NotFound);
        }
        let change = CoachStudentNote::decide_delete(current.as_ref(), expected)?;
        let previous = current.as_ref().map(CoachStudentNote::revision);
        match self.notes.apply(coach, student, &change, previous).await {
            Ok(()) => {}
            Err(NoteSaveError::Conflict) => {
                return Err(MatchingError::NoteRevisionConflict.into());
            }
            Err(NoteSaveError::Unavailable(error)) => return Err(error.into()),
        }
        Ok(StudentNoteDetail::assemble(
            &self.accounts,
            &self.students,
            self.clock.now(),
            coach,
            student,
            None,
        )
        .await?)
    }
}

#[cfg(test)]
mod tests {
    use domain::{identity::AccountId, matching::MatchingError};

    use crate::{
        in_memory::{FixedClock, InMemoryCoachStudentLookup, InMemoryCoachStudentNoteRepository},
        matching::{
            CoachStudentNoteRepository, DeleteMyStudentNote, DeleteMyStudentNoteError,
            note_test_support::*,
        },
    };

    macro_rules! use_case {
        ($notes:expr, $lookup:expr) => {
            DeleteMyStudentNote::new($notes, $lookup, accounts().await, FixedClock(at(500)))
        };
    }

    fn mine() -> InMemoryCoachStudentLookup {
        InMemoryCoachStudentLookup::default().with_student(COACH, STUDENT_A, at(50))
    }

    #[tokio::test]
    async fn deletes_with_the_current_revision() {
        let notes = InMemoryCoachStudentNoteRepository::with_notes([
            note(COACH, STUDENT_A, "前", 3, 10, 20),
            note(COACH, STUDENT_B, "ほかの生徒", 1, 10, 20),
            note(OTHER_COACH, STUDENT_A, "ほかのコーチ", 1, 10, 20),
        ]);
        let detail = use_case!(notes.clone(), mine())
            .execute(COACH, STUDENT_A, 3)
            .await
            .unwrap();
        assert_eq!(detail.student_id, STUDENT_A);
        assert_eq!(detail.note, None);
        assert_eq!(notes.find(COACH, STUDENT_A).await.unwrap(), None);
        assert!(
            notes.find(COACH, STUDENT_B).await.unwrap().is_some(),
            "ほかの生徒のメモは残る"
        );
        assert!(
            notes.find(OTHER_COACH, STUDENT_A).await.unwrap().is_some(),
            "ほかのコーチのメモは残る"
        );
    }

    // 古い版・先の版は衝突で、メモは変わらない
    #[tokio::test]
    async fn a_wrong_revision_conflicts_and_keeps_the_note() {
        let before = note(COACH, STUDENT_A, "前", 3, 10, 20);
        for expected in [1, 2, 4] {
            let notes = InMemoryCoachStudentNoteRepository::with_notes([before.clone()]);
            let result = use_case!(notes.clone(), mine())
                .execute(COACH, STUDENT_A, expected)
                .await;
            assert!(
                matches!(
                    &result,
                    Err(DeleteMyStudentNoteError::Rejected(
                        MatchingError::NoteRevisionConflict
                    ))
                ),
                "{expected}: {result:?}"
            );
            assert_eq!(
                notes.find(COACH, STUDENT_A).await.unwrap(),
                Some(before.clone()),
                "{expected}"
            );
        }
    }

    // メモが無ければ何もせず Ok（2 回目の削除も同じ）。自分の生徒でなければ NotFound
    #[tokio::test]
    async fn deleting_a_missing_note_is_ok_only_for_my_student() {
        let notes = InMemoryCoachStudentNoteRepository::with_notes([note(
            COACH, STUDENT_A, "前", 1, 10, 20,
        )]);
        for _ in 0..2 {
            let detail = use_case!(notes.clone(), mine())
                .execute(COACH, STUDENT_A, 1)
                .await
                .unwrap();
            assert_eq!(detail.note, None);
        }
        for student in [STUDENT_B, AccountId::from_u128(404)] {
            let result = use_case!(InMemoryCoachStudentNoteRepository::default(), mine())
                .execute(COACH, student, 1)
                .await;
            assert!(
                matches!(result, Err(DeleteMyStudentNoteError::NotFound)),
                "{student:?}: {result:?}"
            );
        }
    }
}
