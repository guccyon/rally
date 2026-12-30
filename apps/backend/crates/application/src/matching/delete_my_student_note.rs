// 受け入れの試験（作り手より先に書いた）。本体は作り手がこのファイルの上に足す。
// 形（design/architecture.md §3.2）: `DeleteMyStudentNote::new(notes, students, accounts, clock)`・
// `execute(&self, coach: AccountId, student: AccountId, expected_revision: u32)
//  -> Result<StudentNoteDetail, DeleteMyStudentNoteError>`（消したあとの詳細。note=None）。
// `DeleteMyStudentNoteError::{NotFound, Rejected(MatchingError), Unavailable(Unavailable)}`（保存と同じ並び）。
// メモが無ければ何もせず Ok（何度消しても同じ）。ただし自分の生徒でなければ NotFound。

#[cfg(test)]
mod tests {
    use domain::{identity::AccountId, matching::MatchingError};

    use super::*;
    use crate::{
        in_memory::{FixedClock, InMemoryCoachStudentLookup, InMemoryCoachStudentNoteRepository},
        matching::{CoachStudentNoteRepository, DeleteMyStudentNote, DeleteMyStudentNoteError, note_test_support::*},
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
        let detail = use_case!(notes.clone(), mine()).execute(COACH, STUDENT_A, 3).await.unwrap();
        assert_eq!(detail.student_id, STUDENT_A);
        assert_eq!(detail.note, None);
        assert_eq!(notes.find(COACH, STUDENT_A).await.unwrap(), None);
        assert!(notes.find(COACH, STUDENT_B).await.unwrap().is_some(), "ほかの生徒のメモは残る");
        assert!(notes.find(OTHER_COACH, STUDENT_A).await.unwrap().is_some(), "ほかのコーチのメモは残る");
    }

    // 古い版・先の版は衝突で、メモは変わらない
    #[tokio::test]
    async fn a_wrong_revision_conflicts_and_keeps_the_note() {
        let before = note(COACH, STUDENT_A, "前", 3, 10, 20);
        for expected in [1, 2, 4] {
            let notes = InMemoryCoachStudentNoteRepository::with_notes([before.clone()]);
            let result = use_case!(notes.clone(), mine()).execute(COACH, STUDENT_A, expected).await;
            assert!(
                matches!(&result, Err(DeleteMyStudentNoteError::Rejected(MatchingError::NoteRevisionConflict))),
                "{expected}: {result:?}"
            );
            assert_eq!(notes.find(COACH, STUDENT_A).await.unwrap(), Some(before.clone()), "{expected}");
        }
    }

    // メモが無ければ何もせず Ok（2 回目の削除も同じ）。自分の生徒でなければ NotFound
    #[tokio::test]
    async fn deleting_a_missing_note_is_ok_only_for_my_student() {
        let notes = InMemoryCoachStudentNoteRepository::with_notes([note(COACH, STUDENT_A, "前", 1, 10, 20)]);
        for _ in 0..2 {
            let detail = use_case!(notes.clone(), mine()).execute(COACH, STUDENT_A, 1).await.unwrap();
            assert_eq!(detail.note, None);
        }
        for student in [STUDENT_B, AccountId::from_u128(404)] {
            let result = use_case!(InMemoryCoachStudentNoteRepository::default(), mine())
                .execute(COACH, student, 1)
                .await;
            assert!(matches!(result, Err(DeleteMyStudentNoteError::NotFound)), "{student:?}: {result:?}");
        }
    }
}
