use std::time::SystemTime;

use super::{
    CoachStudentNoteBody, CoachStudentNoteChange, CoachStudentNoteRevision, MatchingError,
};
use crate::identity::AccountId;

/// コーチが生徒ごとに残す、自分だけのメモ（glossary の coach_student_note）。コーチと生徒の組に 1 つ。
///
/// 読める・書けるのは書いたコーチ本人だけ（境界と保存先が守る）。保存は版を送り返す楽観的な排他で、判定は
/// [`Self::decide_save`]・[`Self::decide_delete`] の 1 か所。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoachStudentNote {
    coach_id: AccountId,
    student_id: AccountId,
    body: CoachStudentNoteBody,
    revision: CoachStudentNoteRevision,
    created_at: SystemTime,
    updated_at: SystemTime,
}

impl CoachStudentNote {
    /// 保存先から読んだメモを組み立てる（保存先の実装・試験用）。
    pub fn restore(
        coach_id: AccountId,
        student_id: AccountId,
        body: CoachStudentNoteBody,
        revision: CoachStudentNoteRevision,
        created_at: SystemTime,
        updated_at: SystemTime,
    ) -> Self {
        Self {
            coach_id,
            student_id,
            body,
            revision,
            created_at,
            updated_at,
        }
    }

    pub fn coach_id(&self) -> AccountId {
        self.coach_id
    }

    pub fn student_id(&self) -> AccountId {
        self.student_id
    }

    pub fn body(&self) -> &CoachStudentNoteBody {
        &self.body
    }

    pub fn revision(&self) -> CoachStudentNoteRevision {
        self.revision
    }

    /// 最初に書いた時刻（直しても変わらない）。
    pub fn created_at(&self) -> SystemTime {
        self.created_at
    }

    /// 最後に直した時刻。
    pub fn updated_at(&self) -> SystemTime {
        self.updated_at
    }

    /// 保存の判定。`current` は今のメモ、`body` は書かれた本文（空なら `None`）、`expected` は画面が開いたときの版
    /// （メモが無かったなら `None`）。
    ///
    /// - メモなし・版なし・本文あり → [`CoachStudentNoteChange::Create`]（版 1）
    /// - メモなし・版なし・本文なし → [`CoachStudentNoteChange::Unchanged`]
    /// - メモあり・同じ版・本文あり → [`CoachStudentNoteChange::Update`]（版 +1・`updated_at` は `now`・`created_at` は
    ///   そのまま）
    /// - メモあり・同じ版・本文なし → [`CoachStudentNoteChange::Delete`]
    /// - メモあり・版なしか違う版、メモなし・版あり → [`MatchingError::NoteRevisionConflict`]
    pub fn decide_save(
        current: Option<&CoachStudentNote>,
        coach_id: AccountId,
        student_id: AccountId,
        body: Option<CoachStudentNoteBody>,
        expected: Option<CoachStudentNoteRevision>,
        now: SystemTime,
    ) -> Result<CoachStudentNoteChange, MatchingError> {
        match (current, expected) {
            (None, None) => Ok(match body {
                Some(body) => CoachStudentNoteChange::Create(Self::restore(
                    coach_id,
                    student_id,
                    body,
                    CoachStudentNoteRevision::FIRST,
                    now,
                    now,
                )),
                None => CoachStudentNoteChange::Unchanged,
            }),
            (Some(current), Some(expected)) if current.revision == expected => Ok(match body {
                Some(body) => CoachStudentNoteChange::Update(Self::restore(
                    coach_id,
                    student_id,
                    body,
                    current.revision.next(),
                    current.created_at,
                    now,
                )),
                None => CoachStudentNoteChange::Delete,
            }),
            _ => Err(MatchingError::NoteRevisionConflict),
        }
    }

    /// 削除の判定。メモが無ければ何度でも [`CoachStudentNoteChange::Unchanged`]、版が同じなら
    /// [`CoachStudentNoteChange::Delete`]、違えば [`MatchingError::NoteRevisionConflict`]。
    pub fn decide_delete(
        current: Option<&CoachStudentNote>,
        expected: CoachStudentNoteRevision,
    ) -> Result<CoachStudentNoteChange, MatchingError> {
        match current {
            None => Ok(CoachStudentNoteChange::Unchanged),
            Some(current) if current.revision == expected => Ok(CoachStudentNoteChange::Delete),
            Some(_) => Err(MatchingError::NoteRevisionConflict),
        }
    }
}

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
        CoachStudentNote::restore(
            COACH,
            STUDENT,
            body("前のメモ").unwrap(),
            rev(n),
            at(10),
            at(20),
        )
    }

    fn save(
        current: Option<&CoachStudentNote>,
        raw: &str,
        expected: Option<u32>,
    ) -> Result<CoachStudentNoteChange, MatchingError> {
        CoachStudentNote::decide_save(
            current,
            COACH,
            STUDENT,
            body(raw),
            expected.map(rev),
            at(500),
        )
    }

    // 保存の表 1 行目: メモなし・null・空でない → 作る（revision 1）
    #[test]
    fn save_row1_creates_revision_1() {
        let created = CoachStudentNote::restore(
            COACH,
            STUDENT,
            body("新しいメモ").unwrap(),
            rev(1),
            at(500),
            at(500),
        );
        assert_eq!(
            save(None, "新しいメモ", None),
            Ok(CoachStudentNoteChange::Create(created))
        );
    }

    // 2 行目: メモなし・null・空 → 何もしない
    #[test]
    fn save_row2_empty_body_without_a_note_is_unchanged() {
        for raw in ["", "  \n　"] {
            assert_eq!(
                save(None, raw, None),
                Ok(CoachStudentNoteChange::Unchanged),
                "{raw:?}"
            );
        }
    }

    // 3 行目: メモあり(n)・n・空でない → 直す（revision n+1・updated_at=now・created_at はそのまま・本文は書いたとおり）
    #[test]
    fn save_row3_updates_with_next_revision_and_keeps_created_at() {
        let current = existing(4);
        let updated = CoachStudentNote::restore(
            COACH,
            STUDENT,
            body(" 直したメモ\n").unwrap(),
            rev(5),
            at(10),
            at(500),
        );
        assert_eq!(
            save(Some(&current), " 直したメモ\n", Some(4)),
            Ok(CoachStudentNoteChange::Update(updated))
        );
    }

    // 4 行目: メモあり(n)・n・空 → 消す
    #[test]
    fn save_row4_empty_body_with_the_current_revision_deletes() {
        for raw in ["", " \n　"] {
            assert_eq!(
                save(Some(&existing(2)), raw, Some(2)),
                Ok(CoachStudentNoteChange::Delete),
                "{raw:?}"
            );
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
            assert_eq!(
                save(None, raw, Some(1)),
                Err(MatchingError::NoteRevisionConflict),
                "{raw:?}"
            );
        }
    }

    // 削除: メモが無ければ何度でも Unchanged
    #[test]
    fn delete_without_a_note_is_unchanged() {
        for n in [1, 5] {
            assert_eq!(
                CoachStudentNote::decide_delete(None, rev(n)),
                Ok(CoachStudentNoteChange::Unchanged)
            );
        }
    }

    // 削除: 版が同じなら Delete、違えば NoteRevisionConflict
    #[test]
    fn delete_needs_the_current_revision() {
        let current = existing(3);
        assert_eq!(
            CoachStudentNote::decide_delete(Some(&current), rev(3)),
            Ok(CoachStudentNoteChange::Delete)
        );
        for n in [1, 2, 4] {
            assert_eq!(
                CoachStudentNote::decide_delete(Some(&current), rev(n)),
                Err(MatchingError::NoteRevisionConflict),
                "{n}"
            );
        }
    }
}
