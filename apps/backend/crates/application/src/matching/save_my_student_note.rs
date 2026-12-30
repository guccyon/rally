// 受け入れの試験（作り手より先に書いた）。本体は作り手がこのファイルの上に足す。
// 形（design/architecture.md §3.2）: `SaveMyStudentNote::new(notes, students, accounts, clock)`・
// `execute(&self, SaveMyStudentNoteCommand { coach, student, body: String, expected_revision: Option<u32> })
//  -> Result<StudentNoteDetail, SaveMyStudentNoteError>`（保存したあとの詳細。`GetMyStudentNote` と同じ形）。
// `SaveMyStudentNoteError::{NotFound, Rejected(MatchingError), Unavailable(Unavailable)}`。
// 判定の衝突（`decide_save`）も、保存先の `NoteSaveError::Conflict` も、`Rejected(NoteRevisionConflict)` に揃える
// （境界が 409 にする所を 1 か所にするため）。長すぎは `Rejected(NoteTooLong)`。
// 「自分の生徒か」は新しく書く（メモがまだ無い）ときだけ `is_student_of` で確かめる。

#[cfg(test)]
mod tests {
    use domain::{
        identity::AccountId,
        matching::{CoachStudentNote, CoachStudentNoteChange, CoachStudentNoteRevision, MatchingError},
    };

    use super::*;
    use crate::{
        Unavailable,
        in_memory::{FixedClock, InMemoryCoachStudentLookup, InMemoryCoachStudentNoteRepository},
        matching::{
            CoachStudentNoteRepository, NoteSaveError, SaveMyStudentNote, SaveMyStudentNoteCommand,
            SaveMyStudentNoteError, note_test_support::*,
        },
    };

    /// 今は 500。
    macro_rules! use_case {
        ($notes:expr, $lookup:expr) => {
            SaveMyStudentNote::new($notes, $lookup, accounts().await, FixedClock(at(500)))
        };
    }

    fn mine() -> InMemoryCoachStudentLookup {
        InMemoryCoachStudentLookup::default().with_student(COACH, STUDENT_A, at(50))
    }

    fn command(body: &str, expected: Option<u32>) -> SaveMyStudentNoteCommand {
        SaveMyStudentNoteCommand {
            coach: COACH,
            student: STUDENT_A,
            body: body.to_owned(),
            expected_revision: expected,
        }
    }

    async fn stored(notes: &InMemoryCoachStudentNoteRepository) -> Option<CoachStudentNote> {
        notes.find(COACH, STUDENT_A).await.unwrap()
    }

    fn is_rejected(result: &Result<impl std::fmt::Debug, SaveMyStudentNoteError>, error: MatchingError) -> bool {
        matches!(result, Err(SaveMyStudentNoteError::Rejected(e)) if *e == error)
    }

    // 作る（revision 1・created_at = updated_at = 今）。応答は保存したあとの詳細
    #[tokio::test]
    async fn creates_the_first_note() {
        let notes = InMemoryCoachStudentNoteRepository::default();
        let detail = use_case!(notes.clone(), mine()).execute(command(" 前回: トス\n", None)).await.unwrap();
        let expected = note(COACH, STUDENT_A, " 前回: トス\n", 1, 500, 500);
        assert_eq!(detail.note, Some(expected.clone()));
        assert_eq!(detail.display_name.unwrap().as_str(), "さくら");
        assert_eq!(stored(&notes).await, Some(expected));
    }

    // 自分の生徒でない・いない生徒には書けず、何も書かない（NotFound）
    #[tokio::test]
    async fn not_my_student_is_not_found_and_nothing_is_written() {
        for student in [STUDENT_B, AccountId::from_u128(404)] {
            let notes = InMemoryCoachStudentNoteRepository::default();
            let result = use_case!(notes.clone(), mine())
                .execute(SaveMyStudentNoteCommand { student, ..command("メモ", None) })
                .await;
            assert!(matches!(result, Err(SaveMyStudentNoteError::NotFound)), "{student:?}: {result:?}");
            assert!(notes.list_by_coach(COACH).await.unwrap().is_empty());
        }
        // ほかのコーチの生徒にも書けない
        let notes = InMemoryCoachStudentNoteRepository::default();
        let others = InMemoryCoachStudentLookup::default().with_student(OTHER_COACH, STUDENT_A, at(50));
        let result = use_case!(notes.clone(), others).execute(command("メモ", None)).await;
        assert!(matches!(result, Err(SaveMyStudentNoteError::NotFound)), "{result:?}");
        assert!(notes.list_by_coach(COACH).await.unwrap().is_empty());
    }

    // 空の本文でメモが無ければ何もしない（200・note=None）。自分の生徒でなければ NotFound のまま
    #[tokio::test]
    async fn empty_body_without_a_note_changes_nothing() {
        let notes = InMemoryCoachStudentNoteRepository::default();
        let detail = use_case!(notes.clone(), mine()).execute(command("  \n　", None)).await.unwrap();
        assert_eq!(detail.note, None);
        assert!(notes.list_by_coach(COACH).await.unwrap().is_empty());
    }

    // 直す: revision n+1・updated_at = 今・created_at はそのまま
    #[tokio::test]
    async fn updates_with_the_next_revision() {
        let notes = InMemoryCoachStudentNoteRepository::with_notes([note(COACH, STUDENT_A, "前", 2, 10, 20)]);
        let detail = use_case!(notes.clone(), mine()).execute(command("後", Some(2))).await.unwrap();
        let expected = note(COACH, STUDENT_A, "後", 3, 10, 500);
        assert_eq!(detail.note, Some(expected.clone()));
        assert_eq!(stored(&notes).await, Some(expected));
    }

    // 既にメモがあれば is_student_of を確かめ直さない（lookup に生徒がいなくても直せる・消せる）
    #[tokio::test]
    async fn an_existing_note_skips_the_relationship_check() {
        let nobody = InMemoryCoachStudentLookup::default();
        let notes = InMemoryCoachStudentNoteRepository::with_notes([note(COACH, STUDENT_A, "前", 1, 10, 20)]);
        let detail = use_case!(notes.clone(), nobody.clone()).execute(command("後", Some(1))).await.unwrap();
        assert_eq!(detail.note, Some(note(COACH, STUDENT_A, "後", 2, 10, 500)));
        let detail = use_case!(notes.clone(), nobody).execute(command("", Some(2))).await.unwrap();
        assert_eq!(detail.note, None);
        assert_eq!(stored(&notes).await, None);
    }

    // 空にして保存 → 消える
    #[tokio::test]
    async fn empty_body_with_the_current_revision_deletes() {
        let notes = InMemoryCoachStudentNoteRepository::with_notes([note(COACH, STUDENT_A, "前", 1, 10, 20)]);
        let detail = use_case!(notes.clone(), mine()).execute(command(" \n", Some(1))).await.unwrap();
        assert_eq!(detail.note, None);
        assert_eq!(stored(&notes).await, None);
    }

    // 古い版・null・メモなしに数値は衝突で、メモは変わらない
    #[tokio::test]
    async fn a_stale_revision_conflicts_and_changes_nothing() {
        let before = note(COACH, STUDENT_A, "前", 3, 10, 20);
        for (body, expected) in [("後", Some(2)), ("後", None), ("後", Some(4)), ("", Some(2)), ("", None)] {
            let notes = InMemoryCoachStudentNoteRepository::with_notes([before.clone()]);
            let result = use_case!(notes.clone(), mine()).execute(command(body, expected)).await;
            assert!(is_rejected(&result, MatchingError::NoteRevisionConflict), "{body:?} {expected:?}: {result:?}");
            assert_eq!(stored(&notes).await, Some(before.clone()), "{body:?} {expected:?}");
        }
        // ほかの画面で消されたメモに版を送った
        let notes = InMemoryCoachStudentNoteRepository::default();
        let result = use_case!(notes.clone(), mine()).execute(command("後", Some(1))).await;
        assert!(is_rejected(&result, MatchingError::NoteRevisionConflict), "{result:?}");
        assert_eq!(stored(&notes).await, None);
    }

    // 2000 は通り 2001 は NoteTooLong で、メモは変わらない
    #[tokio::test]
    async fn the_limit_is_2000_code_points() {
        let before = note(COACH, STUDENT_A, "前", 1, 10, 20);
        let notes = InMemoryCoachStudentNoteRepository::with_notes([before.clone()]);
        let result = use_case!(notes.clone(), mine()).execute(command(&"あ".repeat(2001), Some(1))).await;
        assert!(is_rejected(&result, MatchingError::NoteTooLong), "{result:?}");
        assert_eq!(stored(&notes).await, Some(before));
        let detail = use_case!(notes.clone(), mine()).execute(command(&"あ".repeat(2000), Some(1))).await.unwrap();
        assert_eq!(detail.note.unwrap().revision().get(), 2);
    }

    // ほかのコーチの同じ生徒のメモには触れない
    #[tokio::test]
    async fn another_coachs_note_is_untouched() {
        let theirs = note(OTHER_COACH, STUDENT_A, "ほかのコーチ", 1, 1, 1);
        let notes = InMemoryCoachStudentNoteRepository::with_notes([theirs.clone()]);
        // 自分には「メモなし」なので expected=null で作れ、ほかのコーチの版を送っても衝突になる
        use_case!(notes.clone(), mine()).execute(command("自分", None)).await.unwrap();
        assert_eq!(notes.find(OTHER_COACH, STUDENT_A).await.unwrap(), Some(theirs));
        assert_eq!(stored(&notes).await, Some(note(COACH, STUDENT_A, "自分", 1, 500, 500)));
    }

    /// 読んだ時は「メモなし」だったが、書く前にほかの画面が先に作った（同時の保存）様子を作る包み。
    struct ReadsStale(InMemoryCoachStudentNoteRepository);

    impl CoachStudentNoteRepository for ReadsStale {
        async fn find(&self, _coach: AccountId, _student: AccountId) -> Result<Option<CoachStudentNote>, Unavailable> {
            Ok(None)
        }
        async fn list_by_coach(&self, coach: AccountId) -> Result<Vec<CoachStudentNote>, Unavailable> {
            self.0.list_by_coach(coach).await
        }
        async fn apply(
            &self,
            coach: AccountId,
            student: AccountId,
            change: &CoachStudentNoteChange,
            previous: Option<CoachStudentNoteRevision>,
        ) -> Result<(), NoteSaveError> {
            self.0.apply(coach, student, change, previous).await
        }
    }

    // 同時の 2 つ目: 保存先の Conflict は Rejected(NoteRevisionConflict) になり、先に書かれたメモが残る
    #[tokio::test]
    async fn a_conflict_from_the_repository_is_a_revision_conflict() {
        let winner = note(COACH, STUDENT_A, "先に書かれた", 1, 400, 400);
        let inner = InMemoryCoachStudentNoteRepository::with_notes([winner.clone()]);
        let result = use_case!(ReadsStale(inner.clone()), mine()).execute(command("遅れた", None)).await;
        assert!(is_rejected(&result, MatchingError::NoteRevisionConflict), "{result:?}");
        assert_eq!(stored(&inner).await, Some(winner));
    }
}
