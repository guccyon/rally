//! 生徒が見るコーチの休みの予告（student-app の `listCoachTimeOffNotices`。`GET /coaches/{coach_id}/time-off-notices`）。
//! 生徒だけが呼べる。ひとこと（message）はログに出さない。
//!
//! 404 の規則は `getCoachProfile` と同じ（コーチでない ID・ゴルフだけのコーチ・UUID でない `coach_id`）。判定は
//! ユースケース（`ListCoachTimeOffNoticesForStudent`）が `GetCoachProfile` を通して決めるので、ここで書き足さない。

use std::sync::Arc;

use application::{
    clock::Clock,
    identity::{AccountRepository, TokenVerifier, account_id_uuid},
    profile::CoachProfileRepository,
    scheduling::{
        CoachTimeOffNoticeRepository, ListCoachTimeOffNoticesForStudent, StudentCoachTimeOffError,
        coach_time_off_notice_id_uuid,
    },
};
use axum::{
    Json, Router,
    extract::{Path, State},
    routing::get,
};
use domain::{identity::Role, scheduling::CoachTimeOffNotice};
use serde::Serialize;

use crate::{
    auth::{AuthenticatedAccount, TokenVerification, require_role},
    coach_time_off_notices::notice_days,
    contract::date_time_to_contract,
    error::ApiError,
};

/// `/coaches/{coach_id}/time-off-notices` のハンドラーが使うユースケース。
pub struct StudentCoachTimeOffNoticesState<R, A, C> {
    pub list: ListCoachTimeOffNoticesForStudent<R, A, C>,
}

/// student-app の `CoachTimeOffNotice`（`created_at`・`updated_at` は載せない）。
#[derive(Serialize)]
pub struct StudentCoachTimeOffNoticeBody {
    notice_id: String,
    starts_on: String,
    ends_on: String,
    returns_on: String,
    starts_at: String,
    ends_at: String,
    message: Option<String>,
}

/// student-app の `CoachTimeOffNoticeList`。
#[derive(Serialize)]
pub struct StudentCoachTimeOffNoticeListBody {
    notices: Vec<StudentCoachTimeOffNoticeBody>,
}

fn notice_body(notice: &CoachTimeOffNotice) -> Result<StudentCoachTimeOffNoticeBody, ApiError> {
    let (starts_on, ends_on, returns_on) = notice_days(notice);
    Ok(StudentCoachTimeOffNoticeBody {
        notice_id: coach_time_off_notice_id_uuid::format(notice.id()),
        starts_on,
        ends_on,
        returns_on,
        starts_at: date_time_to_contract(notice.period().starts_at())?,
        ends_at: date_time_to_contract(notice.period().ends_at())?,
        message: notice.message().as_str().map(str::to_owned),
    })
}

/// `GET /coaches/{coach_id}/time-off-notices`。
pub async fn list_coach_time_off_notices<R, A, C>(
    State(state): State<Arc<StudentCoachTimeOffNoticesState<R, A, C>>>,
    _account: AuthenticatedAccount,
    Path(coach_id): Path<String>,
) -> Result<Json<StudentCoachTimeOffNoticeListBody>, ApiError>
where
    R: CoachTimeOffNoticeRepository,
    A: AccountRepository + CoachProfileRepository,
    C: Clock,
{
    // 契約の listCoachTimeOffNotices では、UUID でない ID はないものとして 404（getCoachProfile と同じ）
    let coach_id =
        account_id_uuid::parse(&coach_id).map_err(|_| ApiError::not_found("コーチがない"))?;
    let notices = state
        .list
        .execute(coach_id)
        .await
        .map_err(|error| match error {
            StudentCoachTimeOffError::NotFound => ApiError::not_found("コーチがない"),
            StudentCoachTimeOffError::Unavailable(error) => ApiError::internal(error),
        })?;
    Ok(Json(StudentCoachTimeOffNoticeListBody {
        notices: notices
            .iter()
            .map(notice_body)
            .collect::<Result<Vec<_>, _>>()?,
    }))
}

/// 生徒が見るコーチの休みの予告（student-app の `GET /coaches/{coach_id}/time-off-notices`）のルーター。生徒だけ。
pub fn student_coach_time_off_notices_router<R, A, C, T>(
    list: ListCoachTimeOffNoticesForStudent<R, A, C>,
    tokens: T,
) -> Router
where
    R: CoachTimeOffNoticeRepository + 'static,
    A: AccountRepository + CoachProfileRepository + 'static,
    C: Clock + 'static,
    T: TokenVerifier + 'static,
{
    let tokens: Arc<dyn TokenVerifier> = Arc::new(tokens);
    Router::new()
        .route(
            "/coaches/{coach_id}/time-off-notices",
            get(self::list_coach_time_off_notices::<R, A, C>),
        )
        .route_layer(require_role(&[Role::Student]))
        .with_state(Arc::new(StudentCoachTimeOffNoticesState { list }))
        .layer(TokenVerification::layer(tokens))
}
