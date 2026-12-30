//! 生徒のメモのユースケースの試験が共有する準備（試験だけ。`mod.rs` に `#[cfg(test)] mod note_test_support;` を足す）。
//!
//! 受け入れの試験（作り手より先に書いた）が使う、作り手が満たす形:
//! - `InMemoryCoachStudentNoteRepository`: `Default + Clone`、`with_notes(impl IntoIterator<Item = CoachStudentNote>) -> Self`
//! - `InMemoryCoachStudentLookup`: `Default + Clone`、`with_student(self, coach, student, last_contact_at: SystemTime) -> Self`
//!   （その生徒を「自分の生徒」にする）・`with_lesson(self, coach, student, NoteLesson) -> Self`
//!   （`lessons_around` は今以降で最も早いものを next、今より前で最も遅いものを previous にする）
//! - `CoachStudentContact { student_id, last_contact_at: SystemTime }`・
//!   `NoteLesson { booking_id: BookingId, starts_at: SystemTime, ends_at: SystemTime }`（フィールドは pub、`Debug, Clone, Copy, PartialEq, Eq`）

use std::time::{Duration, SystemTime};

use domain::{
    catalog::Sport,
    identity::{Account, AccountId, Email, Role},
    matching::{CoachStudentNote, CoachStudentNoteBody, CoachStudentNoteRevision},
    profile::DisplayName,
    scheduling::BookingId,
};

use crate::{
    identity::AccountRepository, in_memory::InMemoryAccountRepository, matching::NoteLesson,
};

pub(super) const COACH: AccountId = AccountId::from_u128(1);
pub(super) const OTHER_COACH: AccountId = AccountId::from_u128(2);
/// 表示名「さくら」
pub(super) const STUDENT_A: AccountId = AccountId::from_u128(11);
/// 表示名「たろう」
pub(super) const STUDENT_B: AccountId = AccountId::from_u128(12);
/// アカウントが引けない生徒（表示名は None になる）
pub(super) const STUDENT_C: AccountId = AccountId::from_u128(13);
pub(super) const STUDENT_D: AccountId = AccountId::from_u128(14);

pub(super) fn at(secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
}

fn account(id: AccountId, name: &str, role: Role) -> Account {
    Account::new(
        id,
        Email::new(format!("user{}@example.com", id.as_u128())).unwrap(),
        DisplayName::new(name).unwrap(),
        role,
        [Sport::Tennis],
        SystemTime::UNIX_EPOCH,
    )
    .unwrap()
}

pub(super) async fn accounts() -> InMemoryAccountRepository {
    let accounts = InMemoryAccountRepository::default();
    for a in [
        account(COACH, "コーチ", Role::Coach),
        account(OTHER_COACH, "ほかのコーチ", Role::Coach),
        account(STUDENT_A, "さくら", Role::Student),
        account(STUDENT_B, "たろう", Role::Student),
        account(STUDENT_D, "はなこ", Role::Student),
    ] {
        accounts.insert(a).await.unwrap();
    }
    accounts
}

pub(super) fn revision(n: u32) -> CoachStudentNoteRevision {
    CoachStudentNoteRevision::new(n).unwrap()
}

/// コーチ `coach` の生徒 `student` のメモ。最初に書いたのが `created`・最後に直したのが `updated`（秒）。
pub(super) fn note(
    coach: AccountId,
    student: AccountId,
    body: &str,
    rev: u32,
    created: u64,
    updated: u64,
) -> CoachStudentNote {
    CoachStudentNote::restore(
        coach,
        student,
        CoachStudentNoteBody::parse(body).unwrap().unwrap(),
        revision(rev),
        at(created),
        at(updated),
    )
}

pub(super) fn lesson(booking: u128, start: u64, end: u64) -> NoteLesson {
    NoteLesson {
        booking_id: BookingId::from_u128(booking),
        starts_at: at(start),
        ends_at: at(end),
    }
}
