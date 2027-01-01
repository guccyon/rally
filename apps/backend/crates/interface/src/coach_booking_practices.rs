//! コーチの「次までの練習」の保存（admin-web の `saveMyCoachBookingPractice`。`PUT /coaches/me/bookings/{booking_id}/practice`）。
//! コーチだけが呼べ、残せるのは自分のスロットへの予約だけ。本文はログにも誤りの文にも出さない。
//!
//! - UUID でない `booking_id`・無い予約・ほかのコーチの予約は同じ 404 `not_found`（予約の有無を明かさない）
//! - 本文が JSON として読めない・`body` が無い/文字列でない・空・300 文字超は 422 `validation_failed`（予約を読む前に見る）
//! - キャンセル済みは 409 `invalid_booking_state`、開始時刻より前は 409 `slot_not_started`

use std::sync::Arc;

use application::{
    clock::Clock,
    identity::TokenVerifier,
    scheduling::{
        BookingPracticeRepository, SaveBookingPracticeError, SaveMyCoachBookingPractice,
        booking_id_uuid,
    },
};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    routing::put,
};
use domain::{
    identity::Role,
    scheduling::{BookingPracticeBody, BookingPracticeBodyError, BookingPracticeError},
};
use serde::Deserialize;

use crate::{
    auth::{AuthenticatedAccount, TokenVerification, require_role},
    error::ApiError,
    my_booking_practices::{BookingPracticeResponse, practice_body},
    scheduling_error::booking_not_found,
};

/// `/coaches/me/bookings/{booking_id}/practice` のハンドラーが使うユースケース。
pub struct CoachBookingPracticesState<R, C> {
    pub save: SaveMyCoachBookingPractice<R, C>,
}

/// admin-web の `SaveBookingPracticeRequest`。
#[derive(Deserialize)]
pub struct SaveBookingPracticeRequest {
    body: String,
}

fn body_error(error: &BookingPracticeBodyError) -> ApiError {
    match error {
        BookingPracticeBodyError::Empty => {
            ApiError::validation_failed("body は空にできない（前後の空白を除く）")
        }
        BookingPracticeBodyError::TooLong { max } => {
            ApiError::validation_failed(format!("body は {max} 文字まで"))
        }
    }
}

/// `PUT /coaches/me/bookings/{booking_id}/practice`。
pub async fn save_my_coach_booking_practice<R, C>(
    State(state): State<Arc<CoachBookingPracticesState<R, C>>>,
    account: AuthenticatedAccount,
    Path(booking_id): Path<String>,
    request: Result<Json<SaveBookingPracticeRequest>, JsonRejection>,
) -> Result<Json<BookingPracticeResponse>, ApiError>
where
    R: BookingPracticeRepository,
    C: Clock,
{
    // UUID でない ID はないものとして扱う（本文より先に確かめる）
    let booking_id = booking_id_uuid::parse(&booking_id).map_err(|_| booking_not_found())?;
    // 拒否の文は本文を含まない（serde の型・欠けの説明だけ）
    let Json(request) =
        request.map_err(|rejection| ApiError::validation_failed(rejection.body_text()))?;
    let body = BookingPracticeBody::parse(&request.body).map_err(|e| body_error(&e))?;
    let practice = state
        .save
        .execute(account.account_id(), booking_id, body)
        .await
        .map_err(|error| match error {
            SaveBookingPracticeError::BookingNotFound
            | SaveBookingPracticeError::Rejected(
                BookingPracticeError::NotOwnSlot | BookingPracticeError::NotOwnBooking,
            ) => booking_not_found(),
            SaveBookingPracticeError::Rejected(BookingPracticeError::BookingCancelled) => {
                ApiError::conflict("invalid_booking_state", "キャンセル済みの予約には残せない")
            }
            SaveBookingPracticeError::Rejected(BookingPracticeError::NotStarted) => {
                ApiError::conflict("slot_not_started", "レッスンはまだ始まっていない")
            }
            SaveBookingPracticeError::Unavailable(error) => ApiError::internal(error),
        })?;
    Ok(Json(practice_body(&practice)?))
}

/// 「次までの練習」の保存のルーター。コーチだけ（それ以外の役割は 403）。
pub fn coach_booking_practices_router<R, C, T>(
    save: SaveMyCoachBookingPractice<R, C>,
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
            "/coaches/me/bookings/{booking_id}/practice",
            put(self::save_my_coach_booking_practice::<R, C>),
        )
        .route_layer(require_role(&[Role::Coach]))
        .with_state(Arc::new(CoachBookingPracticesState { save }))
        .layer(TokenVerification::layer(tokens))
}
