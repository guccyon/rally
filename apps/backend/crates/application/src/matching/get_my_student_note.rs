use domain::identity::AccountId;

use super::{
    CoachStudentLookup, CoachStudentNoteRepository, GetMyStudentNoteError, StudentNoteDetail,
};
use crate::{clock::Clock, identity::AccountRepository};

/// 1 人の生徒のメモを読むユースケース（admin-web の `getMyStudentNote`。コーチが呼ぶ）。照会だけで、何も保存しない。
///
/// メモが無くても、自分の生徒なら `note` が `None` の詳細を返す。自分の生徒でなく（いない生徒も同じ）メモも無ければ
/// [`GetMyStudentNoteError::NotFound`]。既にメモがあれば、関係は確かめ直さない（一度成り立てば消えない）。次・前回の
/// レッスンは lookup から添える。
pub struct GetMyStudentNote<N, S, R, C> {
    notes: N,
    students: S,
    accounts: R,
    clock: C,
}

impl<N, S, R, C> GetMyStudentNote<N, S, R, C>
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
    ) -> Result<StudentNoteDetail, GetMyStudentNoteError> {
        let note = self.notes.find(coach, student).await?;
        if note.is_none() && !self.students.is_student_of(coach, student).await? {
            return Err(GetMyStudentNoteError::NotFound);
        }
        Ok(StudentNoteDetail::assemble(
            &self.accounts,
            &self.students,
            self.clock.now(),
            coach,
            student,
            note,
        )
        .await?)
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        in_memory::{FixedClock, InMemoryCoachStudentLookup, InMemoryCoachStudentNoteRepository},
        matching::{GetMyStudentNote, GetMyStudentNoteError, note_test_support::*},
    };

    /// 時刻は 100 に固定（今）。ユースケースの型引数の並びを試験が決めないよう、マクロで組む。
    macro_rules! use_case {
        ($notes:expr, $lookup:expr, $accounts:expr $(,)?) => {
            GetMyStudentNote::new($notes, $lookup, $accounts, FixedClock(at(100)))
        };
    }

    #[tokio::test]
    async fn returns_the_note_with_the_name() {
        let mine = note(COACH, STUDENT_A, "前回: トス", 3, 10, 20);
        let detail = use_case!(
            InMemoryCoachStudentNoteRepository::with_notes([mine.clone()]),
            InMemoryCoachStudentLookup::default().with_student(COACH, STUDENT_A, at(50)),
            accounts().await,
        )
        .execute(COACH, STUDENT_A)
        .await
        .unwrap();
        assert_eq!(detail.student_id, STUDENT_A);
        assert_eq!(detail.display_name.unwrap().as_str(), "さくら");
        assert_eq!(detail.note, Some(mine));
    }

    // メモが無くても、自分の生徒なら note=None（404 ではない）。表示名が引けなければ None
    #[tokio::test]
    async fn my_student_without_a_note_is_note_none() {
        let detail = use_case!(
            InMemoryCoachStudentNoteRepository::default(),
            InMemoryCoachStudentLookup::default().with_student(COACH, STUDENT_C, at(50)),
            accounts().await,
        )
        .execute(COACH, STUDENT_C)
        .await
        .unwrap();
        assert_eq!(detail.student_id, STUDENT_C);
        assert_eq!(detail.display_name, None);
        assert_eq!(detail.note, None);
    }

    // 自分の生徒でない（いない生徒も同じ）かつメモも無ければ NotFound
    #[tokio::test]
    async fn not_my_student_without_a_note_is_not_found() {
        let lookup = InMemoryCoachStudentLookup::default()
            // ほかのコーチの生徒
            .with_student(OTHER_COACH, STUDENT_A, at(50));
        for student in [
            STUDENT_A,
            STUDENT_B,
            domain::identity::AccountId::from_u128(404),
        ] {
            let result = use_case!(
                InMemoryCoachStudentNoteRepository::default(),
                lookup.clone(),
                accounts().await,
            )
            .execute(COACH, student)
            .await;
            assert!(
                matches!(result, Err(GetMyStudentNoteError::NotFound)),
                "{student:?}: {result:?}"
            );
        }
    }

    // ほかのコーチのメモは見えない（自分の生徒でも note=None）
    #[tokio::test]
    async fn another_coachs_note_is_not_returned() {
        let detail = use_case!(
            InMemoryCoachStudentNoteRepository::with_notes([note(
                OTHER_COACH,
                STUDENT_A,
                "ひみつ",
                1,
                1,
                1
            )]),
            InMemoryCoachStudentLookup::default().with_student(COACH, STUDENT_A, at(50)),
            accounts().await,
        )
        .execute(COACH, STUDENT_A)
        .await
        .unwrap();
        assert_eq!(detail.note, None);
    }

    // next_lesson / previous_lesson は lookup から添える。今（=100）と同じ開始は「これから」の側
    #[tokio::test]
    async fn attaches_the_next_and_previous_lesson_from_the_lookup() {
        let lookup = InMemoryCoachStudentLookup::default()
            .with_student(COACH, STUDENT_A, at(500))
            .with_lesson(COACH, STUDENT_A, lesson(1, 10, 20))
            .with_lesson(COACH, STUDENT_A, lesson(2, 50, 60))
            .with_lesson(COACH, STUDENT_A, lesson(3, 100, 110))
            .with_lesson(COACH, STUDENT_A, lesson(4, 500, 510))
            // ほかの生徒・ほかのコーチのレッスンは混ざらない
            .with_lesson(COACH, STUDENT_B, lesson(5, 60, 70))
            .with_lesson(OTHER_COACH, STUDENT_A, lesson(6, 70, 80));
        let detail = use_case!(
            InMemoryCoachStudentNoteRepository::default(),
            lookup,
            accounts().await
        )
        .execute(COACH, STUDENT_A)
        .await
        .unwrap();
        assert_eq!(detail.previous_lesson, Some(lesson(2, 50, 60)));
        assert_eq!(detail.next_lesson, Some(lesson(3, 100, 110)));
    }

    #[tokio::test]
    async fn without_lessons_both_are_none() {
        let detail = use_case!(
            InMemoryCoachStudentNoteRepository::default(),
            InMemoryCoachStudentLookup::default().with_student(COACH, STUDENT_A, at(50)),
            accounts().await,
        )
        .execute(COACH, STUDENT_A)
        .await
        .unwrap();
        assert_eq!((detail.next_lesson, detail.previous_lesson), (None, None));
    }
}
