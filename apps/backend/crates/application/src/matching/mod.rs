//! matching のユースケースとポート。生徒がスポーツでコーチを探す一覧（student-app の `listCoachesForStudent`）と、
//! 生徒のお気に入りのコーチ（`addFavoriteCoach`・`removeFavoriteCoach`・`listFavoriteCoaches`）と、コーチが生徒ごとに残す
//! 自分だけのメモ（`listMyStudentNotes`・`getMyStudentNote`・`saveMyStudentNote`・`deleteMyStudentNote`。保存先は
//! [`CoachStudentNoteRepository`]、「自分の生徒」とレッスンの日時は [`CoachStudentLookup`]）。
//!
//! matching の持ち物はお気に入り（[`FavoriteCoachRepository`]。Postgres の `matching.favorite_coaches`）だけで、ほかは
//! 他のコンテキストの持ち物をポートで読む。コーチの候補（提供スポーツと表示名）と
//! 生徒のスポーツは profile（[`CoachCandidateLookup`]・[`StudentSportLookup`]。実装は
//! [`crate::profile::ProfileCoachCandidateLookup`]・[`crate::profile::ProfileStudentSportLookup`]）、評価の件数と平均は
//! review（[`CoachReviewSummaryLookup`]。実装は [`crate::review::ReviewCoachReviewSummaryLookup`]）、公開中の
//! レッスンメニューの数は catalog（[`PublishedLessonMenuCountLookup`]。実装は
//! [`crate::catalog::CatalogPublishedLessonMenuCountLookup`]）、受付を止めているコーチ（一覧に出さない）は scheduling
//! （[`SuspendedCoachLookup`]。実装は [`crate::scheduling::SchedulingCoachAcceptanceLookup`]）。お気に入りに入れる・一覧で
//! 添えるコーチの表示名と提供スポーツは、catalog の `CreateLessonMenu` と同じくアカウントの保存先
//! （[`crate::identity::AccountRepository`]）から読む。profile のコーチの紹介には、お気に入りかを
//! [`MatchingCoachFavoriteLookup`] で渡す。誰が呼べるか（生徒だけ）は
//! 境界（interface）が確かめる。

mod add_favorite_coach;
mod coach_candidate;
mod coach_candidate_lookup;
mod coach_listing;
mod coach_review_summary_lookup;
mod coach_student_contact;
mod coach_student_lookup;
mod coach_student_note_repository;
mod delete_my_student_note;
mod delete_my_student_note_error;
mod favorite_coach_listing;
mod favorite_coach_repository;
mod get_my_student_note;
mod get_my_student_note_error;
mod list_coaches_for_student;
mod list_favorite_coaches;
mod list_my_student_notes;
mod matching_coach_favorite_lookup;
mod note_filter;
mod note_lesson;
mod note_save_error;
#[cfg(test)]
mod note_test_support;
mod published_lesson_menu_count_lookup;
mod remove_favorite_coach;
mod save_my_student_note;
mod save_my_student_note_command;
mod save_my_student_note_error;
mod student_note_detail;
mod student_note_listing;
mod student_sport_lookup;
mod suspended_coach_lookup;

pub use add_favorite_coach::{AddFavoriteCoach, AddFavoriteCoachCommand, AddFavoriteCoachError};
pub use coach_candidate::CoachCandidate;
pub use coach_candidate_lookup::CoachCandidateLookup;
pub use coach_listing::CoachListing;
pub use coach_review_summary_lookup::CoachReviewSummaryLookup;
pub use coach_student_contact::CoachStudentContact;
pub use coach_student_lookup::CoachStudentLookup;
pub use coach_student_note_repository::CoachStudentNoteRepository;
pub use delete_my_student_note::DeleteMyStudentNote;
pub use delete_my_student_note_error::DeleteMyStudentNoteError;
pub use favorite_coach_listing::FavoriteCoachListing;
pub use favorite_coach_repository::FavoriteCoachRepository;
pub use get_my_student_note::GetMyStudentNote;
pub use get_my_student_note_error::GetMyStudentNoteError;
pub use list_coaches_for_student::{
    ListCoachesForStudent, ListCoachesForStudentCommand, ListCoachesForStudentError,
};
pub use list_favorite_coaches::ListFavoriteCoaches;
pub use list_my_student_notes::ListMyStudentNotes;
pub use matching_coach_favorite_lookup::MatchingCoachFavoriteLookup;
pub use note_filter::NoteFilter;
pub use note_lesson::NoteLesson;
pub use note_save_error::NoteSaveError;
pub use published_lesson_menu_count_lookup::PublishedLessonMenuCountLookup;
pub use remove_favorite_coach::RemoveFavoriteCoach;
pub use save_my_student_note::SaveMyStudentNote;
pub use save_my_student_note_command::SaveMyStudentNoteCommand;
pub use save_my_student_note_error::SaveMyStudentNoteError;
pub use student_note_detail::StudentNoteDetail;
pub use student_note_listing::StudentNoteListing;
pub use student_sport_lookup::StudentSportLookup;
pub use suspended_coach_lookup::SuspendedCoachLookup;
