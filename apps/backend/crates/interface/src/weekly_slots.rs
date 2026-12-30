//! `POST /slots/weekly-preview`・`POST /slots/weekly`。admin-web の `previewWeeklySlots`（毎週の公開の確かめ）と
//! `publishWeeklySlots`（まとめ公開）。コーチだけが呼べる。
//!
//! 本文↔コマンドの変換と、回の結果（[`SeriesOccurrenceOutcome`]）↔契約の `WeeklySlotOutcome` の文字列の対応はこのファイルだけに
//! 置く（domain は契約の文字列を持たない）。`Publishable` は操作で文字列が分かれ、確かめでは `publishable`、公開では
//! `published`。失敗の応答は [`crate::scheduling_error`] が決める。

use std::{collections::BTreeSet, sync::Arc, time::SystemTime};

use application::{
    analytics::AnalyticsSink,
    catalog::lesson_menu_id_uuid,
    clock::Clock,
    identity::TokenVerifier,
    scheduling::{
        LessonMenuLookup, PreviewWeeklySlots, PublishWeeklySlots, SlotRepository,
        WeeklySlotSeriesCommand, slot_id_uuid,
    },
};
use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    routing::post,
};
use domain::{
    identity::Role,
    scheduling::{SeriesOccurrence, SeriesOccurrenceOutcome, SlotCapacity},
};
use serde::{Deserialize, Serialize};

use crate::{
    auth::{AuthenticatedAccount, TokenVerification, require_role},
    contract::{admin_web_sport, date_time_from_contract, date_time_to_contract},
    error::ApiError,
};

/// 2 つのハンドラーが使うユースケース。
pub struct WeeklySlotsState<S, M, A, C> {
    pub preview: PreviewWeeklySlots<S, M, C>,
    pub publish: PublishWeeklySlots<S, M, A, C>,
}

type Shared<S, M, A, C> = Arc<WeeklySlotsState<S, M, A, C>>;

/// admin-web の `WeeklySlotSeriesConditions`（`previewWeeklySlots` の本文）。値の検証は domain の規則に任せる。
#[derive(Deserialize)]
pub struct WeeklySlotSeriesConditionsRequest {
    sport: String,
    first_starts_at: String,
    first_ends_at: String,
    weeks: i64,
    capacity: Option<i64>,
    lesson_menu_id: Option<String>,
}

/// admin-web の `WeeklySlotPublicationRequest`。条件に、公開しない週を足したもの。
#[derive(Deserialize)]
pub struct WeeklySlotPublicationRequest {
    #[serde(flatten)]
    conditions: WeeklySlotSeriesConditionsRequest,
    #[serde(default)]
    excluded_starts_at: Vec<String>,
}

/// admin-web の `WeeklySlotOccurrence`。
#[derive(Serialize)]
pub struct WeeklySlotOccurrenceBody {
    starts_at: String,
    ends_at: String,
    outcome: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    slot_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    overlapping_slot_id: Option<String>,
}

/// admin-web の `WeeklySlotPreview`。
#[derive(Serialize)]
pub struct WeeklySlotPreviewBody {
    occurrences: Vec<WeeklySlotOccurrenceBody>,
    publishable_count: usize,
}

/// admin-web の `WeeklySlotPublicationResult`。
#[derive(Serialize)]
pub struct WeeklySlotPublicationResultBody {
    occurrences: Vec<WeeklySlotOccurrenceBody>,
    published_count: usize,
}

/// 操作ごとの `Publishable` の文字列（確かめでは `publishable`、公開では `published`）。
#[derive(Clone, Copy)]
enum Operation {
    Preview,
    Publish,
}

impl Operation {
    fn publishable(self) -> &'static str {
        match self {
            Self::Preview => "publishable",
            Self::Publish => "published",
        }
    }
}

fn conditions_to_command(
    account: &AuthenticatedAccount,
    request: &WeeklySlotSeriesConditionsRequest,
) -> Result<WeeklySlotSeriesCommand, ApiError> {
    Ok(WeeklySlotSeriesCommand {
        coach_id: account.account_id(),
        sport: admin_web_sport(&request.sport)?,
        first_starts_at: date_time_from_contract("first_starts_at", &request.first_starts_at)?,
        first_ends_at: date_time_from_contract("first_ends_at", &request.first_ends_at)?,
        // u8 に収まらない値は範囲外として domain の `SeriesWeeks` に断らせる
        weeks: u8::try_from(request.weeks).unwrap_or(u8::MAX),
        capacity: request
            .capacity
            .map(SlotCapacity::new)
            .transpose()?
            .unwrap_or_default(),
        lesson_menu_id: request
            .lesson_menu_id
            .as_deref()
            .map(|id| {
                lesson_menu_id_uuid::parse(id)
                    .map_err(|_| ApiError::validation_failed("lesson_menu_id が UUID でない"))
            })
            .transpose()?,
    })
}

fn occurrence_body(
    occurrence: &SeriesOccurrence,
    operation: Operation,
) -> Result<WeeklySlotOccurrenceBody, ApiError> {
    let (outcome, slot_id, overlapping_slot_id) = match &occurrence.outcome {
        SeriesOccurrenceOutcome::Publishable(slot) => (
            operation.publishable(),
            // 公開した回だけ `slot_id` を載せる（確かめでは枠を保存しない）
            matches!(operation, Operation::Publish).then(|| slot_id_uuid::format(slot.id())),
            None,
        ),
        SeriesOccurrenceOutcome::Excluded => ("excluded", None, None),
        SeriesOccurrenceOutcome::StartsInThePast => ("starts_in_the_past", None, None),
        SeriesOccurrenceOutcome::StartsTooFarAhead => ("starts_too_far_ahead", None, None),
        SeriesOccurrenceOutcome::Overlaps { existing } => {
            ("overlaps", None, Some(slot_id_uuid::format(*existing)))
        }
    };
    Ok(WeeklySlotOccurrenceBody {
        starts_at: date_time_to_contract(occurrence.starts_at)?,
        ends_at: date_time_to_contract(occurrence.ends_at)?,
        outcome,
        slot_id,
        overlapping_slot_id,
    })
}

fn occurrence_bodies(
    occurrences: &[SeriesOccurrence],
    operation: Operation,
) -> Result<Vec<WeeklySlotOccurrenceBody>, ApiError> {
    occurrences
        .iter()
        .map(|occurrence| occurrence_body(occurrence, operation))
        .collect()
}

/// `POST /slots/weekly-preview`。何も保存せず、契約に無い項目（`excluded_starts_at`）は読み捨てる。
pub async fn preview_weekly_slots<S, M, A, C>(
    State(state): State<Shared<S, M, A, C>>,
    account: AuthenticatedAccount,
    request: Result<Json<WeeklySlotSeriesConditionsRequest>, JsonRejection>,
) -> Result<Json<WeeklySlotPreviewBody>, ApiError>
where
    S: SlotRepository,
    M: LessonMenuLookup,
    A: AnalyticsSink,
    C: Clock,
{
    let Json(request) =
        request.map_err(|rejection| ApiError::validation_failed(rejection.body_text()))?;
    let command = conditions_to_command(&account, &request)?;
    let occurrences = state.preview.execute(command).await?;
    let publishable_count = occurrences
        .iter()
        .filter(|o| matches!(o.outcome, SeriesOccurrenceOutcome::Publishable(_)))
        .count();
    Ok(Json(WeeklySlotPreviewBody {
        occurrences: occurrence_bodies(&occurrences, Operation::Preview)?,
        publishable_count,
    }))
}

/// `POST /slots/weekly`。
pub async fn publish_weekly_slots<S, M, A, C>(
    State(state): State<Shared<S, M, A, C>>,
    account: AuthenticatedAccount,
    request: Result<Json<WeeklySlotPublicationRequest>, JsonRejection>,
) -> Result<Json<WeeklySlotPublicationResultBody>, ApiError>
where
    S: SlotRepository,
    M: LessonMenuLookup,
    A: AnalyticsSink,
    C: Clock,
{
    let Json(request) =
        request.map_err(|rejection| ApiError::validation_failed(rejection.body_text()))?;
    let command = conditions_to_command(&account, &request.conditions)?;
    let excluded = request
        .excluded_starts_at
        .iter()
        .map(|value| date_time_from_contract("excluded_starts_at", value))
        .collect::<Result<BTreeSet<SystemTime>, _>>()?;
    let occurrences = state.publish.execute(command, excluded).await?;
    let published_count = occurrences
        .iter()
        .filter(|o| matches!(o.outcome, SeriesOccurrenceOutcome::Publishable(_)))
        .count();
    Ok(Json(WeeklySlotPublicationResultBody {
        occurrences: occurrence_bodies(&occurrences, Operation::Publish)?,
        published_count,
    }))
}

/// 毎週のまとめ公開（admin-web の `POST /slots/weekly-preview`・`POST /slots/weekly`）のルーター。
/// 組み立て用のクレートは他の機能のルーターと `merge` する（同じ検証器を渡す）。両方コーチだけが呼べる。
pub fn weekly_slots_router<S, M, A, C, T>(
    preview: PreviewWeeklySlots<S, M, C>,
    publish: PublishWeeklySlots<S, M, A, C>,
    tokens: T,
) -> Router
where
    S: SlotRepository + 'static,
    M: LessonMenuLookup + 'static,
    A: AnalyticsSink + 'static,
    C: Clock + 'static,
    T: TokenVerifier + 'static,
{
    let tokens: Arc<dyn TokenVerifier> = Arc::new(tokens);
    Router::new()
        .route(
            "/slots/weekly-preview",
            post(self::preview_weekly_slots::<S, M, A, C>),
        )
        .route(
            "/slots/weekly",
            post(self::publish_weekly_slots::<S, M, A, C>),
        )
        .route_layer(require_role(&[Role::Coach]))
        .with_state(Arc::new(WeeklySlotsState { preview, publish }))
        .layer(TokenVerification::layer(tokens))
}
