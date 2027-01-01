//! 生徒の「次までの練習」の「やった」の記録・取り消し（student-app の `markMyBookingPracticeDone`・`unmarkMyBookingPracticeDone`。
//! `PUT`・`DELETE /bookings/{booking_id}/practice/done`）。生徒だけが呼べ、宛先は練習が付いた予約の ID。どちらも冪等で、本文に触れない。
//!
//! - UUID でない `booking_id`・無い予約・別の生徒の予約は同じ 404 `not_found`（予約の有無を明かさない）
//! - キャンセル済みは 409 `invalid_booking_state`
//! - 自分の予約に練習が無いときは 404 `not_found`（最後に見る）

use std::{sync::Arc, time::SystemTime};

use application::{
    clock::Clock,
    identity::TokenVerifier,
    scheduling::{
        BookingPracticeRepository, MarkBookingPracticeError, MarkMyBookingPracticeDone,
        booking_id_uuid,
    },
};
use axum::{
    Json, Router,
    extract::{Path, State},
    routing::put,
};
use domain::{
    identity::Role,
    scheduling::{BookingId, BookingPractice, BookingPracticeError},
};
use serde::Serialize;

use crate::{
    auth::{AuthenticatedAccount, TokenVerification, require_role},
    contract::date_time_to_contract,
    error::ApiError,
    scheduling_error::booking_not_found,
};

/// `/bookings/{booking_id}/practice/done` のハンドラーが使うユースケース。
pub struct MyBookingPracticesState<R, C> {
    pub mark: MarkMyBookingPracticeDone<R, C>,
}

/// student-app・admin-web の `BookingPractice`。
#[derive(Serialize)]
pub struct BookingPracticeResponse {
    body: String,
    updated_at: String,
    done_at: Option<String>,
}

/// 一覧の項目（`MyBooking.practice`・`CoachBooking.practice`・`previous_practice.practice`）も同じ形で載せる。
pub(crate) fn practice_body(
    practice: &BookingPractice,
) -> Result<BookingPracticeResponse, ApiError> {
    Ok(BookingPracticeResponse {
        body: practice.body().as_str().to_owned(),
        updated_at: date_time_to_contract(practice.updated_at())?,
        done_at: practice.done_at().map(date_time_to_contract).transpose()?,
    })
}

/// student-app・admin-web の `PreviousBookingPractice`（「次の回」の予約に載せる前回の回の練習）。
#[derive(Serialize)]
pub struct PreviousBookingPracticeResponse {
    booking_id: String,
    starts_at: String,
    practice: BookingPracticeResponse,
}

/// 一覧の `previous_practice`。`starts_at` は前回の回の開始時刻。
pub(crate) fn previous_practice_body(
    booking_id: BookingId,
    starts_at: SystemTime,
    practice: &BookingPractice,
) -> Result<PreviousBookingPracticeResponse, ApiError> {
    Ok(PreviousBookingPracticeResponse {
        booking_id: booking_id_uuid::format(booking_id),
        starts_at: date_time_to_contract(starts_at)?,
        practice: practice_body(practice)?,
    })
}

fn map_error(error: MarkBookingPracticeError) -> ApiError {
    match error {
        MarkBookingPracticeError::BookingNotFound
        | MarkBookingPracticeError::PracticeNotFound
        | MarkBookingPracticeError::Rejected(
            BookingPracticeError::NotOwnBooking | BookingPracticeError::NotOwnSlot,
        ) => booking_not_found(),
        MarkBookingPracticeError::Rejected(BookingPracticeError::BookingCancelled) => {
            ApiError::conflict(
                "invalid_booking_state",
                "キャンセル済みの予約には記録できない",
            )
        }
        MarkBookingPracticeError::Rejected(BookingPracticeError::NotStarted) => {
            ApiError::conflict("slot_not_started", "レッスンはまだ始まっていない")
        }
        MarkBookingPracticeError::Unavailable(error) => ApiError::internal(error),
    }
}

async fn change<R, C>(
    state: &MyBookingPracticesState<R, C>,
    account: &AuthenticatedAccount,
    booking_id: &str,
    done: bool,
) -> Result<Json<BookingPracticeResponse>, ApiError>
where
    R: BookingPracticeRepository,
    C: Clock,
{
    let booking_id = booking_id_uuid::parse(booking_id).map_err(|_| booking_not_found())?;
    let practice = state
        .mark
        .execute(account.account_id(), booking_id, done)
        .await
        .map_err(map_error)?;
    Ok(Json(practice_body(&practice)?))
}

/// `PUT /bookings/{booking_id}/practice/done`。
pub async fn mark_my_booking_practice_done<R, C>(
    State(state): State<Arc<MyBookingPracticesState<R, C>>>,
    account: AuthenticatedAccount,
    Path(booking_id): Path<String>,
) -> Result<Json<BookingPracticeResponse>, ApiError>
where
    R: BookingPracticeRepository,
    C: Clock,
{
    change(&state, &account, &booking_id, true).await
}

/// `DELETE /bookings/{booking_id}/practice/done`。
pub async fn unmark_my_booking_practice_done<R, C>(
    State(state): State<Arc<MyBookingPracticesState<R, C>>>,
    account: AuthenticatedAccount,
    Path(booking_id): Path<String>,
) -> Result<Json<BookingPracticeResponse>, ApiError>
where
    R: BookingPracticeRepository,
    C: Clock,
{
    change(&state, &account, &booking_id, false).await
}

/// 「やった」の記録・取り消しのルーター。生徒だけ（それ以外の役割は 403）。
pub fn my_booking_practices_router<R, C, T>(
    mark: MarkMyBookingPracticeDone<R, C>,
    tokens: T,
) -> Router
where
    R: BookingPracticeRepository + 'static,
    C: Clock + 'static,
    T: TokenVerifier + 'static,
{
    let tokens: Arc<dyn TokenVerifier> = Arc::new(tokens);
    Router::new()
        .route(
            "/bookings/{booking_id}/practice/done",
            put(self::mark_my_booking_practice_done::<R, C>)
                .delete(self::unmark_my_booking_practice_done::<R, C>),
        )
        .route_layer(require_role(&[Role::Student]))
        .with_state(Arc::new(MyBookingPracticesState { mark }))
        .layer(TokenVerification::layer(tokens))
}
