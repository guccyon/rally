//! scheduling（予約と枠）の失敗を、OpenAPI の `Error` の応答に写す。
//!
//! 不変条件の違反（[`SchedulingError`]）の文言と、ユースケースの失敗（予約の作成・確定・キャンセルと枠の公開・取り下げ）の
//! HTTP の状態・`code` はここだけで決める（`/bookings`・`/slots` のハンドラーは変種を個別に拾わない）。同じ変種でも
//! 操作で応答が違うので、ユースケースの失敗ごとに写す。どの写しも変種を漏れなく並べる（変種を足したらここで決める）。
//!
//! - 予約の作成（`createBooking`）: ないスロットと閉じた枠（`SlotNotOpen` の `closed`）は 404 `not_found`、満席・
//!   同じ生徒の 2 回目・公開中でない枠（`SlotAlreadyBooked`・`SlotAlreadyBookedByStudent`・`SlotNotOpen`）は 409
//!   `slot_already_booked`（文言で分ける）、2 回目の体験予約（`TrialAlreadyUsed`）は 409 `trial_already_used`、
//!   体験を使った月額契約の前の生徒の通常の予約（`LiveLessonNotEntitled`）は 403 `live_lesson_not_entitled`、
//!   受付を止めているコーチの枠（`CoachNotAcceptingBookings`）は 409 `coach_not_accepting_bookings`、それ以外は 422
//!   `validation_failed`
//! - 予約の確定（`confirmBooking`）: ない予約と別の生徒の予約（`BookingOfAnotherStudent`。あることも知らせない）は
//!   404 `not_found`、確定前でない予約・公開中でない枠（`BookingNotPending`・`SlotNotOpen`）は 409
//!   `invalid_booking_state`、ビデオ通話の暦月の枠が残っていない（`LiveLessonQuotaExceeded`）は 409
//!   `live_lesson_quota_exceeded`（受講権の枠の消費と同じ応答。[`entitlement_error::live_lesson_quota_exceeded`]）、
//!   それ以外は確定では起きない（保存した値の破損）ので 500
//! - 予約のキャンセル（`cancelBooking`）: ない予約と別の生徒の予約は 404 `not_found`、キャンセル済み
//!   （`BookingAlreadyCancelled`）は 409 `invalid_booking_state`、それ以外は 500
//! - 枠の公開（`publishSlot`）: 同じコーチの枠と重なる（`SlotOverlaps`）は 409 `slot_overlaps`、結びつけるメニューが
//!   ないのと、それ以外の違反は 422 `validation_failed`
//! - 毎週のまとめ公開の確かめ・公開（`previewWeeklySlots`・`publishWeeklySlots`。`PublishWeeklySlotsError`）: 条件の誤り
//!   （`Invalid`。外す週が並びに無い・全部の週を外すを含む）と結びつけるメニューがない（`LessonMenuNotFound`）は 422
//!   `validation_failed`、保存先の障害（`Unavailable`）は 500
//! - 枠の取り下げ（`withdrawMySlot`）: ない枠と別のコーチの枠（`SlotOfAnotherCoach`。あることも知らせない）は 404
//!   `not_found`、有効な予約が入っている（`SlotHasActiveBookings`）は 409 `slot_has_active_booking`、始まった
//!   （`SlotAlreadyStarted`）は 409 `slot_already_started`、すでに閉じた（`SlotNotOpen` の `closed`）は 409
//!   `slot_already_closed`、それ以外は取り下げでは起きない（保存した値の破損）ので 500
//! - 本部が見る予約の一覧（`listBookings`）とキャンセルされた予約の一覧（`listCancelledBookings`）と予約枠の需給（`getSlotSupply`）と
//!   コーチの自分の枠の一覧（`listMyCoachSlots`）（同じ `ListBookingsError`）: 期間の違反（`BookingPeriodEndsBeforeItStarts`・`BookingPeriodTooLong`）は
//!   422 `validation_failed`、それ以外は一覧では起きないので 500
//! - 本部が送ったお知らせの一覧（`listAnnouncements`。notification の `ListAnnouncementsError`）: 期間は同じ
//!   `BookingPeriod` の規則なので、違反は `From<SchedulingError>` で同じ文言の 422 `validation_failed`
//! - コーチが受けた評価の一覧（`listCoachReviews` の `from`・`to`。review の `ListCoachReviewsError`）: お知らせの一覧と同じ
//!   `BookingPeriod` の規則なので、違反は `From<SchedulingError>` で同じ文言の 422 `validation_failed`
//! - 本部が見る予約 1 件の詳細（`getBooking`）: ない予約は 404 `not_found`、保存先の障害は 500
//! - コーチの受付の停止・再開（`suspendCoach`・`resumeCoach`）: コーチがいない（コーチでないアカウントも）は 404
//!   `not_found`、停止中のコーチの停止（`CoachAlreadySuspended`）は 409 `coach_already_suspended`、受付中のコーチの再開
//!   （`CoachNotSuspended`）は 409 `coach_not_suspended`、それ以外は停止・再開では起きないので 500（停止の理由が長すぎる
//!   `CoachSuspensionReasonTooLong` は境界で理由を作るときに `From<SchedulingError>` で 422 にする）
//! - 本部が見るコーチのお休みの期間の予約と枠・お休みにする操作（`getCoachLeavePreview`・`startCoachLeave`。
//!   `CoachLeaveError`）: コーチがいない（コーチでないアカウントも）は 404 `not_found`、期間の誤り（`BookingPeriodEndsBeforeItStarts`・
//!   `BookingPeriodTooLong`）と始まりが今日以前（`CoachLeaveStartsTooSoon`）と長すぎる一言（`CoachLeaveNoteTooLong`）は 422
//!   `validation_failed`、期間の重なるお休み（`CoachLeaveOverlaps`）は 409 `coach_leave_overlaps`、確かめた後に期間の予約が
//!   変わった（`CoachLeavePreviewOutdated`）は 409 `leave_preview_outdated`、それ以外はお休みでは起きない（保存した値の破損）ので 500
//! - 境界で値を作るとき（定員の検証など。`From<SchedulingError>`）は、どの変種も 422 `validation_failed`
//!
//! 403 に当たる失敗は予約の作成の `live_lesson_not_entitled` だけ（役割は `require_role` の層が確かめ、別の生徒の予約は 404 で隠す）。

use application::scheduling::{
    CancelBookingError, ChangeCoachAcceptanceError, CoachLeaveError, ConfirmBookingError,
    CreateBookingError, GetBookingError, ListBookingsError, PublishSlotError,
    PublishWeeklySlotsError, WithdrawSlotError, slot_id_uuid,
};
use domain::scheduling::{SchedulingError, SlotStatus, StudentCancelAnswerError};

use crate::{
    contract::sport_to_contract,
    entitlement_error,
    error::ApiError,
    message::{self, booking_status_label},
};

/// 予約できるスロットがない 404（閉じた枠も同じ）。
pub(crate) fn slot_not_found() -> ApiError {
    ApiError::not_found("予約できるスロットがない")
}

/// 予約がない 404（別の生徒の予約も同じ）。
pub(crate) fn booking_not_found() -> ApiError {
    ApiError::not_found("予約がない")
}

/// 取り下げる枠がない 404（別のコーチの枠も同じ）。
pub(crate) fn coach_slot_not_found() -> ApiError {
    ApiError::not_found("スロットがない")
}

/// 受付を止める・再開するコーチがいない 404（コーチでないアカウントも同じ）。
pub(crate) fn coach_not_found() -> ApiError {
    ApiError::not_found("コーチがいない")
}

/// 生徒のキャンセルの答え（`cancelBooking` の `cancel_reason`・`cancel_reason_note`）が付けられない 422。
impl From<StudentCancelAnswerError> for ApiError {
    fn from(error: StudentCancelAnswerError) -> Self {
        Self::validation_failed(match error {
            StudentCancelAnswerError::NotStudentSelectable => {
                "このキャンセルの理由は選べません".to_string()
            }
            StudentCancelAnswerError::NoteWithoutOther => {
                "一言は、理由が「そのほか」のときだけ付けられます".to_string()
            }
            StudentCancelAnswerError::NoteTooLong { max } => {
                format!("キャンセルの一言は{max}文字以内で入力してください")
            }
        })
    }
}

/// 境界で作った値（定員など）が不変条件を満たさない 422。
impl From<SchedulingError> for ApiError {
    fn from(error: SchedulingError) -> Self {
        Self::validation_failed(describe(&error))
    }
}

impl From<CreateBookingError> for ApiError {
    fn from(error: CreateBookingError) -> Self {
        let error = match error {
            CreateBookingError::SlotNotFound => return slot_not_found(),
            CreateBookingError::Invalid(error) => error,
            CreateBookingError::Unavailable(error) => return Self::internal(error),
        };
        match error {
            // 閉じた枠は生徒の検索に出ないので、ない枠と同じに扱う
            SchedulingError::SlotNotOpen {
                status: SlotStatus::Closed,
            } => slot_not_found(),
            // 満席と、同じ生徒の同じ枠への 2 回目は、どちらも 409 slot_already_booked（文言で分ける）
            SchedulingError::SlotAlreadyBooked
            | SchedulingError::SlotAlreadyBookedByStudent
            | SchedulingError::SlotNotOpen { .. } => {
                Self::conflict("slot_already_booked", describe(&error))
            }
            SchedulingError::TrialAlreadyUsed => {
                Self::conflict("trial_already_used", describe(&error))
            }
            SchedulingError::LiveLessonNotEntitled => {
                Self::forbidden_because("live_lesson_not_entitled", describe(&error))
            }
            SchedulingError::CoachNotAcceptingBookings => {
                Self::conflict("coach_not_accepting_bookings", describe(&error))
            }
            SchedulingError::SlotEndsBeforeItStarts
            | SchedulingError::SlotStartsInThePast
            | SchedulingError::SlotStartsTooFarAhead
            | SchedulingError::SlotOverlaps { .. }
            | SchedulingError::SlotOfAnotherCoach
            | SchedulingError::SlotCapacityOutOfRange { .. }
            | SchedulingError::SlotNotBooked { .. }
            | SchedulingError::SlotSeatsOverCapacity { .. }
            | SchedulingError::SlotStatusMismatchesSeats { .. }
            | SchedulingError::BookingNotPending { .. }
            | SchedulingError::BookingAlreadyCancelled
            | SchedulingError::BookingOfAnotherStudent
            | SchedulingError::BookingOfAnotherSlot
            | SchedulingError::LiveLessonQuotaExceeded
            | SchedulingError::LessonMenuOfAnotherCoach
            | SchedulingError::LessonMenuNotPublished
            | SchedulingError::LessonMenuNotLive
            | SchedulingError::LessonMenuSportMismatch { .. }
            | SchedulingError::SlotLengthMismatchesLessonMenu { .. }
            | SchedulingError::SlotHasActiveBookings { .. }
            | SchedulingError::SlotAlreadyStarted
            | SchedulingError::BookingPeriodEndsBeforeItStarts
            | SchedulingError::BookingPeriodTooLong { .. }
            | SchedulingError::CoachAlreadySuspended
            | SchedulingError::CoachNotSuspended
            | SchedulingError::CoachSuspensionReasonTooLong { .. }
            | SchedulingError::CoachLeaveStartsTooSoon
            | SchedulingError::CoachLeaveOverlaps
            | SchedulingError::CoachLeavePreviewOutdated
            | SchedulingError::CoachLeaveNoteTooLong { .. }
            | SchedulingError::SeriesWeeksOutOfRange { .. }
            | SchedulingError::SeriesSlotTooLong
            | SchedulingError::ExcludedOccurrenceNotInSeries
            | SchedulingError::NothingToPublish => Self::from(error),
        }
    }
}

impl From<ConfirmBookingError> for ApiError {
    fn from(error: ConfirmBookingError) -> Self {
        let error = match error {
            ConfirmBookingError::BookingNotFound => return booking_not_found(),
            ConfirmBookingError::Invalid(error) => error,
            ConfirmBookingError::Unavailable(error) => return Self::internal(error),
        };
        match error {
            // 別の生徒の予約は、あることも知らせない
            SchedulingError::BookingOfAnotherStudent => booking_not_found(),
            SchedulingError::BookingNotPending { .. } | SchedulingError::SlotNotOpen { .. } => {
                Self::conflict("invalid_booking_state", describe(&error))
            }
            SchedulingError::LiveLessonQuotaExceeded => {
                entitlement_error::live_lesson_quota_exceeded()
            }
            SchedulingError::SlotEndsBeforeItStarts
            | SchedulingError::SlotStartsInThePast
            | SchedulingError::SlotStartsTooFarAhead
            | SchedulingError::SlotOverlaps { .. }
            | SchedulingError::SlotOfAnotherCoach
            | SchedulingError::SlotCapacityOutOfRange { .. }
            | SchedulingError::SlotNotBooked { .. }
            | SchedulingError::SlotAlreadyBooked
            | SchedulingError::SlotSeatsOverCapacity { .. }
            | SchedulingError::SlotStatusMismatchesSeats { .. }
            | SchedulingError::SlotAlreadyBookedByStudent
            | SchedulingError::TrialAlreadyUsed
            | SchedulingError::LiveLessonNotEntitled
            | SchedulingError::BookingAlreadyCancelled
            | SchedulingError::BookingOfAnotherSlot
            | SchedulingError::LessonMenuOfAnotherCoach
            | SchedulingError::LessonMenuNotPublished
            | SchedulingError::LessonMenuNotLive
            | SchedulingError::LessonMenuSportMismatch { .. }
            | SchedulingError::SlotLengthMismatchesLessonMenu { .. }
            | SchedulingError::SlotHasActiveBookings { .. }
            | SchedulingError::SlotAlreadyStarted
            | SchedulingError::BookingPeriodEndsBeforeItStarts
            | SchedulingError::BookingPeriodTooLong { .. }
            | SchedulingError::CoachAlreadySuspended
            | SchedulingError::CoachNotSuspended
            | SchedulingError::CoachNotAcceptingBookings
            | SchedulingError::CoachSuspensionReasonTooLong { .. }
            | SchedulingError::CoachLeaveStartsTooSoon
            | SchedulingError::CoachLeaveOverlaps
            | SchedulingError::CoachLeavePreviewOutdated
            | SchedulingError::CoachLeaveNoteTooLong { .. }
            | SchedulingError::SeriesWeeksOutOfRange { .. }
            | SchedulingError::SeriesSlotTooLong
            | SchedulingError::ExcludedOccurrenceNotInSeries
            | SchedulingError::NothingToPublish => Self::internal(error),
        }
    }
}

impl From<CancelBookingError> for ApiError {
    fn from(error: CancelBookingError) -> Self {
        let error = match error {
            CancelBookingError::BookingNotFound => return booking_not_found(),
            CancelBookingError::Invalid(error) => error,
            CancelBookingError::Unavailable(error) => return Self::internal(error),
        };
        match error {
            // 別の生徒の予約は、あることも知らせない
            SchedulingError::BookingOfAnotherStudent => booking_not_found(),
            SchedulingError::BookingAlreadyCancelled => {
                Self::conflict("invalid_booking_state", describe(&error))
            }
            SchedulingError::SlotEndsBeforeItStarts
            | SchedulingError::SlotStartsInThePast
            | SchedulingError::SlotStartsTooFarAhead
            | SchedulingError::SlotOverlaps { .. }
            | SchedulingError::SlotOfAnotherCoach
            | SchedulingError::SlotNotOpen { .. }
            | SchedulingError::SlotCapacityOutOfRange { .. }
            | SchedulingError::SlotNotBooked { .. }
            | SchedulingError::SlotAlreadyBooked
            | SchedulingError::SlotSeatsOverCapacity { .. }
            | SchedulingError::SlotStatusMismatchesSeats { .. }
            | SchedulingError::SlotAlreadyBookedByStudent
            | SchedulingError::TrialAlreadyUsed
            | SchedulingError::LiveLessonNotEntitled
            | SchedulingError::BookingNotPending { .. }
            | SchedulingError::BookingOfAnotherSlot
            | SchedulingError::LiveLessonQuotaExceeded
            | SchedulingError::LessonMenuOfAnotherCoach
            | SchedulingError::LessonMenuNotPublished
            | SchedulingError::LessonMenuNotLive
            | SchedulingError::LessonMenuSportMismatch { .. }
            | SchedulingError::SlotLengthMismatchesLessonMenu { .. }
            | SchedulingError::SlotHasActiveBookings { .. }
            | SchedulingError::SlotAlreadyStarted
            | SchedulingError::BookingPeriodEndsBeforeItStarts
            | SchedulingError::BookingPeriodTooLong { .. }
            | SchedulingError::CoachAlreadySuspended
            | SchedulingError::CoachNotSuspended
            | SchedulingError::CoachNotAcceptingBookings
            | SchedulingError::CoachSuspensionReasonTooLong { .. }
            | SchedulingError::CoachLeaveStartsTooSoon
            | SchedulingError::CoachLeaveOverlaps
            | SchedulingError::CoachLeavePreviewOutdated
            | SchedulingError::CoachLeaveNoteTooLong { .. }
            | SchedulingError::SeriesWeeksOutOfRange { .. }
            | SchedulingError::SeriesSlotTooLong
            | SchedulingError::ExcludedOccurrenceNotInSeries
            | SchedulingError::NothingToPublish => Self::internal(error),
        }
    }
}

impl From<PublishWeeklySlotsError> for ApiError {
    fn from(error: PublishWeeklySlotsError) -> Self {
        match error {
            PublishWeeklySlotsError::Invalid(error) => Self::from(error),
            PublishWeeklySlotsError::LessonMenuNotFound => {
                Self::validation_failed(message::LESSON_MENU_NOT_FOUND)
            }
            PublishWeeklySlotsError::Unavailable(error) => Self::internal(error),
        }
    }
}

impl From<PublishSlotError> for ApiError {
    fn from(error: PublishSlotError) -> Self {
        let error = match error {
            PublishSlotError::Invalid(error) => error,
            PublishSlotError::LessonMenuNotFound => {
                return Self::validation_failed(message::LESSON_MENU_NOT_FOUND);
            }
            PublishSlotError::Unavailable(error) => return Self::internal(error),
        };
        match error {
            SchedulingError::SlotOverlaps { .. } => {
                Self::conflict("slot_overlaps", describe(&error))
            }
            SchedulingError::SlotEndsBeforeItStarts
            | SchedulingError::SlotStartsInThePast
            | SchedulingError::SlotStartsTooFarAhead
            | SchedulingError::SlotOfAnotherCoach
            | SchedulingError::SlotNotOpen { .. }
            | SchedulingError::SlotCapacityOutOfRange { .. }
            | SchedulingError::SlotNotBooked { .. }
            | SchedulingError::SlotAlreadyBooked
            | SchedulingError::SlotSeatsOverCapacity { .. }
            | SchedulingError::SlotStatusMismatchesSeats { .. }
            | SchedulingError::SlotAlreadyBookedByStudent
            | SchedulingError::TrialAlreadyUsed
            | SchedulingError::LiveLessonNotEntitled
            | SchedulingError::BookingNotPending { .. }
            | SchedulingError::BookingAlreadyCancelled
            | SchedulingError::BookingOfAnotherStudent
            | SchedulingError::BookingOfAnotherSlot
            | SchedulingError::LiveLessonQuotaExceeded
            | SchedulingError::LessonMenuOfAnotherCoach
            | SchedulingError::LessonMenuNotPublished
            | SchedulingError::LessonMenuNotLive
            | SchedulingError::LessonMenuSportMismatch { .. }
            | SchedulingError::SlotLengthMismatchesLessonMenu { .. }
            | SchedulingError::SlotHasActiveBookings { .. }
            | SchedulingError::SlotAlreadyStarted
            | SchedulingError::BookingPeriodEndsBeforeItStarts
            | SchedulingError::BookingPeriodTooLong { .. }
            | SchedulingError::CoachAlreadySuspended
            | SchedulingError::CoachNotSuspended
            | SchedulingError::CoachNotAcceptingBookings
            | SchedulingError::CoachSuspensionReasonTooLong { .. }
            | SchedulingError::CoachLeaveStartsTooSoon
            | SchedulingError::CoachLeaveOverlaps
            | SchedulingError::CoachLeavePreviewOutdated
            | SchedulingError::CoachLeaveNoteTooLong { .. }
            | SchedulingError::SeriesWeeksOutOfRange { .. }
            | SchedulingError::SeriesSlotTooLong
            | SchedulingError::ExcludedOccurrenceNotInSeries
            | SchedulingError::NothingToPublish => Self::from(error),
        }
    }
}

impl From<WithdrawSlotError> for ApiError {
    fn from(error: WithdrawSlotError) -> Self {
        let error = match error {
            WithdrawSlotError::SlotNotFound => return coach_slot_not_found(),
            WithdrawSlotError::Invalid(error) => error,
            WithdrawSlotError::Unavailable(error) => return Self::internal(error),
        };
        match error {
            // 別のコーチの枠は、あることも知らせない
            SchedulingError::SlotOfAnotherCoach => coach_slot_not_found(),
            SchedulingError::SlotHasActiveBookings { .. } => {
                Self::conflict("slot_has_active_booking", describe(&error))
            }
            SchedulingError::SlotAlreadyStarted => {
                Self::conflict("slot_already_started", describe(&error))
            }
            SchedulingError::SlotNotOpen {
                status: SlotStatus::Closed,
            } => Self::conflict("slot_already_closed", describe(&error)),
            SchedulingError::SlotEndsBeforeItStarts
            | SchedulingError::SlotStartsInThePast
            | SchedulingError::SlotStartsTooFarAhead
            | SchedulingError::SlotOverlaps { .. }
            | SchedulingError::SlotNotOpen { .. }
            | SchedulingError::SlotCapacityOutOfRange { .. }
            | SchedulingError::SlotNotBooked { .. }
            | SchedulingError::SlotAlreadyBooked
            | SchedulingError::SlotSeatsOverCapacity { .. }
            | SchedulingError::SlotStatusMismatchesSeats { .. }
            | SchedulingError::SlotAlreadyBookedByStudent
            | SchedulingError::TrialAlreadyUsed
            | SchedulingError::LiveLessonNotEntitled
            | SchedulingError::BookingNotPending { .. }
            | SchedulingError::BookingAlreadyCancelled
            | SchedulingError::BookingOfAnotherStudent
            | SchedulingError::BookingOfAnotherSlot
            | SchedulingError::LiveLessonQuotaExceeded
            | SchedulingError::LessonMenuOfAnotherCoach
            | SchedulingError::LessonMenuNotPublished
            | SchedulingError::LessonMenuNotLive
            | SchedulingError::LessonMenuSportMismatch { .. }
            | SchedulingError::SlotLengthMismatchesLessonMenu { .. }
            | SchedulingError::BookingPeriodEndsBeforeItStarts
            | SchedulingError::BookingPeriodTooLong { .. }
            | SchedulingError::CoachAlreadySuspended
            | SchedulingError::CoachNotSuspended
            | SchedulingError::CoachNotAcceptingBookings
            | SchedulingError::CoachSuspensionReasonTooLong { .. }
            | SchedulingError::CoachLeaveStartsTooSoon
            | SchedulingError::CoachLeaveOverlaps
            | SchedulingError::CoachLeavePreviewOutdated
            | SchedulingError::CoachLeaveNoteTooLong { .. }
            | SchedulingError::SeriesWeeksOutOfRange { .. }
            | SchedulingError::SeriesSlotTooLong
            | SchedulingError::ExcludedOccurrenceNotInSeries
            | SchedulingError::NothingToPublish => Self::internal(error),
        }
    }
}

impl From<GetBookingError> for ApiError {
    fn from(error: GetBookingError) -> Self {
        match error {
            GetBookingError::NotFound => booking_not_found(),
            GetBookingError::Unavailable(error) => Self::internal(error),
        }
    }
}

impl From<ListBookingsError> for ApiError {
    fn from(error: ListBookingsError) -> Self {
        let error = match error {
            ListBookingsError::Invalid(error) => error,
            ListBookingsError::Unavailable(error) => return Self::internal(error),
        };
        match error {
            SchedulingError::BookingPeriodEndsBeforeItStarts
            | SchedulingError::BookingPeriodTooLong { .. } => Self::from(error),
            SchedulingError::SlotEndsBeforeItStarts
            | SchedulingError::SlotStartsInThePast
            | SchedulingError::SlotStartsTooFarAhead
            | SchedulingError::SlotOverlaps { .. }
            | SchedulingError::SlotOfAnotherCoach
            | SchedulingError::SlotNotOpen { .. }
            | SchedulingError::SlotCapacityOutOfRange { .. }
            | SchedulingError::SlotNotBooked { .. }
            | SchedulingError::SlotAlreadyBooked
            | SchedulingError::SlotSeatsOverCapacity { .. }
            | SchedulingError::SlotStatusMismatchesSeats { .. }
            | SchedulingError::SlotAlreadyBookedByStudent
            | SchedulingError::TrialAlreadyUsed
            | SchedulingError::LiveLessonNotEntitled
            | SchedulingError::BookingNotPending { .. }
            | SchedulingError::BookingAlreadyCancelled
            | SchedulingError::BookingOfAnotherStudent
            | SchedulingError::BookingOfAnotherSlot
            | SchedulingError::LiveLessonQuotaExceeded
            | SchedulingError::LessonMenuOfAnotherCoach
            | SchedulingError::LessonMenuNotPublished
            | SchedulingError::LessonMenuNotLive
            | SchedulingError::LessonMenuSportMismatch { .. }
            | SchedulingError::SlotLengthMismatchesLessonMenu { .. }
            | SchedulingError::SlotHasActiveBookings { .. }
            | SchedulingError::SlotAlreadyStarted
            | SchedulingError::CoachAlreadySuspended
            | SchedulingError::CoachNotSuspended
            | SchedulingError::CoachNotAcceptingBookings
            | SchedulingError::CoachSuspensionReasonTooLong { .. }
            | SchedulingError::CoachLeaveStartsTooSoon
            | SchedulingError::CoachLeaveOverlaps
            | SchedulingError::CoachLeavePreviewOutdated
            | SchedulingError::CoachLeaveNoteTooLong { .. }
            | SchedulingError::SeriesWeeksOutOfRange { .. }
            | SchedulingError::SeriesSlotTooLong
            | SchedulingError::ExcludedOccurrenceNotInSeries
            | SchedulingError::NothingToPublish => Self::internal(error),
        }
    }
}

impl From<ChangeCoachAcceptanceError> for ApiError {
    fn from(error: ChangeCoachAcceptanceError) -> Self {
        let error = match error {
            ChangeCoachAcceptanceError::CoachNotFound => return coach_not_found(),
            ChangeCoachAcceptanceError::Invalid(error) => error,
            ChangeCoachAcceptanceError::Unavailable(error) => return Self::internal(error),
        };
        match error {
            SchedulingError::CoachAlreadySuspended => {
                Self::conflict("coach_already_suspended", describe(&error))
            }
            SchedulingError::CoachNotSuspended => {
                Self::conflict("coach_not_suspended", describe(&error))
            }
            SchedulingError::SlotEndsBeforeItStarts
            | SchedulingError::SlotStartsInThePast
            | SchedulingError::SlotStartsTooFarAhead
            | SchedulingError::SlotOverlaps { .. }
            | SchedulingError::SlotOfAnotherCoach
            | SchedulingError::SlotNotOpen { .. }
            | SchedulingError::SlotCapacityOutOfRange { .. }
            | SchedulingError::SlotNotBooked { .. }
            | SchedulingError::SlotAlreadyBooked
            | SchedulingError::SlotSeatsOverCapacity { .. }
            | SchedulingError::SlotStatusMismatchesSeats { .. }
            | SchedulingError::SlotAlreadyBookedByStudent
            | SchedulingError::TrialAlreadyUsed
            | SchedulingError::LiveLessonNotEntitled
            | SchedulingError::BookingNotPending { .. }
            | SchedulingError::BookingAlreadyCancelled
            | SchedulingError::BookingOfAnotherStudent
            | SchedulingError::BookingOfAnotherSlot
            | SchedulingError::LiveLessonQuotaExceeded
            | SchedulingError::LessonMenuOfAnotherCoach
            | SchedulingError::LessonMenuNotPublished
            | SchedulingError::LessonMenuNotLive
            | SchedulingError::LessonMenuSportMismatch { .. }
            | SchedulingError::SlotLengthMismatchesLessonMenu { .. }
            | SchedulingError::SlotHasActiveBookings { .. }
            | SchedulingError::SlotAlreadyStarted
            | SchedulingError::BookingPeriodEndsBeforeItStarts
            | SchedulingError::BookingPeriodTooLong { .. }
            | SchedulingError::CoachNotAcceptingBookings
            | SchedulingError::CoachSuspensionReasonTooLong { .. }
            | SchedulingError::CoachLeaveStartsTooSoon
            | SchedulingError::CoachLeaveOverlaps
            | SchedulingError::CoachLeavePreviewOutdated
            | SchedulingError::CoachLeaveNoteTooLong { .. }
            | SchedulingError::SeriesWeeksOutOfRange { .. }
            | SchedulingError::SeriesSlotTooLong
            | SchedulingError::ExcludedOccurrenceNotInSeries
            | SchedulingError::NothingToPublish => Self::internal(error),
        }
    }
}

impl From<CoachLeaveError> for ApiError {
    fn from(error: CoachLeaveError) -> Self {
        let error = match error {
            CoachLeaveError::CoachNotFound => return coach_not_found(),
            CoachLeaveError::Invalid(error) => error,
            CoachLeaveError::Unavailable(error) => return Self::internal(error),
        };
        match error {
            SchedulingError::CoachLeaveOverlaps => {
                Self::conflict("coach_leave_overlaps", describe(&error))
            }
            SchedulingError::CoachLeavePreviewOutdated => {
                Self::conflict("leave_preview_outdated", describe(&error))
            }
            SchedulingError::BookingPeriodEndsBeforeItStarts
            | SchedulingError::BookingPeriodTooLong { .. }
            | SchedulingError::CoachLeaveStartsTooSoon
            | SchedulingError::CoachLeaveNoteTooLong { .. } => {
                Self::validation_failed(describe(&error))
            }
            SchedulingError::SlotEndsBeforeItStarts
            | SchedulingError::SlotStartsInThePast
            | SchedulingError::SlotStartsTooFarAhead
            | SchedulingError::SlotOverlaps { .. }
            | SchedulingError::SlotOfAnotherCoach
            | SchedulingError::SlotNotOpen { .. }
            | SchedulingError::SlotCapacityOutOfRange { .. }
            | SchedulingError::SlotNotBooked { .. }
            | SchedulingError::SlotAlreadyBooked
            | SchedulingError::SlotSeatsOverCapacity { .. }
            | SchedulingError::SlotStatusMismatchesSeats { .. }
            | SchedulingError::SlotAlreadyBookedByStudent
            | SchedulingError::TrialAlreadyUsed
            | SchedulingError::LiveLessonNotEntitled
            | SchedulingError::BookingNotPending { .. }
            | SchedulingError::BookingAlreadyCancelled
            | SchedulingError::BookingOfAnotherStudent
            | SchedulingError::BookingOfAnotherSlot
            | SchedulingError::LiveLessonQuotaExceeded
            | SchedulingError::LessonMenuOfAnotherCoach
            | SchedulingError::LessonMenuNotPublished
            | SchedulingError::LessonMenuNotLive
            | SchedulingError::LessonMenuSportMismatch { .. }
            | SchedulingError::SlotLengthMismatchesLessonMenu { .. }
            | SchedulingError::SlotHasActiveBookings { .. }
            | SchedulingError::SlotAlreadyStarted
            | SchedulingError::CoachAlreadySuspended
            | SchedulingError::CoachNotSuspended
            | SchedulingError::CoachNotAcceptingBookings
            | SchedulingError::CoachSuspensionReasonTooLong { .. }
            | SchedulingError::SeriesWeeksOutOfRange { .. }
            | SchedulingError::SeriesSlotTooLong
            | SchedulingError::ExcludedOccurrenceNotInSeries
            | SchedulingError::NothingToPublish => Self::internal(error),
        }
    }
}

/// 不変条件の違反の説明（API の `message`）。
fn describe(error: &SchedulingError) -> String {
    match error {
        SchedulingError::SlotEndsBeforeItStarts => "スロットの開始が終了より前でない".to_string(),
        SchedulingError::SlotStartsInThePast => {
            "過去の開始の枠は公開できない（開始は現在時刻より後にする）".to_string()
        }
        SchedulingError::SlotStartsTooFarAhead => {
            "開始が先すぎる枠は公開できない（開始は公開する時刻から 1 年（366 日）以内にする）"
                .to_string()
        }
        SchedulingError::SlotOverlaps { existing } => format!(
            "同じコーチの枠（{}）と期間が重なる",
            slot_id_uuid::format(*existing)
        ),
        SchedulingError::SlotOfAnotherCoach => "別のコーチの枠は扱えない".to_string(),
        SchedulingError::SlotNotOpen { status } => {
            format!("スロットが公開中でない（{}）", slot_status_label(*status))
        }
        SchedulingError::SlotCapacityOutOfRange { min, max } => {
            format!("スロットの定員は {min}〜{max} の整数")
        }
        SchedulingError::SlotNotBooked { status } => {
            format!("スロットが予約済みでない（{}）", slot_status_label(*status))
        }
        SchedulingError::SlotAlreadyBooked => "スロットはすでに予約されている".to_string(),
        SchedulingError::SlotAlreadyBookedByStudent => {
            "このスロットはすでに予約している".to_string()
        }
        SchedulingError::SlotSeatsOverCapacity { capacity, active } => {
            format!("スロットの有効な予約は定員 {capacity} まで（{active} 件）")
        }
        SchedulingError::SlotStatusMismatchesSeats { status } => format!(
            "スロットの状態と予約の数が合わない（{}）",
            slot_status_label(*status)
        ),
        SchedulingError::TrialAlreadyUsed => "体験予約は初回の予約だけ".to_string(),
        SchedulingError::LiveLessonNotEntitled => {
            "体験を使った後のビデオ通話の予約は月額契約の生徒だけ".to_string()
        }
        SchedulingError::BookingNotPending { status } => {
            format!("確定待ちの予約でない（{}）", booking_status_label(*status))
        }
        SchedulingError::BookingAlreadyCancelled => "予約はキャンセル済み".to_string(),
        SchedulingError::BookingOfAnotherStudent => "別の生徒の予約は扱えない".to_string(),
        SchedulingError::BookingOfAnotherSlot => "予約と別のスロットは扱えない".to_string(),
        SchedulingError::LiveLessonQuotaExceeded => {
            entitlement_error::LIVE_LESSON_QUOTA_EXCEEDED.to_string()
        }
        SchedulingError::LessonMenuOfAnotherCoach => {
            "枠に結びつけられるのは自分のレッスンメニューだけ".to_string()
        }
        SchedulingError::LessonMenuNotPublished => {
            "公開中でないレッスンメニューは枠に結びつけられない".to_string()
        }
        SchedulingError::LessonMenuNotLive => {
            "非同期レッスンのメニューは枠に結びつけられない（同期レッスンのメニューだけ）"
                .to_string()
        }
        SchedulingError::LessonMenuSportMismatch { menu, slot } => format!(
            "レッスンメニューのスポーツ（{}）が枠のスポーツ（{}）と違う",
            sport_to_contract(*menu),
            sport_to_contract(*slot)
        ),
        SchedulingError::SlotLengthMismatchesLessonMenu { minutes } => {
            format!("枠の長さがレッスンメニューの 1 回の時間（{minutes} 分）と違う")
        }
        SchedulingError::SlotHasActiveBookings { active } => {
            format!("予約が入っている枠は取り下げられない（有効な予約 {active} 件）")
        }
        SchedulingError::SlotAlreadyStarted => "始まった枠は取り下げられない".to_string(),
        SchedulingError::BookingPeriodEndsBeforeItStarts => {
            "to は from と同じ日か、それより後の日付にする".to_string()
        }
        SchedulingError::BookingPeriodTooLong { max_days } => {
            format!("from から to までは {max_days} 日まで")
        }
        SchedulingError::CoachAlreadySuspended => "コーチの受付はすでに止めてある".to_string(),
        SchedulingError::CoachNotSuspended => "コーチの受付は止めていない".to_string(),
        SchedulingError::CoachNotAcceptingBookings => {
            "このコーチは今、新しい予約を受け付けていない".to_string()
        }
        SchedulingError::CoachSuspensionReasonTooLong { max } => {
            format!("受付を止める理由は {max} 文字まで")
        }
        SchedulingError::CoachLeaveStartsTooSoon => {
            "お休みの始まりの日は明日以降にする".to_string()
        }
        SchedulingError::CoachLeaveOverlaps => "この期間に重なるお休みがもうある".to_string(),
        SchedulingError::CoachLeavePreviewOutdated => {
            "期間の予約が確かめたあとに変わった（expected_booking_ids と今の予約が違う）"
                .to_string()
        }
        SchedulingError::CoachLeaveNoteTooLong { max } => {
            format!("生徒への一言は {max} 文字まで")
        }
        SchedulingError::SeriesWeeksOutOfRange { min, max } => {
            format!("週数は {min}〜{max} の整数")
        }
        SchedulingError::SeriesSlotTooLong => "1 回の枠の長さは 7 日より短くする".to_string(),
        SchedulingError::ExcludedOccurrenceNotInSeries => {
            "公開しない週に、並びに無い開始時刻がある".to_string()
        }
        SchedulingError::NothingToPublish => "公開する週がない（全部の週を外している）".to_string(),
    }
}

/// スロットの状態の呼び名（`specs/glossary.yaml` の `slot` の `states`。admin-web の画面と同じ）。
const fn slot_status_label(status: SlotStatus) -> &'static str {
    match status {
        SlotStatus::Open => "公開中",
        SlotStatus::Booked => "予約済み",
        SlotStatus::Closed => "終了",
    }
}

#[cfg(test)]
mod tests {
    use application::Unavailable;
    use axum::http::StatusCode;
    use domain::{
        catalog::Sport,
        scheduling::{BookingStatus, SlotId},
    };

    use super::*;

    /// すべての変種と、その文言（[`describe`]）。
    fn every_variant() -> Vec<(SchedulingError, &'static str)> {
        let all = vec![
            (
                SchedulingError::SlotEndsBeforeItStarts,
                "スロットの開始が終了より前でない",
            ),
            (
                SchedulingError::SlotStartsInThePast,
                "過去の開始の枠は公開できない（開始は現在時刻より後にする）",
            ),
            (
                SchedulingError::SlotStartsTooFarAhead,
                "開始が先すぎる枠は公開できない（開始は公開する時刻から 1 年（366 日）以内にする）",
            ),
            (
                SchedulingError::SlotOverlaps {
                    existing: SlotId::from_u128(1),
                },
                "同じコーチの枠（00000000-0000-0000-0000-000000000001）と期間が重なる",
            ),
            (
                SchedulingError::SlotOfAnotherCoach,
                "別のコーチの枠は扱えない",
            ),
            (
                SchedulingError::SlotNotOpen {
                    status: SlotStatus::Booked,
                },
                "スロットが公開中でない（予約済み）",
            ),
            (
                SchedulingError::SlotNotOpen {
                    status: SlotStatus::Closed,
                },
                "スロットが公開中でない（終了）",
            ),
            (
                SchedulingError::SlotCapacityOutOfRange { min: 1, max: 6 },
                "スロットの定員は 1〜6 の整数",
            ),
            (
                SchedulingError::SlotNotBooked {
                    status: SlotStatus::Open,
                },
                "スロットが予約済みでない（公開中）",
            ),
            (
                SchedulingError::SlotAlreadyBooked,
                "スロットはすでに予約されている",
            ),
            (
                SchedulingError::SlotSeatsOverCapacity {
                    capacity: 1,
                    active: 2,
                },
                "スロットの有効な予約は定員 1 まで（2 件）",
            ),
            (
                SchedulingError::SlotStatusMismatchesSeats {
                    status: SlotStatus::Booked,
                },
                "スロットの状態と予約の数が合わない（予約済み）",
            ),
            (
                SchedulingError::SlotAlreadyBookedByStudent,
                "このスロットはすでに予約している",
            ),
            (
                SchedulingError::TrialAlreadyUsed,
                "体験予約は初回の予約だけ",
            ),
            (
                SchedulingError::LiveLessonNotEntitled,
                "体験を使った後のビデオ通話の予約は月額契約の生徒だけ",
            ),
            (
                SchedulingError::BookingNotPending {
                    status: BookingStatus::Confirmed,
                },
                "確定待ちの予約でない（確定済み）",
            ),
            (
                SchedulingError::BookingAlreadyCancelled,
                "予約はキャンセル済み",
            ),
            (
                SchedulingError::BookingOfAnotherStudent,
                "別の生徒の予約は扱えない",
            ),
            (
                SchedulingError::BookingOfAnotherSlot,
                "予約と別のスロットは扱えない",
            ),
            (
                SchedulingError::LiveLessonQuotaExceeded,
                "今月のビデオ通話の枠を使い切っている",
            ),
            (
                SchedulingError::LessonMenuOfAnotherCoach,
                "枠に結びつけられるのは自分のレッスンメニューだけ",
            ),
            (
                SchedulingError::LessonMenuNotPublished,
                "公開中でないレッスンメニューは枠に結びつけられない",
            ),
            (
                SchedulingError::LessonMenuNotLive,
                "非同期レッスンのメニューは枠に結びつけられない（同期レッスンのメニューだけ）",
            ),
            (
                SchedulingError::LessonMenuSportMismatch {
                    menu: Sport::Golf,
                    slot: Sport::Tennis,
                },
                "レッスンメニューのスポーツ（golf）が枠のスポーツ（tennis）と違う",
            ),
            (
                SchedulingError::SlotLengthMismatchesLessonMenu { minutes: 60 },
                "枠の長さがレッスンメニューの 1 回の時間（60 分）と違う",
            ),
            (
                SchedulingError::SlotHasActiveBookings { active: 2 },
                "予約が入っている枠は取り下げられない（有効な予約 2 件）",
            ),
            (
                SchedulingError::SlotAlreadyStarted,
                "始まった枠は取り下げられない",
            ),
            (
                SchedulingError::BookingPeriodEndsBeforeItStarts,
                "to は from と同じ日か、それより後の日付にする",
            ),
            (
                SchedulingError::BookingPeriodTooLong { max_days: 31 },
                "from から to までは 31 日まで",
            ),
            (
                SchedulingError::CoachAlreadySuspended,
                "コーチの受付はすでに止めてある",
            ),
            (
                SchedulingError::CoachNotSuspended,
                "コーチの受付は止めていない",
            ),
            (
                SchedulingError::CoachNotAcceptingBookings,
                "このコーチは今、新しい予約を受け付けていない",
            ),
            (
                SchedulingError::CoachSuspensionReasonTooLong { max: 200 },
                "受付を止める理由は 200 文字まで",
            ),
            (
                SchedulingError::CoachLeaveStartsTooSoon,
                "お休みの始まりの日は明日以降にする",
            ),
            (
                SchedulingError::CoachLeaveOverlaps,
                "この期間に重なるお休みがもうある",
            ),
            (
                SchedulingError::CoachLeavePreviewOutdated,
                "期間の予約が確かめたあとに変わった（expected_booking_ids と今の予約が違う）",
            ),
            (
                SchedulingError::CoachLeaveNoteTooLong { max: 200 },
                "生徒への一言は 200 文字まで",
            ),
            (
                SchedulingError::SeriesWeeksOutOfRange { min: 2, max: 12 },
                "週数は 2〜12 の整数",
            ),
            (
                SchedulingError::SeriesSlotTooLong,
                "1 回の枠の長さは 7 日より短くする",
            ),
            (
                SchedulingError::ExcludedOccurrenceNotInSeries,
                "公開しない週に、並びに無い開始時刻がある",
            ),
            (
                SchedulingError::NothingToPublish,
                "公開する週がない（全部の週を外している）",
            ),
        ];
        // 変種を足したらここで止まる（上の一覧にも足す）
        for (error, _) in &all {
            match error {
                SchedulingError::SlotEndsBeforeItStarts
                | SchedulingError::SlotStartsInThePast
                | SchedulingError::SlotStartsTooFarAhead
                | SchedulingError::SlotOverlaps { .. }
                | SchedulingError::SlotOfAnotherCoach
                | SchedulingError::SlotNotOpen { .. }
                | SchedulingError::SlotCapacityOutOfRange { .. }
                | SchedulingError::SlotNotBooked { .. }
                | SchedulingError::SlotAlreadyBooked
                | SchedulingError::SlotSeatsOverCapacity { .. }
                | SchedulingError::SlotStatusMismatchesSeats { .. }
                | SchedulingError::SlotAlreadyBookedByStudent
                | SchedulingError::TrialAlreadyUsed
                | SchedulingError::LiveLessonNotEntitled
                | SchedulingError::BookingNotPending { .. }
                | SchedulingError::BookingAlreadyCancelled
                | SchedulingError::BookingOfAnotherStudent
                | SchedulingError::BookingOfAnotherSlot
                | SchedulingError::LiveLessonQuotaExceeded
                | SchedulingError::LessonMenuOfAnotherCoach
                | SchedulingError::LessonMenuNotPublished
                | SchedulingError::LessonMenuNotLive
                | SchedulingError::LessonMenuSportMismatch { .. }
                | SchedulingError::SlotLengthMismatchesLessonMenu { .. }
                | SchedulingError::SlotHasActiveBookings { .. }
                | SchedulingError::SlotAlreadyStarted
                | SchedulingError::BookingPeriodEndsBeforeItStarts
                | SchedulingError::BookingPeriodTooLong { .. }
                | SchedulingError::CoachAlreadySuspended
                | SchedulingError::CoachNotSuspended
                | SchedulingError::CoachNotAcceptingBookings
                | SchedulingError::CoachSuspensionReasonTooLong { .. }
                | SchedulingError::CoachLeaveStartsTooSoon
                | SchedulingError::CoachLeaveOverlaps
                | SchedulingError::CoachLeavePreviewOutdated
                | SchedulingError::CoachLeaveNoteTooLong { .. }
                | SchedulingError::SeriesWeeksOutOfRange { .. }
                | SchedulingError::SeriesSlotTooLong
                | SchedulingError::ExcludedOccurrenceNotInSeries
                | SchedulingError::NothingToPublish => {}
            }
        }
        all
    }

    /// `special` に挙げた変種はその状態・`code`・文言、それ以外の変種は `default` に写すことを確かめる。
    /// `default` の文言が `None` なら変種の文言（[`describe`]）。
    fn assert_maps(
        to_api_error: impl Fn(SchedulingError) -> ApiError,
        special: &[(SchedulingError, StatusCode, &str, &str)],
        default: (StatusCode, &str, Option<&str>),
    ) {
        for (error, message) in every_variant() {
            let expected = special
                .iter()
                .find(|(special, ..)| *special == error)
                .map(|(_, status, code, message)| (*status, *code, *message))
                .unwrap_or((default.0, default.1, default.2.unwrap_or(message)));
            let api_error = to_api_error(error.clone());
            assert_eq!(
                (api_error.status(), api_error.code(), api_error.message()),
                expected,
                "{error:?}"
            );
        }
    }

    const INTERNAL: (StatusCode, &str, Option<&str>) = (
        StatusCode::INTERNAL_SERVER_ERROR,
        "internal",
        Some("サーバー内部のエラー"),
    );

    const VALIDATION_FAILED: (StatusCode, &str, Option<&str>) =
        (StatusCode::UNPROCESSABLE_ENTITY, "validation_failed", None);

    #[test]
    fn maps_each_scheduling_error_to_validation_failed() {
        assert_maps(ApiError::from, &[], VALIDATION_FAILED);
    }

    #[test]
    fn maps_each_create_booking_error_to_a_status_and_code() {
        assert_maps(
            |error| ApiError::from(CreateBookingError::Invalid(error)),
            &[
                (
                    SchedulingError::SlotNotOpen {
                        status: SlotStatus::Closed,
                    },
                    StatusCode::NOT_FOUND,
                    "not_found",
                    "予約できるスロットがない",
                ),
                (
                    SchedulingError::SlotNotOpen {
                        status: SlotStatus::Booked,
                    },
                    StatusCode::CONFLICT,
                    "slot_already_booked",
                    "スロットが公開中でない（予約済み）",
                ),
                (
                    SchedulingError::SlotAlreadyBooked,
                    StatusCode::CONFLICT,
                    "slot_already_booked",
                    "スロットはすでに予約されている",
                ),
                (
                    SchedulingError::SlotAlreadyBookedByStudent,
                    StatusCode::CONFLICT,
                    "slot_already_booked",
                    "このスロットはすでに予約している",
                ),
                (
                    SchedulingError::TrialAlreadyUsed,
                    StatusCode::CONFLICT,
                    "trial_already_used",
                    "体験予約は初回の予約だけ",
                ),
                (
                    SchedulingError::LiveLessonNotEntitled,
                    StatusCode::FORBIDDEN,
                    "live_lesson_not_entitled",
                    "体験を使った後のビデオ通話の予約は月額契約の生徒だけ",
                ),
                (
                    SchedulingError::CoachNotAcceptingBookings,
                    StatusCode::CONFLICT,
                    "coach_not_accepting_bookings",
                    "このコーチは今、新しい予約を受け付けていない",
                ),
            ],
            VALIDATION_FAILED,
        );
        for (error, status, code, message) in [
            (
                CreateBookingError::SlotNotFound,
                StatusCode::NOT_FOUND,
                "not_found",
                "予約できるスロットがない",
            ),
            (
                CreateBookingError::Unavailable(Unavailable::new("db")),
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "サーバー内部のエラー",
            ),
        ] {
            let api_error = ApiError::from(error);
            assert_eq!(
                (api_error.status(), api_error.code(), api_error.message()),
                (status, code, message)
            );
        }
    }

    #[test]
    fn maps_each_confirm_booking_error_to_a_status_and_code() {
        assert_maps(
            |error| ApiError::from(ConfirmBookingError::Invalid(error)),
            &[
                (
                    SchedulingError::BookingOfAnotherStudent,
                    StatusCode::NOT_FOUND,
                    "not_found",
                    "予約がない",
                ),
                (
                    SchedulingError::BookingNotPending {
                        status: BookingStatus::Confirmed,
                    },
                    StatusCode::CONFLICT,
                    "invalid_booking_state",
                    "確定待ちの予約でない（確定済み）",
                ),
                (
                    SchedulingError::SlotNotOpen {
                        status: SlotStatus::Booked,
                    },
                    StatusCode::CONFLICT,
                    "invalid_booking_state",
                    "スロットが公開中でない（予約済み）",
                ),
                (
                    SchedulingError::SlotNotOpen {
                        status: SlotStatus::Closed,
                    },
                    StatusCode::CONFLICT,
                    "invalid_booking_state",
                    "スロットが公開中でない（終了）",
                ),
                (
                    SchedulingError::LiveLessonQuotaExceeded,
                    StatusCode::CONFLICT,
                    "live_lesson_quota_exceeded",
                    "今月のビデオ通話の枠を使い切っている",
                ),
            ],
            INTERNAL,
        );
        for (error, status, code, message) in [
            (
                ConfirmBookingError::BookingNotFound,
                StatusCode::NOT_FOUND,
                "not_found",
                "予約がない",
            ),
            (
                ConfirmBookingError::Unavailable(Unavailable::new("db")),
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "サーバー内部のエラー",
            ),
        ] {
            let api_error = ApiError::from(error);
            assert_eq!(
                (api_error.status(), api_error.code(), api_error.message()),
                (status, code, message)
            );
        }
    }

    #[test]
    fn maps_each_cancel_booking_error_to_a_status_and_code() {
        assert_maps(
            |error| ApiError::from(CancelBookingError::Invalid(error)),
            &[
                (
                    SchedulingError::BookingOfAnotherStudent,
                    StatusCode::NOT_FOUND,
                    "not_found",
                    "予約がない",
                ),
                (
                    SchedulingError::BookingAlreadyCancelled,
                    StatusCode::CONFLICT,
                    "invalid_booking_state",
                    "予約はキャンセル済み",
                ),
            ],
            INTERNAL,
        );
        for (error, status, code, message) in [
            (
                CancelBookingError::BookingNotFound,
                StatusCode::NOT_FOUND,
                "not_found",
                "予約がない",
            ),
            (
                CancelBookingError::Unavailable(Unavailable::new("db")),
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "サーバー内部のエラー",
            ),
        ] {
            let api_error = ApiError::from(error);
            assert_eq!(
                (api_error.status(), api_error.code(), api_error.message()),
                (status, code, message)
            );
        }
    }

    #[test]
    fn maps_each_publish_slot_error_to_a_status_and_code() {
        assert_maps(
            |error| ApiError::from(PublishSlotError::Invalid(error)),
            &[(
                SchedulingError::SlotOverlaps {
                    existing: SlotId::from_u128(1),
                },
                StatusCode::CONFLICT,
                "slot_overlaps",
                "同じコーチの枠（00000000-0000-0000-0000-000000000001）と期間が重なる",
            )],
            VALIDATION_FAILED,
        );
        for (error, status, code, message) in [
            (
                PublishSlotError::LessonMenuNotFound,
                StatusCode::UNPROCESSABLE_ENTITY,
                "validation_failed",
                "指定したレッスンメニューがない",
            ),
            (
                PublishSlotError::Unavailable(Unavailable::new("db")),
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "サーバー内部のエラー",
            ),
        ] {
            let api_error = ApiError::from(error);
            assert_eq!(
                (api_error.status(), api_error.code(), api_error.message()),
                (status, code, message)
            );
        }
    }

    #[test]
    fn maps_each_withdraw_slot_error_to_a_status_and_code() {
        assert_maps(
            |error| ApiError::from(WithdrawSlotError::Invalid(error)),
            &[
                (
                    SchedulingError::SlotOfAnotherCoach,
                    StatusCode::NOT_FOUND,
                    "not_found",
                    "スロットがない",
                ),
                (
                    SchedulingError::SlotHasActiveBookings { active: 2 },
                    StatusCode::CONFLICT,
                    "slot_has_active_booking",
                    "予約が入っている枠は取り下げられない（有効な予約 2 件）",
                ),
                (
                    SchedulingError::SlotAlreadyStarted,
                    StatusCode::CONFLICT,
                    "slot_already_started",
                    "始まった枠は取り下げられない",
                ),
                (
                    SchedulingError::SlotNotOpen {
                        status: SlotStatus::Closed,
                    },
                    StatusCode::CONFLICT,
                    "slot_already_closed",
                    "スロットが公開中でない（終了）",
                ),
            ],
            INTERNAL,
        );
        for (error, status, code, message) in [
            (
                WithdrawSlotError::SlotNotFound,
                StatusCode::NOT_FOUND,
                "not_found",
                "スロットがない",
            ),
            (
                WithdrawSlotError::Unavailable(Unavailable::new("db")),
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "サーバー内部のエラー",
            ),
        ] {
            let api_error = ApiError::from(error);
            assert_eq!(
                (api_error.status(), api_error.code(), api_error.message()),
                (status, code, message)
            );
        }
    }

    #[test]
    fn maps_each_list_bookings_error_to_a_status_and_code() {
        assert_maps(
            |error| ApiError::from(ListBookingsError::Invalid(error)),
            &[
                (
                    SchedulingError::BookingPeriodEndsBeforeItStarts,
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "validation_failed",
                    "to は from と同じ日か、それより後の日付にする",
                ),
                (
                    SchedulingError::BookingPeriodTooLong { max_days: 31 },
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "validation_failed",
                    "from から to までは 31 日まで",
                ),
            ],
            INTERNAL,
        );
        let api_error = ApiError::from(ListBookingsError::Unavailable(Unavailable::new("db")));
        assert_eq!(
            (api_error.status(), api_error.code(), api_error.message()),
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "サーバー内部のエラー"
            )
        );
    }

    #[test]
    fn maps_each_change_coach_acceptance_error_to_a_status_and_code() {
        assert_maps(
            |error| ApiError::from(ChangeCoachAcceptanceError::Invalid(error)),
            &[
                (
                    SchedulingError::CoachAlreadySuspended,
                    StatusCode::CONFLICT,
                    "coach_already_suspended",
                    "コーチの受付はすでに止めてある",
                ),
                (
                    SchedulingError::CoachNotSuspended,
                    StatusCode::CONFLICT,
                    "coach_not_suspended",
                    "コーチの受付は止めていない",
                ),
            ],
            INTERNAL,
        );
        for (error, status, code, message) in [
            (
                ChangeCoachAcceptanceError::CoachNotFound,
                StatusCode::NOT_FOUND,
                "not_found",
                "コーチがいない",
            ),
            (
                ChangeCoachAcceptanceError::Unavailable(Unavailable::new("db")),
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "サーバー内部のエラー",
            ),
        ] {
            let api_error = ApiError::from(error);
            assert_eq!(
                (api_error.status(), api_error.code(), api_error.message()),
                (status, code, message)
            );
        }
    }

    #[test]
    fn maps_each_coach_leave_error_to_a_status_and_code() {
        assert_maps(
            |error| ApiError::from(CoachLeaveError::Invalid(error)),
            &[
                (
                    SchedulingError::CoachLeaveOverlaps,
                    StatusCode::CONFLICT,
                    "coach_leave_overlaps",
                    "この期間に重なるお休みがもうある",
                ),
                (
                    SchedulingError::CoachLeavePreviewOutdated,
                    StatusCode::CONFLICT,
                    "leave_preview_outdated",
                    "期間の予約が確かめたあとに変わった（expected_booking_ids と今の予約が違う）",
                ),
                (
                    SchedulingError::CoachLeaveStartsTooSoon,
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "validation_failed",
                    "お休みの始まりの日は明日以降にする",
                ),
                (
                    SchedulingError::CoachLeaveNoteTooLong { max: 200 },
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "validation_failed",
                    "生徒への一言は 200 文字まで",
                ),
                (
                    SchedulingError::BookingPeriodEndsBeforeItStarts,
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "validation_failed",
                    "to は from と同じ日か、それより後の日付にする",
                ),
                (
                    SchedulingError::BookingPeriodTooLong { max_days: 31 },
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "validation_failed",
                    "from から to までは 31 日まで",
                ),
            ],
            INTERNAL,
        );
        let api_error = ApiError::from(CoachLeaveError::CoachNotFound);
        assert_eq!(
            (api_error.status(), api_error.code()),
            (StatusCode::NOT_FOUND, "not_found")
        );
    }
}
