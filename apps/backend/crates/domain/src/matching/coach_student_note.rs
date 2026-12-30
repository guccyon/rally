// 受け入れの試験（作り手より先に書いた）。型と判定の本体は作り手がこのファイルの上に足す。
// 形は design/architecture.md §3.2（シグネチャはそのまま）。時刻は `FavoriteCoach` と同じ `SystemTime`。
// 試験が使う形:
// - `CoachStudentNote::restore(coach_id, student_id, body: CoachStudentNoteBody, revision: CoachStudentNoteRevision,
//   created_at: SystemTime, updated_at: SystemTime) -> Self` と、同名の読み取り（`coach_id()`・`student_id()`・
//   `body() -> &CoachStudentNoteBody`・`revision()`・`created_at()`・`updated_at()`）
// - 派生は `Debug, Clone, PartialEq, Eq`

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::{
        identity::AccountId,
        matching::{
            CoachStudentNoteBody, CoachStudentNoteChange, CoachStudentNoteRevision, MatchingError,
        },
    };

    const COACH: AccountId = AccountId::from_u128(1);
    const STUDENT: AccountId = AccountId::from_u128(2);

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
    }

    fn body(raw: &str) -> Option<CoachStudentNoteBody> {
        CoachStudentNoteBody::parse(raw).unwrap()
    }

    fn rev(n: u32) -> CoachStudentNoteRevision {
        CoachStudentNoteRevision::new(n).unwrap()
    }

    /// 版 `n`・最初に書いたのが 10・最後に直したのが 20 のメモ。
    fn existing(n: u32) -> CoachStudentNote {
        CoachStudentNote::restore(COACH, STUDENT, body("前のメモ").unwrap(), rev(n), at(10), at(20))
    }

    fn save(
        current: Option<&CoachStudentNote>,
        raw: &str,
        expected: Option<u32>,
    ) -> Result<CoachStudentNoteChange, MatchingError> {
        CoachStudentNote::decide_save(current, COACH, STUDENT, body(raw), expected.map(rev), at(500))
    }

    // 保存の表 1 行目: メモなし・null・空でない → 作る（revision 1）
    #[test]
    fn save_row1_creates_revision_1() {
        let created = CoachStudentNote::restore(COACH, STUDENT, body("新しいメモ").unwrap(), rev(1), at(500), at(500));
        assert_eq!(save(None, "新しいメモ", None), Ok(CoachStudentNoteChange::Create(created)));
    }

    // 2 行目: メモなし・null・空 → 何もしない
    #[test]
    fn save_row2_empty_body_without_a_note_is_unchanged() {
        for raw in ["", "  \n　"] {
            assert_eq!(save(None, raw, None), Ok(CoachStudentNoteChange::Unchanged), "{raw:?}");
        }
    }

    // 3 行目: メモあり(n)・n・空でない → 直す（revision n+1・updated_at=now・created_at はそのまま・本文は書いたとおり）
    #[test]
    fn save_row3_updates_with_next_revision_and_keeps_created_at() {
        let current = existing(4);
        let updated = CoachStudentNote::restore(COACH, STUDENT, body(" 直したメモ\n").unwrap(), rev(5), at(10), at(500));
        assert_eq!(
            save(Some(&current), " 直したメモ\n", Some(4)),
            Ok(CoachStudentNoteChange::Update(updated))
        );
    }

    // 4 行目: メモあり(n)・n・空 → 消す
    #[test]
    fn save_row4_empty_body_with_the_current_revision_deletes() {
        for raw in ["", " \n　"] {
            assert_eq!(save(Some(&existing(2)), raw, Some(2)), Ok(CoachStudentNoteChange::Delete), "{raw:?}");
        }
    }

    // 5 行目: メモあり(n)・null か n 以外 → NoteRevisionConflict（本文が空でも空でなくても）
    #[test]
    fn save_row5_a_wrong_or_missing_revision_conflicts() {
        let current = existing(3);
        for expected in [None, Some(1), Some(2), Some(4), Some(99)] {
            for raw in ["別のメモ", ""] {
                assert_eq!(
                    save(Some(&current), raw, expected),
                    Err(MatchingError::NoteRevisionConflict),
                    "expected={expected:?} body={raw:?}"
                );
            }
        }
    }

    // 6 行目: メモなし・数値 → NoteRevisionConflict（ほかの画面で消された）
    #[test]
    fn save_row6_a_revision_for_a_missing_note_conflicts() {
        for raw in ["メモ", ""] {
            assert_eq!(save(None, raw, Some(1)), Err(MatchingError::NoteRevisionConflict), "{raw:?}");
        }
    }

    // 削除: メモが無ければ何度でも Unchanged
    #[test]
    fn delete_without_a_note_is_unchanged() {
        for n in [1, 5] {
            assert_eq!(CoachStudentNote::decide_delete(None, rev(n)), Ok(CoachStudentNoteChange::Unchanged));
        }
    }

    // 削除: 版が同じなら Delete、違えば NoteRevisionConflict
    #[test]
    fn delete_needs_the_current_revision() {
        let current = existing(3);
        assert_eq!(CoachStudentNote::decide_delete(Some(&current), rev(3)), Ok(CoachStudentNoteChange::Delete));
        for n in [1, 2, 4] {
            assert_eq!(
                CoachStudentNote::decide_delete(Some(&current), rev(n)),
                Err(MatchingError::NoteRevisionConflict),
                "{n}"
            );
        }
    }
}
