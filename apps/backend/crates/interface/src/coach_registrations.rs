//! `POST /coaches`（admin-web の `registerCoach`）。本部がコーチのアカウントを登録する。コーチ（と生徒）は 403。
//! 一覧の `GET /coaches`（本部と生徒）とはパスが同じでも役割の範囲が違うので、ルーターを分ける。

use std::{collections::BTreeSet, sync::Arc};

use application::{
    analytics::AnalyticsSink,
    clock::Clock,
    identity::{
        AccountRepository, RegisterAccount, RegisterAccountCommand, RegisterAccountError,
        TokenVerifier, account_id_uuid,
    },
};
use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
    routing::post,
};
use domain::{identity::Role, scheduling::CoachAcceptanceStatus};
use serde::Deserialize;

use crate::{
    auth::{TokenVerification, require_role},
    coaches::CoachBody,
    contract::{admin_web_sport, coach_acceptance_status_to_contract},
    error::ApiError,
};

/// OpenAPI の `RegisterCoachRequest`。値の検証は domain で行う。
#[derive(Deserialize)]
pub struct RegisterCoachRequest {
    email: String,
    display_name: String,
    sports: Vec<String>,
}

/// `POST /coaches`。登録したコーチは受付中で、直近のレッスンは 0。スポーツの重複は 422（domain は黙ってまとめるため、
/// ここで断る）。
pub async fn register_coach<R, A, C>(
    State(register_account): State<Arc<RegisterAccount<R, A, C>>>,
    request: Result<Json<RegisterCoachRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<CoachBody>), ApiError>
where
    R: AccountRepository,
    A: AnalyticsSink,
    C: Clock,
{
    let Json(request) =
        request.map_err(|rejection| ApiError::validation_failed(rejection.body_text()))?;
    let sports = request
        .sports
        .iter()
        .map(|sport| admin_web_sport(sport))
        .collect::<Result<Vec<_>, _>>()?;
    if sports.iter().collect::<BTreeSet<_>>().len() != sports.len() {
        return Err(ApiError::validation_failed(
            "sports に同じスポーツが重複している",
        ));
    }

    let account = register_account
        .execute(RegisterAccountCommand {
            email: request.email,
            display_name: request.display_name,
            role: Role::Coach,
            sports,
        })
        .await
        .map_err(|error| match error {
            RegisterAccountError::Invalid(error) => ApiError::from(error),
            RegisterAccountError::EmailAlreadyRegistered => ApiError::conflict(
                "email_already_registered",
                "このメールアドレスはすでに登録されている",
            ),
            RegisterAccountError::Unavailable(error) => ApiError::internal(error),
        })?;

    Ok((
        StatusCode::CREATED,
        Json(CoachBody {
            coach_id: account_id_uuid::format(account.id()),
            display_name: account.display_name().as_str().to_string(),
            acceptance_status: coach_acceptance_status_to_contract(
                CoachAcceptanceStatus::Accepting,
            ),
            recent_lesson_count: 0,
        }),
    ))
}

/// コーチの登録（`POST /coaches`）のルーター。本部だけが呼べる（`require_role`。コーチ・生徒は 403）。組み立て用の
/// クレートは他の機能のルーターと `merge` する（同じ検証器を渡す）。
pub fn coach_registrations_router<R, A, C, T>(
    register_account: RegisterAccount<R, A, C>,
    tokens: T,
) -> Router
where
    R: AccountRepository + 'static,
    A: AnalyticsSink + 'static,
    C: Clock + 'static,
    T: TokenVerifier + 'static,
{
    let tokens: Arc<dyn TokenVerifier> = Arc::new(tokens);
    Router::new()
        .route("/coaches", post(self::register_coach::<R, A, C>))
        .route_layer(require_role(&[Role::Headquarters]))
        .with_state(Arc::new(register_account))
        .layer(TokenVerification::layer(tokens))
}
