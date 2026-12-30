use super::{BookingCancelReason, BookingCancelReasonNote, StudentCancelAnswerError};

/// 生徒が自分のキャンセルに任意で付けた答え（理由と「そのほか」の一言）。
///
/// 作るときに、生徒が付けられる理由だけであること（[`BookingCancelReason::is_student_selectable`]）と、一言は理由が
/// [`BookingCancelReason::Other`] のときだけであることを確かめる。答えはキャンセルの成否・回数の消費に効かない。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudentCancelAnswer {
    reason: BookingCancelReason,
    note: Option<BookingCancelReasonNote>,
}

impl StudentCancelAnswer {
    pub fn new(
        reason: BookingCancelReason,
        note: Option<BookingCancelReasonNote>,
    ) -> Result<Self, StudentCancelAnswerError> {
        if !reason.is_student_selectable() {
            return Err(StudentCancelAnswerError::NotStudentSelectable);
        }
        if note.is_some() && reason != BookingCancelReason::Other {
            return Err(StudentCancelAnswerError::NoteWithoutOther);
        }
        Ok(Self { reason, note })
    }

    pub const fn reason(&self) -> BookingCancelReason {
        self.reason
    }

    pub fn note(&self) -> Option<&BookingCancelReasonNote> {
        self.note.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note() -> BookingCancelReasonNote {
        BookingCancelReasonNote::new("引っ越しました")
            .unwrap()
            .unwrap()
    }

    #[test]
    fn students_can_answer_the_five_reasons_and_a_note_with_other() {
        for reason in [
            BookingCancelReason::ScheduleConflict,
            BookingCancelReason::IllnessOrInjury,
            BookingCancelReason::CoachMismatch,
            BookingCancelReason::AppTrouble,
            BookingCancelReason::Other,
        ] {
            let answer = StudentCancelAnswer::new(reason, None).unwrap();
            assert_eq!((answer.reason(), answer.note()), (reason, None));
        }
        let answer = StudentCancelAnswer::new(BookingCancelReason::Other, Some(note())).unwrap();
        assert_eq!(answer.note(), Some(&note()));
    }

    #[test]
    fn rejects_the_coach_leave_and_a_note_without_other() {
        assert_eq!(
            StudentCancelAnswer::new(BookingCancelReason::CoachLeave, None),
            Err(StudentCancelAnswerError::NotStudentSelectable)
        );
        assert_eq!(
            StudentCancelAnswer::new(BookingCancelReason::ScheduleConflict, Some(note())),
            Err(StudentCancelAnswerError::NoteWithoutOther)
        );
    }
}
