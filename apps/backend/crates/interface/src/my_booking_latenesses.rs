//! 生徒の「遅れの知らせ」の保存・取り消し（student-app の `notifyMyBookingLateness`・`withdrawMyBookingLateness`。
//! `PUT`・`DELETE /bookings/{booking_id}/lateness`）。生徒だけが呼べ、知らせられるのは自分の確定した予約だけ。
//!
//! - UUID でない `booking_id`・無い予約・別の生徒の予約は同じ 404 `not_found`（予約の有無を明かさない）
//! - 本文が JSON として読めない・`minutes` が無い/整数でない・5 つ（5・10・15・20・30）以外は 422 `validation_failed`
//! - 確定した予約でない（確定待ち・キャンセル済み）は 409 `invalid_booking_state`、開始時刻ちょうど以降は 409
//!   `booking_already_started`、開始の 2 時間前より前は 409 `lateness_not_yet_notifiable`
//! - `DELETE` は冪等（知らせが無くても 204）

use std::sync::Arc;

use application::{
    clock::Clock,
    identity::TokenVerifier,
    scheduling::{
        BookingLatenessRepository, ChangeBookingLatenessError, NotifyMyBookingLateness,
        WithdrawMyBookingLateness, booking_id_uuid,
    },
};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::StatusCode,
    routing::put,
};
use domain::{
    identity::Role,
    scheduling::{BookingLateness, BookingLatenessError, LatenessMinutes},
};
use serde::{Deserialize, Serialize};

use crate::{
    auth::{AuthenticatedAccount, TokenVerification, require_role},
    contract::date_time_to_contract,
    error::ApiError,
    scheduling_error::booking_not_found,
};

/// `/bookings/{booking_id}/lateness` のハンドラーが使うユースケース。
pub struct MyBookingLatenessesState<R, C> {
    pub notify: NotifyMyBookingLateness<R, C>,
    pub withdraw: WithdrawMyBookingLateness<R, C>,
}

/// student-app の `NotifyBookingLatenessRequest`。
#[derive(Deserialize)]
pub struct NotifyBookingLatenessRequest {
    minutes: u32,
}

/// student-app・admin-web の `BookingLateness`。
#[derive(Serialize)]
pub struct BookingLatenessResponse {
    minutes: u32,
    notified_at: String,
}

/// 一覧の項目（`MyBooking.lateness`・`CoachBooking.lateness`）も同じ形で載せる。
pub(crate) fn lateness_body(
    lateness: &BookingLateness,
) -> Result<BookingLatenessResponse, ApiError> {
    Ok(BookingLatenessResponse {
        minutes: lateness.minutes().get(),
        notified_at: date_time_to_contract(lateness.notified_at())?,
    })
}

fn map_error(error: ChangeBookingLatenessError) -> ApiError {
    match error {
        ChangeBookingLatenessError::BookingNotFound
        | ChangeBookingLatenessError::Rejected(BookingLatenessError::NotOwner) => {
            booking_not_found()
        }
        ChangeBookingLatenessError::Rejected(BookingLatenessError::InvalidBookingState) => {
            ApiError::conflict(
                "invalid_booking_state",
                "確定した予約でないので、遅れを知らせられない",
            )
        }
        ChangeBookingLatenessError::Rejected(BookingLatenessError::AlreadyStarted) => {
            ApiError::conflict("booking_already_started", "レッスンはもう始まっている")
        }
        ChangeBookingLatenessError::Rejected(BookingLatenessError::NotYetNotifiable) => {
            ApiError::conflict(
                "lateness_not_yet_notifiable",
                "遅れを知らせられるのは開始の 2 時間前から",
            )
        }
        ChangeBookingLatenessError::Unavailable(error) => ApiError::internal(error),
    }
}

/// `PUT /bookings/{booking_id}/lateness`。
pub async fn notify_my_booking_lateness<R, C>(
    State(state): State<Arc<MyBookingLatenessesState<R, C>>>,
    account: AuthenticatedAccount,
    Path(booking_id): Path<String>,
    request: Result<Json<NotifyBookingLatenessRequest>, JsonRejection>,
) -> Result<Json<BookingLatenessResponse>, ApiError>
where
    R: BookingLatenessRepository,
    C: Clock,
{
    // UUID でない ID はないものとして扱う（本文より先に確かめる）
    let booking_id = booking_id_uuid::parse(&booking_id).map_err(|_| booking_not_found())?;
    let Json(request) =
        request.map_err(|rejection| ApiError::validation_failed(rejection.body_text()))?;
    let minutes = LatenessMinutes::new(request.minutes)
        .map_err(|_| ApiError::validation_failed("minutes は 5・10・15・20・30 のどれか"))?;
    let lateness = state
        .notify
        .execute(account.account_id(), booking_id, minutes)
        .await
        .map_err(map_error)?;
    Ok(Json(lateness_body(&lateness)?))
}

/// `DELETE /bookings/{booking_id}/lateness`。
pub async fn withdraw_my_booking_lateness<R, C>(
    State(state): State<Arc<MyBookingLatenessesState<R, C>>>,
    account: AuthenticatedAccount,
    Path(booking_id): Path<String>,
) -> Result<StatusCode, ApiError>
where
    R: BookingLatenessRepository,
    C: Clock,
{
    let booking_id = booking_id_uuid::parse(&booking_id).map_err(|_| booking_not_found())?;
    state
        .withdraw
        .execute(account.account_id(), booking_id)
        .await
        .map_err(map_error)?;
    Ok(StatusCode::NO_CONTENT)
}

/// 「遅れの知らせ」の保存・取り消しのルーター。生徒だけ（それ以外の役割は 403）。
pub fn my_booking_latenesses_router<R, C, T>(
    notify: NotifyMyBookingLateness<R, C>,
    withdraw: WithdrawMyBookingLateness<R, C>,
    tokens: T,
) -> Router
where
    R: BookingLatenessRepository + 'static,
    C: Clock + 'static,
    T: TokenVerifier + 'static,
{
    let tokens: Arc<dyn TokenVerifier> = Arc::new(tokens);
    Router::new()
        .route(
            "/bookings/{booking_id}/lateness",
            put(self::notify_my_booking_lateness::<R, C>)
                .delete(self::withdraw_my_booking_lateness::<R, C>),
        )
        .route_layer(require_role(&[Role::Student]))
        .with_state(Arc::new(MyBookingLatenessesState { notify, withdraw }))
        .layer(TokenVerification::layer(tokens))
}
