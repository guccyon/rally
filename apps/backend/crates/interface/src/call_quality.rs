//! `GET /headquarters/call-quality/sessions`（admin-web の `listCallQualitySessions`。通話品質の低い順のセッションの一覧）と
//! `GET /headquarters/call-quality/coaches`（`listCoachCallQuality`。コーチ別の通話品質の集計）。本部だけが呼べる。
//! スコアは application が kpi.yaml の評価器で出し、ここは契約の形に写すだけ（式を持たない。
//! docs/adr/0018-call-quality-score-via-kpi-evaluator.md）。

use std::sync::Arc;

use application::{
    clock::Clock,
    identity::{TokenVerifier, account_id_uuid},
    live_lesson::{
        CallQualityQuery, CallQualitySessionList, ListCallQualityError, ListCallQualitySessions,
        ListCoachCallQuality, LiveLessonSessionRepository, SessionCoachDisplayNameLookup,
        SessionStudentDisplayNameLookup, session_id_uuid,
    },
    scheduling::booking_id_uuid,
};
use axum::{
    Json, Router,
    extract::{Query, State, rejection::QueryRejection},
    routing::get,
};
use domain::{
    identity::Role,
    live_lesson::{CallQualityCriteria, ScoredCallSession},
};
use serde::{Deserialize, Serialize};

use crate::{
    auth::{TokenVerification, require_role},
    contract::{date_from_contract, date_time_to_contract, date_to_contract},
    error::ApiError,
};

/// 2 つのハンドラーが使うユースケース。
pub struct CallQualityState<L, D, S, C> {
    pub list_sessions: ListCallQualitySessions<L, D, S, C>,
    pub list_coaches: ListCoachCallQuality<L, D, C>,
}

/// ハンドラーが共有する [`CallQualityState`]（axum の `State` で受け取る）。
type Shared<L, D, S, C> = State<Arc<CallQualityState<L, D, S, C>>>;

/// 2 操作のクエリ。`from`・`to` はどちらも任意。
#[derive(Deserialize)]
pub struct CallQualityParams {
    from: Option<String>,
    to: Option<String>,
}

/// admin-web の `CallQualitySessionList`。
#[derive(Serialize)]
pub struct CallQualitySessionListBody {
    from: String,
    to: String,
    low_quality_threshold: u8,
    limit: usize,
    total_count: usize,
    low_quality_count: usize,
    sessions: Vec<CallQualitySessionBody>,
}

/// admin-web の `CallQualitySession`。表示名が引けなければ null（項目は載せる）。
#[derive(Serialize)]
pub struct CallQualitySessionBody {
    session_id: String,
    booking_id: String,
    started_at: String,
    ended_at: String,
    duration_sec: u64,
    coach_id: String,
    coach_display_name: Option<String>,
    student_display_name: Option<String>,
    participant_count: usize,
    packet_loss_rate: f64,
    jitter_ms: f64,
    round_trip_ms: f64,
    disconnect_count: u32,
    score: u8,
    is_low_quality: bool,
}

/// admin-web の `CoachCallQualityList`。
#[derive(Serialize)]
pub struct CoachCallQualityListBody {
    from: String,
    to: String,
    low_quality_threshold: u8,
    coaches: Vec<CoachCallQualityBody>,
}

/// admin-web の `CoachCallQuality`。表示名が引けなければ null（項目は載せる）。
#[derive(Serialize)]
pub struct CoachCallQualityBody {
    coach_id: String,
    coach_display_name: Option<String>,
    session_count: u32,
    average_score: f64,
    low_quality_count: u32,
    low_quality_rate: f64,
}

/// クエリを読んで照会の期間にする。クエリが読めない・`from` / `to` が `YYYY-MM-DD` の日付でなければ 422。
fn call_quality_query(
    params: Result<Query<CallQualityParams>, QueryRejection>,
) -> Result<CallQualityQuery, ApiError> {
    let Query(params) =
        params.map_err(|rejection| ApiError::validation_failed(rejection.body_text()))?;
    Ok(CallQualityQuery {
        from: params
            .from
            .as_deref()
            .map(|value| date_from_contract("from", value))
            .transpose()?,
        to: params
            .to
            .as_deref()
            .map(|value| date_from_contract("to", value))
            .transpose()?,
    })
}

fn api_error(error: ListCallQualityError) -> ApiError {
    match error {
        ListCallQualityError::Invalid(error) => ApiError::from(error),
        ListCallQualityError::Unavailable(error) => ApiError::internal(error),
    }
}

/// `GET /headquarters/call-quality/sessions`（admin-web）。本部だけが呼べる（役割は `require_role` の層が確かめる）。
/// 日付が読めないときと、期間の違反（31 日を超える・`to` が `from` より前。domain の [`CallQualityCriteria::new`]）は 422。
pub async fn list_call_quality_sessions<L, D, S, C>(
    State(state): Shared<L, D, S, C>,
    params: Result<Query<CallQualityParams>, QueryRejection>,
) -> Result<Json<CallQualitySessionListBody>, ApiError>
where
    L: LiveLessonSessionRepository,
    D: SessionCoachDisplayNameLookup,
    S: SessionStudentDisplayNameLookup,
    C: Clock,
{
    let query = call_quality_query(params)?;
    let list = state
        .list_sessions
        .execute(query)
        .await
        .map_err(api_error)?;
    Ok(Json(CallQualitySessionListBody {
        from: date_to_contract(list.from),
        to: date_to_contract(list.to),
        low_quality_threshold: list.low_quality_threshold,
        limit: list.limit,
        total_count: list.total_count,
        low_quality_count: list.low_quality_count,
        sessions: list
            .sessions
            .iter()
            .map(|scored| session_body(scored, &list))
            .collect::<Result<_, _>>()?,
    }))
}

/// `list` の 1 行 `scored`。終了と指標のないセッションは一覧に入らない（application が選ぶ）ので、無ければ 500。
fn session_body(
    scored: &ScoredCallSession,
    list: &CallQualitySessionList,
) -> Result<CallQualitySessionBody, ApiError> {
    let session = scored.session();
    let (Some(ended_at), Some(duration), Some(quality)) =
        (session.ended_at(), session.duration(), session.quality())
    else {
        return Err(ApiError::internal("通話品質の一覧に終了していないセッションがある"));
    };
    Ok(CallQualitySessionBody {
        session_id: session_id_uuid::format(session.id()),
        booking_id: booking_id_uuid::format(session.booking_id()),
        started_at: date_time_to_contract(session.started_at())?,
        ended_at: date_time_to_contract(ended_at)?,
        duration_sec: duration.as_secs(),
        coach_id: account_id_uuid::format(session.coach_id()),
        coach_display_name: list
            .coach_display_names
            .get(&session.coach_id())
            .map(|name| name.as_str().to_string()),
        student_display_name: list
            .student_display_names
            .get(&session.student_id())
            .map(|name| name.as_str().to_string()),
        participant_count: session.bookings().len(),
        packet_loss_rate: quality.packet_loss_rate(),
        jitter_ms: f64::from(quality.jitter_ms()),
        round_trip_ms: f64::from(quality.round_trip_ms()),
        disconnect_count: quality.disconnect_count(),
        score: scored.score().value(),
        is_low_quality: CallQualityCriteria::is_low_quality(scored.score()),
    })
}

/// `GET /headquarters/call-quality/coaches`（admin-web）。本部だけが呼べる。期間の扱いと 422 は
/// [`list_call_quality_sessions`] と同じ。
pub async fn list_coach_call_quality<L, D, S, C>(
    State(state): Shared<L, D, S, C>,
    params: Result<Query<CallQualityParams>, QueryRejection>,
) -> Result<Json<CoachCallQualityListBody>, ApiError>
where
    L: LiveLessonSessionRepository,
    D: SessionCoachDisplayNameLookup,
    S: SessionStudentDisplayNameLookup,
    C: Clock,
{
    let query = call_quality_query(params)?;
    let list = state
        .list_coaches
        .execute(query)
        .await
        .map_err(api_error)?;
    Ok(Json(CoachCallQualityListBody {
        from: date_to_contract(list.from),
        to: date_to_contract(list.to),
        low_quality_threshold: list.low_quality_threshold,
        coaches: list
            .coaches
            .iter()
            .map(|coach| CoachCallQualityBody {
                coach_id: account_id_uuid::format(coach.coach_id()),
                coach_display_name: list
                    .coach_display_names
                    .get(&coach.coach_id())
                    .map(|name| name.as_str().to_string()),
                session_count: coach.session_count(),
                average_score: coach.average_score(),
                low_quality_count: coach.low_quality_count(),
                low_quality_rate: coach.low_quality_rate(),
            })
            .collect(),
    }))
}

/// 本部が通話品質の悪いレッスンを見つける 2 つの API（admin-web の `GET /headquarters/call-quality/sessions`・
/// `GET /headquarters/call-quality/coaches`）のルーター。組み立て用のクレートは他の機能のルーターと `merge` する（同じ検証器を渡す）。
///
/// どちらも本部だけ（コーチ・生徒は 403。期間の検査より先）。
pub fn call_quality_router<L, D, S, C, T>(
    list_sessions: ListCallQualitySessions<L, D, S, C>,
    list_coaches: ListCoachCallQuality<L, D, C>,
    tokens: T,
) -> Router
where
    L: LiveLessonSessionRepository + 'static,
    D: SessionCoachDisplayNameLookup + 'static,
    S: SessionStudentDisplayNameLookup + 'static,
    C: Clock + 'static,
    T: TokenVerifier + 'static,
{
    let tokens: Arc<dyn TokenVerifier> = Arc::new(tokens);
    Router::new()
        .route(
            "/headquarters/call-quality/sessions",
            get(self::list_call_quality_sessions::<L, D, S, C>),
        )
        .route(
            "/headquarters/call-quality/coaches",
            get(self::list_coach_call_quality::<L, D, S, C>),
        )
        .route_layer(require_role(&[Role::Headquarters]))
        .with_state(Arc::new(CallQualityState {
            list_sessions,
            list_coaches,
        }))
        .layer(TokenVerification::layer(tokens))
}
