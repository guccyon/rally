//! コーチの定型文（admin-web の `listMyReplyPhrases`・`createMyReplyPhrase`・`updateMyReplyPhrase`・
//! `deleteMyReplyPhrase`。コーチだけ）。定型文は持ち主のコーチ本人だけが読み書きできる。本文（body）と題（title）は
//! ログにも誤りの文にも出さない。
//!
//! - 題・本文の誤り・`expected_revision` の欠けや型違い・0 は 422 `validation_failed`（件数・版より先）
//! - 件数の上限は 409 `reply_phrase_limit_reached`、版の食い違いは 409 `reply_phrase_revision_conflict`
//! - 直すで、ない・ほかのコーチの・UUID でない `phrase_id` は同じ 404 `not_found`。消すは、どれも何も消さず 200

use std::sync::Arc;

use application::{
    clock::Clock,
    identity::TokenVerifier,
    messaging::{
        CoachReplyPhraseRepository, CreateMyReplyPhrase, CreateMyReplyPhraseCommand,
        CreateMyReplyPhraseError, DeleteMyReplyPhrase, DeleteMyReplyPhraseCommand,
        DeleteMyReplyPhraseError, ListMyReplyPhrases, UpdateMyReplyPhrase,
        UpdateMyReplyPhraseCommand, UpdateMyReplyPhraseError, coach_reply_phrase_id_uuid,
    },
};
use axum::{
    Json, Router,
    extract::{
        Path, Query, State,
        rejection::{JsonRejection, QueryRejection},
    },
    http::StatusCode,
    routing::{get, put},
};
use domain::{
    identity::Role,
    messaging::{CoachReplyPhrase, CoachReplyPhraseId, MessagingError},
};
use serde::{Deserialize, Serialize};

use crate::{
    auth::{AuthenticatedAccount, TokenVerification, require_role},
    contract::date_time_to_contract,
    error::ApiError,
};

/// `/coaches/me/reply-phrases` のハンドラーが使うユースケース。
pub struct CoachReplyPhrasesState<P, C> {
    pub list: ListMyReplyPhrases<P>,
    pub create: CreateMyReplyPhrase<P, C>,
    pub update: UpdateMyReplyPhrase<P, C>,
    pub delete: DeleteMyReplyPhrase<P>,
}

type Shared<P, C> = Arc<CoachReplyPhrasesState<P, C>>;

/// admin-web の `CoachReplyPhrase`。
#[derive(Serialize)]
pub struct CoachReplyPhraseBody {
    phrase_id: String,
    title: String,
    body: String,
    revision: u32,
    created_at: String,
    updated_at: String,
}

/// admin-web の `CoachReplyPhraseList`。
#[derive(Serialize)]
pub struct CoachReplyPhraseListBody {
    phrases: Vec<CoachReplyPhraseBody>,
    max_phrases: usize,
}

/// admin-web の `CreateCoachReplyPhraseRequest`。
#[derive(Deserialize)]
pub struct CreateCoachReplyPhraseRequest {
    title: String,
    body: String,
}

/// admin-web の `UpdateCoachReplyPhraseRequest`。
#[derive(Deserialize)]
pub struct UpdateCoachReplyPhraseRequest {
    title: String,
    body: String,
    expected_revision: u32,
}

/// `deleteMyReplyPhrase` のクエリ（`expected_revision` は必須）。
#[derive(Deserialize)]
pub struct DeleteReplyPhraseParams {
    expected_revision: u32,
}

fn phrase_body(phrase: &CoachReplyPhrase) -> Result<CoachReplyPhraseBody, ApiError> {
    Ok(CoachReplyPhraseBody {
        phrase_id: coach_reply_phrase_id_uuid::to_uuid(phrase.id()).to_string(),
        title: phrase.title().as_str().to_owned(),
        body: phrase.body().as_str().to_owned(),
        revision: phrase.revision().get(),
        created_at: date_time_to_contract(phrase.created_at())?,
        updated_at: date_time_to_contract(phrase.updated_at())?,
    })
}

fn list_body(phrases: &[CoachReplyPhrase]) -> Result<Json<CoachReplyPhraseListBody>, ApiError> {
    Ok(Json(CoachReplyPhraseListBody {
        phrases: phrases
            .iter()
            .map(phrase_body)
            .collect::<Result<Vec<_>, _>>()?,
        max_phrases: CoachReplyPhrase::MAX_PER_COACH,
    }))
}

/// UUID でない `phrase_id` は `None`（ないものとして扱う）。
fn phrase_id(raw: &str) -> Option<CoachReplyPhraseId> {
    raw.parse().ok().map(coach_reply_phrase_id_uuid::from_uuid)
}

fn expected_revision_error() -> ApiError {
    ApiError::validation_failed("expected_revision は 1 以上の整数")
}

/// `GET /coaches/me/reply-phrases`。
pub async fn list_my_reply_phrases<P, C>(
    State(state): State<Shared<P, C>>,
    account: AuthenticatedAccount,
) -> Result<Json<CoachReplyPhraseListBody>, ApiError>
where
    P: CoachReplyPhraseRepository,
    C: Clock,
{
    let phrases = state
        .list
        .execute(account.account_id())
        .await
        .map_err(ApiError::internal)?;
    list_body(&phrases)
}

/// `POST /coaches/me/reply-phrases`。
pub async fn create_my_reply_phrase<P, C>(
    State(state): State<Shared<P, C>>,
    account: AuthenticatedAccount,
    request: Result<Json<CreateCoachReplyPhraseRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<CoachReplyPhraseBody>), ApiError>
where
    P: CoachReplyPhraseRepository,
    C: Clock,
{
    // 拒否の文は本文を含まない（serde の型・欠けの説明だけ）
    let Json(request) =
        request.map_err(|rejection| ApiError::validation_failed(rejection.body_text()))?;
    let phrase = state
        .create
        .execute(CreateMyReplyPhraseCommand {
            coach: account.account_id(),
            title: request.title,
            body: request.body,
        })
        .await
        .map_err(|error| match error {
            CreateMyReplyPhraseError::Rejected(error) => ApiError::from(error),
            CreateMyReplyPhraseError::Unavailable(error) => ApiError::internal(error),
        })?;
    Ok((StatusCode::CREATED, Json(phrase_body(&phrase)?)))
}

/// `PUT /coaches/me/reply-phrases/{phrase_id}`。
pub async fn update_my_reply_phrase<P, C>(
    State(state): State<Shared<P, C>>,
    account: AuthenticatedAccount,
    Path(phrase): Path<String>,
    request: Result<Json<UpdateCoachReplyPhraseRequest>, JsonRejection>,
) -> Result<Json<CoachReplyPhraseBody>, ApiError>
where
    P: CoachReplyPhraseRepository,
    C: Clock,
{
    // UUID でない ID はないものとして扱う（本文より先に確かめる）
    let phrase_id =
        phrase_id(&phrase).ok_or_else(|| ApiError::from(MessagingError::ReplyPhraseNotFound))?;
    let Json(request) =
        request.map_err(|rejection| ApiError::validation_failed(rejection.body_text()))?;
    if request.expected_revision == 0 {
        return Err(expected_revision_error());
    }
    let phrase = state
        .update
        .execute(UpdateMyReplyPhraseCommand {
            coach: account.account_id(),
            phrase_id,
            title: request.title,
            body: request.body,
            expected_revision: request.expected_revision,
        })
        .await
        .map_err(|error| match error {
            UpdateMyReplyPhraseError::Rejected(error) => ApiError::from(error),
            UpdateMyReplyPhraseError::Unavailable(error) => ApiError::internal(error),
        })?;
    Ok(Json(phrase_body(&phrase)?))
}

/// `DELETE /coaches/me/reply-phrases/{phrase_id}?expected_revision=`。
pub async fn delete_my_reply_phrase<P, C>(
    State(state): State<Shared<P, C>>,
    account: AuthenticatedAccount,
    Path(phrase): Path<String>,
    params: Result<Query<DeleteReplyPhraseParams>, QueryRejection>,
) -> Result<Json<CoachReplyPhraseListBody>, ApiError>
where
    P: CoachReplyPhraseRepository,
    C: Clock,
{
    let Query(params) =
        params.map_err(|rejection| ApiError::validation_failed(rejection.body_text()))?;
    if params.expected_revision == 0 {
        return Err(expected_revision_error());
    }
    let coach = account.account_id();
    let Some(phrase_id) = phrase_id(&phrase) else {
        // UUID でない ID は、何も消さずに今の一覧を返す（ないものを消したときと同じ）
        let phrases = state
            .list
            .execute(coach)
            .await
            .map_err(ApiError::internal)?;
        return list_body(&phrases);
    };
    let phrases = state
        .delete
        .execute(DeleteMyReplyPhraseCommand {
            coach,
            phrase_id,
            expected_revision: params.expected_revision,
        })
        .await
        .map_err(|error| match error {
            DeleteMyReplyPhraseError::Rejected(error) => ApiError::from(error),
            DeleteMyReplyPhraseError::Unavailable(error) => ApiError::internal(error),
        })?;
    list_body(&phrases)
}

/// コーチの定型文 4 操作のルーター。コーチだけ（本部・生徒は 403）。
pub fn coach_reply_phrases_router<P, C, T>(
    list: ListMyReplyPhrases<P>,
    create: CreateMyReplyPhrase<P, C>,
    update: UpdateMyReplyPhrase<P, C>,
    delete: DeleteMyReplyPhrase<P>,
    tokens: T,
) -> Router
where
    P: CoachReplyPhraseRepository + 'static,
    C: Clock + 'static,
    T: TokenVerifier + 'static,
{
    let tokens: Arc<dyn TokenVerifier> = Arc::new(tokens);
    Router::new()
        .route(
            "/coaches/me/reply-phrases",
            get(self::list_my_reply_phrases::<P, C>).post(self::create_my_reply_phrase::<P, C>),
        )
        .route(
            "/coaches/me/reply-phrases/{phrase_id}",
            put(self::update_my_reply_phrase::<P, C>).delete(self::delete_my_reply_phrase::<P, C>),
        )
        .route_layer(require_role(&[Role::Coach]))
        .with_state(Arc::new(CoachReplyPhrasesState {
            list,
            create,
            update,
            delete,
        }))
        .layer(TokenVerification::layer(tokens))
}
