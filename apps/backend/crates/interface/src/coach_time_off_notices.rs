//! コーチの休みの予告（admin-web の `listMyCoachTimeOffNotices`・`createMyCoachTimeOffNotice`・`updateMyCoachTimeOffNotice`・
//! `withdrawMyCoachTimeOffNotice`。コーチだけ）。予告は持ち主のコーチ本人だけが読み書きできる。ひとこと（message）はログにも
//! 誤りの文にも出さない。HTTP の状態と `code` の対応は [`coach_time_off_notice_error`](crate::coach_time_off_notice_error)。
//!
//! - 直す（`PUT`）の断る順: UUID でない `notice_id` は 404（本文より先）→ 本文・日付の形・ひとことの長さは 422 → 無い・ほかの
//!   コーチのは 404 → 終わった・お休み中の範囲外・日付の理由・重なり（ユースケースが決める）
//! - 取り消す（`DELETE`）は、無い・ほかのコーチの・UUID でない ID も 204（何度でも同じ）。終わった予告だけ 409

use std::sync::Arc;

use application::{
    clock::Clock,
    identity::TokenVerifier,
    scheduling::{
        CoachTimeOffNoticeOverview, CoachTimeOffNoticeRepository, CreateMyCoachTimeOffNotice,
        ListMyCoachTimeOffNotices, SaveCoachTimeOffNoticeCommand, UpdateMyCoachTimeOffNotice,
        WithdrawMyCoachTimeOffNotice, calendar_day, coach_time_off_notice_id_uuid,
    },
};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::StatusCode,
    routing::{get, put},
};
use domain::{
    identity::Role,
    scheduling::{CoachTimeOffMessage, CoachTimeOffNotice},
};
use serde::{Deserialize, Serialize};

use crate::{
    auth::{AuthenticatedAccount, TokenVerification, require_role},
    contract::{date_from_contract, date_time_to_contract, date_to_contract},
    error::ApiError,
};

/// `/coaches/me/time-off-notices` のハンドラーが使うユースケース。
pub struct CoachTimeOffNoticesState<R, C> {
    pub list: ListMyCoachTimeOffNotices<R, C>,
    pub create: CreateMyCoachTimeOffNotice<R, C>,
    pub update: UpdateMyCoachTimeOffNotice<R, C>,
    pub withdraw: WithdrawMyCoachTimeOffNotice<R, C>,
}

type Shared<R, C> = Arc<CoachTimeOffNoticesState<R, C>>;

/// admin-web の `CoachTimeOffNotice`。
#[derive(Serialize)]
pub struct CoachTimeOffNoticeBody {
    notice_id: String,
    starts_on: String,
    ends_on: String,
    returns_on: String,
    starts_at: String,
    ends_at: String,
    message: Option<String>,
    created_at: String,
    updated_at: String,
}

/// admin-web の `CoachTimeOffNoticeList`。
#[derive(Serialize)]
pub struct CoachTimeOffNoticeListBody {
    notices: Vec<CoachTimeOffNoticeBody>,
    earliest_starts_on: String,
    latest_starts_on: String,
    max_days: u16,
    max_message_length: usize,
}

/// admin-web の `SaveCoachTimeOffNoticeRequest`。日付は `YYYY-MM-DD`。
#[derive(Deserialize)]
pub struct SaveCoachTimeOffNoticeRequest {
    starts_on: String,
    ends_on: String,
    message: Option<String>,
}

/// 日付の 3 つ組（始まりの日・終わりの日・戻る日。日本時間）。生徒の読み取りの応答も同じ出し方にする。
pub(crate) fn notice_days(notice: &CoachTimeOffNotice) -> (String, String, String) {
    let (starts_on, ends_on) = calendar_day::dates_of(notice.period());
    let returns_on = ends_on.next_day().unwrap_or(ends_on);
    (
        date_to_contract(starts_on),
        date_to_contract(ends_on),
        date_to_contract(returns_on),
    )
}

fn notice_body(notice: &CoachTimeOffNotice) -> Result<CoachTimeOffNoticeBody, ApiError> {
    let (starts_on, ends_on, returns_on) = notice_days(notice);
    Ok(CoachTimeOffNoticeBody {
        notice_id: coach_time_off_notice_id_uuid::format(notice.id()),
        starts_on,
        ends_on,
        returns_on,
        starts_at: date_time_to_contract(notice.period().starts_at())?,
        ends_at: date_time_to_contract(notice.period().ends_at())?,
        message: notice.message().as_str().map(str::to_owned),
        created_at: date_time_to_contract(notice.created_at())?,
        updated_at: date_time_to_contract(notice.updated_at())?,
    })
}

fn list_body(
    overview: &CoachTimeOffNoticeOverview,
) -> Result<CoachTimeOffNoticeListBody, ApiError> {
    Ok(CoachTimeOffNoticeListBody {
        notices: overview
            .notices
            .iter()
            .map(notice_body)
            .collect::<Result<Vec<_>, _>>()?,
        earliest_starts_on: date_to_contract(overview.earliest_starts_on),
        latest_starts_on: date_to_contract(overview.latest_starts_on),
        max_days: overview.max_days,
        max_message_length: overview.max_message_length,
    })
}

/// 本文を境界で読む。形・日付の形・ひとことの長さの誤りはここで 422（無い・ほかのコーチの予告の 404 より先）。
fn command(
    request: Result<Json<SaveCoachTimeOffNoticeRequest>, JsonRejection>,
) -> Result<SaveCoachTimeOffNoticeCommand, ApiError> {
    // 拒否の文は本文を含まない（serde の型・欠けの説明だけ）
    let Json(request) =
        request.map_err(|rejection| ApiError::validation_failed(rejection.body_text()))?;
    let starts_on = date_from_contract("starts_on", &request.starts_on)?;
    let ends_on = date_from_contract("ends_on", &request.ends_on)?;
    // ひとこと（100 字まで）の長さだけを先に確かめる。中身は応答にもログにも出さない
    CoachTimeOffMessage::parse(request.message.clone()).map_err(ApiError::from)?;
    Ok(SaveCoachTimeOffNoticeCommand {
        starts_on,
        ends_on,
        message: request.message,
    })
}

/// `GET /coaches/me/time-off-notices`。
pub async fn list_my_coach_time_off_notices<R, C>(
    State(state): State<Shared<R, C>>,
    account: AuthenticatedAccount,
) -> Result<Json<CoachTimeOffNoticeListBody>, ApiError>
where
    R: CoachTimeOffNoticeRepository,
    C: Clock,
{
    let overview = state
        .list
        .execute(account.account_id())
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(list_body(&overview)?))
}

/// `POST /coaches/me/time-off-notices`。
pub async fn create_my_coach_time_off_notice<R, C>(
    State(state): State<Shared<R, C>>,
    account: AuthenticatedAccount,
    request: Result<Json<SaveCoachTimeOffNoticeRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<CoachTimeOffNoticeBody>), ApiError>
where
    R: CoachTimeOffNoticeRepository,
    C: Clock,
{
    let command = command(request)?;
    let notice = state
        .create
        .execute(account.account_id(), command)
        .await
        .map_err(ApiError::from)?;
    Ok((StatusCode::CREATED, Json(notice_body(&notice)?)))
}

/// `PUT /coaches/me/time-off-notices/{notice_id}`。
pub async fn update_my_coach_time_off_notice<R, C>(
    State(state): State<Shared<R, C>>,
    account: AuthenticatedAccount,
    Path(notice_id): Path<String>,
    request: Result<Json<SaveCoachTimeOffNoticeRequest>, JsonRejection>,
) -> Result<Json<CoachTimeOffNoticeBody>, ApiError>
where
    R: CoachTimeOffNoticeRepository,
    C: Clock,
{
    // UUID でない ID はないものとして扱う（本文より先に確かめる）
    let notice_id = coach_time_off_notice_id_uuid::parse(&notice_id)
        .map_err(|_| ApiError::not_found("休みの予告がない"))?;
    let command = command(request)?;
    let notice = state
        .update
        .execute(account.account_id(), notice_id, command)
        .await
        .map_err(ApiError::from)?;
    Ok(Json(notice_body(&notice)?))
}

/// `DELETE /coaches/me/time-off-notices/{notice_id}`。
pub async fn withdraw_my_coach_time_off_notice<R, C>(
    State(state): State<Shared<R, C>>,
    account: AuthenticatedAccount,
    Path(notice_id): Path<String>,
) -> Result<StatusCode, ApiError>
where
    R: CoachTimeOffNoticeRepository,
    C: Clock,
{
    // UUID でない ID は、何も消さずに 204（ないものを取り消したときと同じ）
    let Ok(notice_id) = coach_time_off_notice_id_uuid::parse(&notice_id) else {
        return Ok(StatusCode::NO_CONTENT);
    };
    state
        .withdraw
        .execute(account.account_id(), notice_id)
        .await
        .map_err(ApiError::from)?;
    Ok(StatusCode::NO_CONTENT)
}

/// コーチの休みの予告 4 操作のルーター。コーチだけ（本部・生徒は 403）。
pub fn coach_time_off_notices_router<R, C, T>(
    list: ListMyCoachTimeOffNotices<R, C>,
    create: CreateMyCoachTimeOffNotice<R, C>,
    update: UpdateMyCoachTimeOffNotice<R, C>,
    withdraw: WithdrawMyCoachTimeOffNotice<R, C>,
    tokens: T,
) -> Router
where
    R: CoachTimeOffNoticeRepository + 'static,
    C: Clock + 'static,
    T: TokenVerifier + 'static,
{
    let tokens: Arc<dyn TokenVerifier> = Arc::new(tokens);
    Router::new()
        .route(
            "/coaches/me/time-off-notices",
            get(self::list_my_coach_time_off_notices::<R, C>)
                .post(self::create_my_coach_time_off_notice::<R, C>),
        )
        .route(
            "/coaches/me/time-off-notices/{notice_id}",
            put(self::update_my_coach_time_off_notice::<R, C>)
                .delete(self::withdraw_my_coach_time_off_notice::<R, C>),
        )
        .route_layer(require_role(&[Role::Coach]))
        .with_state(Arc::new(CoachTimeOffNoticesState {
            list,
            create,
            update,
            withdraw,
        }))
        .layer(TokenVerification::layer(tokens))
}
