//! 予約の「やりたいこと」の保存（student-app の `saveMyBookingLessonGoal`。`PUT /bookings/{booking_id}/lesson-goal`）。
//! 生徒だけが呼べ、書けるのは自分の予約だけ。本文はログにも誤りの文にも出さない。
//!
//! - UUID でない `booking_id`・無い予約・別の生徒の予約は同じ 404 `not_found`（予約の有無を明かさない）
//! - 本文が JSON として読めない・`body` が無い/文字列でない・空・300 文字超は 422 `validation_failed`
//! - キャンセル済みは 409 `invalid_booking_state`、開始時刻ちょうど以降は 409 `booking_already_started`

use std::sync::Arc;

use application::{
    clock::Clock,
    identity::TokenVerifier,
    scheduling::{
        BookingLessonGoalRepository, SaveBookingLessonGoalError, SaveMyBookingLessonGoal,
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
    scheduling::{
        BookingLessonGoal, BookingLessonGoalBody, BookingLessonGoalBodyError,
        BookingLessonGoalError,
    },
};
use serde::{Deserialize, Serialize};

use crate::{
    auth::{AuthenticatedAccount, TokenVerification, require_role},
    contract::date_time_to_contract,
    error::ApiError,
    scheduling_error::booking_not_found,
};

/// `/bookings/{booking_id}/lesson-goal` のハンドラーが使うユースケース。
pub struct MyBookingLessonGoalsState<R, C> {
    pub save: SaveMyBookingLessonGoal<R, C>,
}

/// student-app の `SaveBookingLessonGoalRequest`。
#[derive(Deserialize)]
pub struct SaveBookingLessonGoalRequest {
    body: String,
}

/// student-app・admin-web の `BookingLessonGoal`。
#[derive(Serialize)]
pub struct BookingLessonGoalResponse {
    body: String,
    updated_at: String,
}

/// 一覧の項目（`MyBooking.lesson_goal`・`CoachBooking.lesson_goal`）も同じ形で載せる。
pub(crate) fn lesson_goal_body(
    goal: &BookingLessonGoal,
) -> Result<BookingLessonGoalResponse, ApiError> {
    Ok(BookingLessonGoalResponse {
        body: goal.body().as_str().to_owned(),
        updated_at: date_time_to_contract(goal.updated_at())?,
    })
}

fn body_error(error: &BookingLessonGoalBodyError) -> ApiError {
    match error {
        BookingLessonGoalBodyError::Empty => {
            ApiError::validation_failed("body は空にできない（前後の空白を除く）")
        }
        BookingLessonGoalBodyError::TooLong { max } => {
            ApiError::validation_failed(format!("body は {max} 文字まで"))
        }
    }
}

/// `PUT /bookings/{booking_id}/lesson-goal`。
pub async fn save_my_booking_lesson_goal<R, C>(
    State(state): State<Arc<MyBookingLessonGoalsState<R, C>>>,
    account: AuthenticatedAccount,
    Path(booking_id): Path<String>,
    request: Result<Json<SaveBookingLessonGoalRequest>, JsonRejection>,
) -> Result<Json<BookingLessonGoalResponse>, ApiError>
where
    R: BookingLessonGoalRepository,
    C: Clock,
{
    // UUID でない ID はないものとして扱う（本文より先に確かめる）
    let booking_id = booking_id_uuid::parse(&booking_id).map_err(|_| booking_not_found())?;
    // 拒否の文は本文を含まない（serde の型・欠けの説明だけ）
    let Json(request) =
        request.map_err(|rejection| ApiError::validation_failed(rejection.body_text()))?;
    let body = BookingLessonGoalBody::parse(&request.body).map_err(|e| body_error(&e))?;
    let goal = state
        .save
        .execute(account.account_id(), booking_id, body)
        .await
        .map_err(|error| match error {
            SaveBookingLessonGoalError::BookingNotFound
            | SaveBookingLessonGoalError::Rejected(BookingLessonGoalError::NotOwnBooking) => {
                booking_not_found()
            }
            SaveBookingLessonGoalError::Rejected(BookingLessonGoalError::BookingCancelled) => {
                ApiError::conflict("invalid_booking_state", "キャンセル済みの予約には書けない")
            }
            SaveBookingLessonGoalError::Rejected(BookingLessonGoalError::LessonStarted) => {
                ApiError::conflict("booking_already_started", "レッスンはもう始まっている")
            }
            SaveBookingLessonGoalError::Unavailable(error) => ApiError::internal(error),
        })?;
    Ok(Json(lesson_goal_body(&goal)?))
}

/// 「やりたいこと」の保存のルーター。生徒だけ（それ以外の役割は 403）。
pub fn my_booking_lesson_goals_router<R, C, T>(
    save: SaveMyBookingLessonGoal<R, C>,
    tokens: T,
) -> Router
where
    R: BookingLessonGoalRepository + 'static,
    C: Clock + 'static,
    T: TokenVerifier + 'static,
{
    let tokens: Arc<dyn TokenVerifier> = Arc::new(tokens);
    Router::new()
        .route(
            "/bookings/{booking_id}/lesson-goal",
            put(self::save_my_booking_lesson_goal::<R, C>),
        )
        .route_layer(require_role(&[Role::Student]))
        .with_state(Arc::new(MyBookingLessonGoalsState { save }))
        .layer(TokenVerification::layer(tokens))
}
