// 受け入れの試験（作り手より先に書いた）。本体は作り手がこのファイルの上に足す。
// 形（design/architecture.md §3.2）: `ListMyStudentNotes::new(notes, students, accounts)`・
// `execute(&self, coach: AccountId, filter: Option<NoteFilter>) -> Result<Vec<StudentNoteListing>, Unavailable>`。
// `NoteFilter::{With, Without}`、`StudentNoteListing { student_id, display_name: Option<DisplayName>, note: Option<CoachStudentNote> }`
// （フィールドは pub。一覧の冒頭は境界が `note.body().excerpt()` で作る）。

#[cfg(test)]
mod tests {
    use domain::identity::AccountId;

    use super::*;
    use crate::{
        in_memory::{InMemoryCoachStudentLookup, InMemoryCoachStudentNoteRepository},
        matching::{
            ListMyStudentNotes, NoteFilter,
            note_test_support::*,
        },
    };

    /// 生徒の直近の接点: B と C が 300（同じ）・D が 200・A が 100。接点の無い生徒 E はいない。
    /// 入れる順をわざと並びと違えて、並べるのがユースケースか lookup のどちらかで必ず固まるようにする。
    fn lookup() -> InMemoryCoachStudentLookup {
        InMemoryCoachStudentLookup::default()
            .with_student(COACH, STUDENT_A, at(100))
            .with_student(COACH, STUDENT_C, at(300))
            .with_student(COACH, STUDENT_D, at(200))
            .with_student(COACH, STUDENT_B, at(300))
            // ほかのコーチの生徒は一覧に出ない
            .with_student(OTHER_COACH, AccountId::from_u128(99), at(999))
    }

    /// A と C にメモがある。B にはほかのコーチのメモだけ（出ない）。
    fn notes() -> InMemoryCoachStudentNoteRepository {
        InMemoryCoachStudentNoteRepository::with_notes([
            note(COACH, STUDENT_A, "サーブのトスが安定しない\n二行目", 2, 10, 20),
            note(COACH, STUDENT_C, "\n  バックハンド  \n", 1, 30, 30),
            note(OTHER_COACH, STUDENT_B, "ほかのコーチのメモ", 1, 40, 40),
        ])
    }

    async fn run(filter: Option<NoteFilter>) -> Vec<(AccountId, Option<String>, Option<String>)> {
        let use_case = ListMyStudentNotes::new(notes(), lookup(), accounts().await);
        use_case
            .execute(COACH, filter)
            .await
            .unwrap()
            .into_iter()
            .map(|l| {
                (
                    l.student_id,
                    l.display_name.map(|n| n.as_str().to_owned()),
                    l.note.map(|n| n.body().excerpt()),
                )
            })
            .collect()
    }

    // 並び: 直近の接点の新しい順、同じなら student_id の順。表示名は引けなければ None。冒頭は excerpt
    #[tokio::test]
    async fn lists_all_my_students_newest_contact_first_then_by_id() {
        assert_eq!(
            run(None).await,
            [
                (STUDENT_B, Some("たろう".into()), None),
                (STUDENT_C, None, Some("バックハンド".into())),
                (STUDENT_D, Some("はなこ".into()), None),
                (STUDENT_A, Some("さくら".into()), Some("サーブのトスが安定しない".into())),
            ]
        );
    }

    // note=with はメモのある生徒だけ、without は無い生徒だけ（並びはそのまま）
    #[tokio::test]
    async fn filters_by_with_and_without_note() {
        let ids = |rows: Vec<(AccountId, Option<String>, Option<String>)>| -> Vec<AccountId> {
            rows.into_iter().map(|r| r.0).collect()
        };
        assert_eq!(ids(run(Some(NoteFilter::With)).await), [STUDENT_C, STUDENT_A]);
        assert_eq!(ids(run(Some(NoteFilter::Without)).await), [STUDENT_B, STUDENT_D]);
    }

    // ほかのコーチのメモは自分の一覧に載らない（B は自分では「メモなし」）
    #[tokio::test]
    async fn another_coachs_note_does_not_count() {
        let rows = run(Some(NoteFilter::With)).await;
        assert!(rows.iter().all(|r| r.0 != STUDENT_B), "{rows:?}");
    }

    // 生徒がいなければ空（絞り込みがあっても）
    #[tokio::test]
    async fn no_students_is_empty() {
        let use_case = ListMyStudentNotes::new(
            InMemoryCoachStudentNoteRepository::default(),
            InMemoryCoachStudentLookup::default(),
            accounts().await,
        );
        for filter in [None, Some(NoteFilter::With), Some(NoteFilter::Without)] {
            assert!(use_case.execute(COACH, filter).await.unwrap().is_empty());
        }
    }
}
