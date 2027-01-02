//! scheduling: 予約（specs/context-map.yaml）。
//!
//! コーチが公開する予約枠（glossary の slot。[`Slot`]。定員 [`SlotCapacity`] と有効な予約の数 [`SlotSeats`] を持つ）と、同じコーチの枠が重ならないことを
//! 判定する集約（[`CoachCalendar`]）。枠に結びつけられるレッスンメニュー（catalog）の判定は [`Slot::with_lesson_menu`] の 1 か所。生徒によるスロットの確保（glossary の booking。[`Booking`]）。
//! 体験予約も予約の 1 つ（`is_trial`）。予約の状態が変わった記録（確定・キャンセル）は [`BookingStatusChange`]。予約は予約した時点の枠のレッスンメニューの写し（[`BookingLessonMenu`]）を持つ。キャンセルで回数を消費するかの判定（キャンセル規定）と、
//! キャンセルする前の見込み（[`CancellationPreview`]）は [`CancellationPolicy`] の 1 か所だけに置く（docs/adr/0002 Q2）。スポーツごとの予約枠の需給
//! （枠が足りているか）の数え方と判定は [`SlotSupply`] の 1 か所だけに置く。本部が見る予約の一覧（開始の日付で・キャンセルした日付で）の期間の規則は [`BookingPeriod`]。キャンセルした人は
//! [`BookingCanceller`]（[`Booking::cancelled_by`]）、キャンセルした理由は [`BookingCancelReason`]（[`Booking::cancel_reason`]。生徒の任意の答えは
//! [`StudentCancelAnswer`]、「そのほか」の一言は [`BookingCancelReasonNote`]、本部の一覧の理由の絞り込みは [`CancelReasonFilter`]）。本部が見るレッスンメニューごとの直近の予約の数の数え方は
//! [`RecentLessonMenuBookings`] の 1 か所（生徒ごとの数 [`RecentStudentBookings`] も同じ期間を使う）。直近に予約のないメニューに絞る条件は
//! [`UnbookedLessonMenuFilter`]。本部が見る生徒の一覧で、生徒がそのコーチを予約したことがあるかの数え方は
//! [`CoachBookedStudents`] の 1 か所。本部が見るコーチ 1 人の直近にキャンセルされた予約の数の数え方は
//! [`CoachRecentCancelledBookingCount`] の 1 か所。コーチがレッスンのあとに残す「次までの練習」は [`BookingPractice`]（本文は [`BookingPracticeBody`]。
//! 残せる境目は [`BookingPractice::editable_from`] の 1 か所）、次の回に出す前回の回は [`PreviousPracticeLessons::pick`] の 1 か所（ADR 0024）。
//! コーチが新しい予約を受け付けるか（受付中・停止中。本部が止める・再開する）は [`CoachAcceptance`]、止めた・再開した記録は
//! [`CoachAcceptanceChange`]（止めた記録は理由 [`CoachSuspensionReason`] を持つ）。コーチのお休み（本部が期間の予約を
//! まとめてキャンセルし、枠を取り下げた記録）は [`CoachLeave`]（依頼は [`CoachLeaveRequest`]、生徒への一言は
//! [`CoachLeaveNote`]、キャンセルした予約の写しは [`CoachLeaveBooking`]）。期間の何を片づけるかは [`CoachLeaveTargets`] の
//! 1 か所（本部が確かめる一覧とお休みにする操作が共に使う）。コーチが前もって生徒に知らせる「休みの予告」（本部のお休みとは別の集約）は
//! [`CoachTimeOffNotice`]（ID [`CoachTimeOffNoticeId`]、ひとこと [`CoachTimeOffMessage`]、状態 [`CoachTimeOffStatus`]、日付の境目
//! [`TimeOffWindow`]、断る理由 [`CoachTimeOffNoticeError`]）。お休み中に直せる範囲（ADR 0028 の案 A）の判定は
//! [`CoachTimeOffNotice::revise`] の 1 か所。生徒の次の操作（確定待ち → 入室できる同期レッスン → 完了の
//! 記録なし → 次の同期レッスン → 添削待ち → 月額契約なし）の決め方は [`NextAction::decide`] の 1 か所（ADR 0010）。不変条件の違反は
//! [`SchedulingError`]。

mod booking;
mod booking_cancel_reason;
mod booking_cancel_reason_note;
mod booking_canceller;
mod booking_id;
mod booking_lateness;
mod booking_lateness_error;
mod booking_lesson_goal;
mod booking_lesson_goal_body;
mod booking_lesson_goal_body_error;
mod booking_lesson_goal_error;
mod booking_lesson_menu;
mod booking_period;
mod booking_practice;
mod booking_practice_body;
mod booking_practice_body_error;
mod booking_practice_error;
mod booking_status;
mod booking_status_change;
mod cancel_reason_filter;
mod cancellation_decision;
mod cancellation_policy;
mod cancellation_preview;
mod coach_acceptance;
mod coach_acceptance_change;
mod coach_acceptance_status;
mod coach_booked_students;
mod coach_calendar;
mod coach_leave;
mod coach_leave_booking;
mod coach_leave_id;
mod coach_leave_note;
mod coach_leave_request;
mod coach_leave_targets;
mod coach_recent_cancelled_booking_count;
mod coach_suspension_reason;
mod coach_time_off_message;
mod coach_time_off_notice;
mod coach_time_off_notice_error;
mod coach_time_off_notice_id;
mod coach_time_off_status;
mod lateness_minutes;
mod lateness_minutes_error;
mod next_action;
mod previous_practice_lessons;
mod recent_lesson_menu_bookings;
mod recent_student_bookings;
mod scheduling_error;
mod series_occurrence;
mod series_occurrence_outcome;
mod series_weeks;
mod slot;
mod slot_capacity;
mod slot_id;
mod slot_seats;
mod slot_status;
mod slot_supply;
mod slot_supply_status;
mod student_cancel_answer;
mod student_cancel_answer_error;
mod time_off_window;
mod unbooked_lesson_menu_filter;
mod weekly_slot_series;

pub use booking::Booking;
pub use booking_cancel_reason::BookingCancelReason;
pub use booking_cancel_reason_note::BookingCancelReasonNote;
pub use booking_canceller::BookingCanceller;
pub use booking_id::BookingId;
pub use booking_lateness::BookingLateness;
pub use booking_lateness_error::BookingLatenessError;
pub use booking_lesson_goal::BookingLessonGoal;
pub use booking_lesson_goal_body::BookingLessonGoalBody;
pub use booking_lesson_goal_body_error::BookingLessonGoalBodyError;
pub use booking_lesson_goal_error::BookingLessonGoalError;
pub use booking_lesson_menu::BookingLessonMenu;
pub use booking_period::BookingPeriod;
pub use booking_practice::BookingPractice;
pub use booking_practice_body::BookingPracticeBody;
pub use booking_practice_body_error::BookingPracticeBodyError;
pub use booking_practice_error::BookingPracticeError;
pub use booking_status::BookingStatus;
pub use booking_status_change::BookingStatusChange;
pub use cancel_reason_filter::CancelReasonFilter;
pub use cancellation_decision::CancellationDecision;
pub use cancellation_policy::CancellationPolicy;
pub use cancellation_preview::CancellationPreview;
pub use coach_acceptance::CoachAcceptance;
pub use coach_acceptance_change::CoachAcceptanceChange;
pub use coach_acceptance_status::CoachAcceptanceStatus;
pub use coach_booked_students::CoachBookedStudents;
pub use coach_calendar::CoachCalendar;
pub use coach_leave::CoachLeave;
pub use coach_leave_booking::CoachLeaveBooking;
pub use coach_leave_id::CoachLeaveId;
pub use coach_leave_note::CoachLeaveNote;
pub use coach_leave_request::CoachLeaveRequest;
pub use coach_leave_targets::CoachLeaveTargets;
pub use coach_recent_cancelled_booking_count::CoachRecentCancelledBookingCount;
pub use coach_suspension_reason::CoachSuspensionReason;
pub use coach_time_off_message::CoachTimeOffMessage;
pub use coach_time_off_notice::CoachTimeOffNotice;
pub use coach_time_off_notice_error::CoachTimeOffNoticeError;
pub use coach_time_off_notice_id::CoachTimeOffNoticeId;
pub use coach_time_off_status::CoachTimeOffStatus;
pub use lateness_minutes::LatenessMinutes;
pub use lateness_minutes_error::LatenessMinutesError;
pub use next_action::NextAction;
pub use previous_practice_lessons::PreviousPracticeLessons;
pub use recent_lesson_menu_bookings::RecentLessonMenuBookings;
pub use recent_student_bookings::RecentStudentBookings;
pub use scheduling_error::SchedulingError;
pub use series_occurrence::SeriesOccurrence;
pub use series_occurrence_outcome::SeriesOccurrenceOutcome;
pub use series_weeks::SeriesWeeks;
pub use slot::Slot;
pub use slot_capacity::SlotCapacity;
pub use slot_id::SlotId;
pub use slot_seats::SlotSeats;
pub use slot_status::SlotStatus;
pub use slot_supply::SlotSupply;
pub use slot_supply_status::SlotSupplyStatus;
pub use student_cancel_answer::StudentCancelAnswer;
pub use student_cancel_answer_error::StudentCancelAnswerError;
pub use time_off_window::TimeOffWindow;
pub use unbooked_lesson_menu_filter::UnbookedLessonMenuFilter;
pub use weekly_slot_series::WeeklySlotSeries;
