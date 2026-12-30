//! コーチの生徒のメモ（admin-web の `listMyStudentNotes`・`getMyStudentNote`・`saveMyStudentNote`・`deleteMyStudentNote`。
//! コーチだけ）。メモは書いたコーチ本人だけが読める。自分の生徒でない・いない・UUID でない `student_id` は、どれも同じ
//! 本文のない 404 `not_found`（生徒の存在を明かさない）。本文（body）はログにも誤りの文にも出さない。
//!
//! - 2000 文字を超える本文・`note` の値違い・`expected_revision` の欠けや型違いは 422 `validation_failed`
//! - 版の食い違い（同時の保存を含む）は 409 `note_revision_conflict`（変えない）

use std::sync::Arc;

use application::{
    clock::Clock,
    identity::{AccountRepository, TokenVerifier, account_id_uuid},
    matching::{
        CoachStudentLookup, CoachStudentNoteRepository, DeleteMyStudentNote,
        DeleteMyStudentNoteError, GetMyStudentNote, GetMyStudentNoteError, ListMyStudentNotes,
        NoteFilter, NoteLesson, SaveMyStudentNote, SaveMyStudentNoteCommand,
        SaveMyStudentNoteError, StudentNoteDetail,
    },
    scheduling::booking_id_uuid,
};
use axum::{
    Json, Router,
    extract::{
        Path, Query, State,
        rejection::{JsonRejection, QueryRejection},
    },
    routing::get,
};
use domain::{
    identity::AccountId, identity::Role, matching::CoachStudentNote, matching::MatchingError,
};
use serde::{Deserialize, Deserializer, Serialize};

use crate::{
    auth::{AuthenticatedAccount, TokenVerification, require_role},
    contract::date_time_to_contract,
    error::ApiError,
};

/// `/coaches/me/student-notes` と `/coaches/me/students/{student_id}/note` のハンドラーが使うユースケース。
pub struct CoachStudentNotesState<N, S, R, C> {
    pub list: ListMyStudentNotes<N, S, R>,
    pub get: GetMyStudentNote<N, S, R, C>,
    pub save: SaveMyStudentNote<N, S, R, C>,
    pub delete: DeleteMyStudentNote<N, S, R, C>,
}

type Shared<N, S, R, C> = Arc<CoachStudentNotesState<N, S, R, C>>;

/// admin-web の `CoachStudentNoteList`。
#[derive(Serialize)]
pub struct CoachStudentNoteListBody {
    students: Vec<CoachStudentNoteSummaryBody>,
}

#[derive(Serialize)]
struct CoachStudentNoteSummaryBody {
    student_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    student_display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<CoachStudentNoteExcerptBody>,
}

#[derive(Serialize)]
struct CoachStudentNoteExcerptBody {
    excerpt: String,
    updated_at: String,
}

/// admin-web の `CoachStudentNoteDetail`。
#[derive(Serialize)]
pub struct CoachStudentNoteDetailBody {
    student_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    student_display_name: Option<String>,
    note: Option<CoachStudentNoteBody>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next_lesson: Option<CoachStudentNoteLessonBody>,
    #[serde(skip_serializing_if = "Option::is_none")]
    previous_lesson: Option<CoachStudentNoteLessonBody>,
}

#[derive(Serialize)]
struct CoachStudentNoteBody {
    body: String,
    revision: u32,
    created_at: String,
    updated_at: String,
}

#[derive(Serialize)]
struct CoachStudentNoteLessonBody {
    booking_id: String,
    starts_at: String,
    ends_at: String,
}

/// `listMyStudentNotes` のクエリ。
#[derive(Deserialize)]
pub struct ListStudentNotesParams {
    note: Option<String>,
}

/// admin-web の `SaveCoachStudentNoteRequest`。`expected_revision` は null か整数で、欠けたら 422
/// （`deserialize_with` を付けると、欠けた項目が `None` にならず誤りになる）。
#[derive(Deserialize)]
pub struct SaveCoachStudentNoteRequest {
    body: String,
    #[serde(deserialize_with = "required_nullable")]
    expected_revision: Option<u32>,
}

fn required_nullable<'de, D>(deserializer: D) -> Result<Option<u32>, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<u32>::deserialize(deserializer)
}

/// `deleteMyStudentNote` のクエリ（`expected_revision` は必須）。
#[derive(Deserialize)]
pub struct DeleteStudentNoteParams {
    expected_revision: u32,
}

/// 自分の生徒でない・いない・UUID でない生徒の 404（本文なしの `not_found`）。
fn student_not_found() -> ApiError {
    ApiError::not_found("生徒がいない")
}

fn student_id(raw: &str) -> Result<AccountId, ApiError> {
    account_id_uuid::parse(raw).map_err(|_| student_not_found())
}

fn matching_error(error: MatchingError) -> ApiError {
    match error {
        MatchingError::NoteTooLong => ApiError::validation_failed("メモの本文が長すぎる"),
        MatchingError::NoteRevisionConflict => ApiError::conflict(
            "note_revision_conflict",
            "メモがほかの画面で直された。開き直してからやり直す",
        ),
        MatchingError::NotAStudent | MatchingError::NotACoach => {
            ApiError::internal("メモの操作で想定しない違反")
        }
    }
}

fn lesson_body(lesson: NoteLesson) -> Result<CoachStudentNoteLessonBody, ApiError> {
    Ok(CoachStudentNoteLessonBody {
        booking_id: booking_id_uuid::format(lesson.booking_id),
        starts_at: date_time_to_contract(lesson.starts_at)?,
        ends_at: date_time_to_contract(lesson.ends_at)?,
    })
}

fn note_body(note: &CoachStudentNote) -> Result<CoachStudentNoteBody, ApiError> {
    Ok(CoachStudentNoteBody {
        body: note.body().as_str().to_owned(),
        revision: note.revision().get(),
        created_at: date_time_to_contract(note.created_at())?,
        updated_at: date_time_to_contract(note.updated_at())?,
    })
}

fn detail_body(detail: StudentNoteDetail) -> Result<Json<CoachStudentNoteDetailBody>, ApiError> {
    Ok(Json(CoachStudentNoteDetailBody {
        student_id: account_id_uuid::format(detail.student_id),
        student_display_name: detail.display_name.map(|name| name.as_str().to_owned()),
        note: detail.note.as_ref().map(note_body).transpose()?,
        next_lesson: detail.next_lesson.map(lesson_body).transpose()?,
        previous_lesson: detail.previous_lesson.map(lesson_body).transpose()?,
    }))
}

/// `GET /coaches/me/student-notes`。
pub async fn list_my_student_notes<N, S, R, C>(
    State(state): State<Shared<N, S, R, C>>,
    account: AuthenticatedAccount,
    params: Result<Query<ListStudentNotesParams>, QueryRejection>,
) -> Result<Json<CoachStudentNoteListBody>, ApiError>
where
    N: CoachStudentNoteRepository,
    S: CoachStudentLookup,
    R: AccountRepository,
    C: Clock,
{
    let Query(params) =
        params.map_err(|rejection| ApiError::validation_failed(rejection.body_text()))?;
    let filter = match params.note.as_deref() {
        None => None,
        Some("with") => Some(NoteFilter::With),
        Some("without") => Some(NoteFilter::Without),
        Some(_) => {
            return Err(ApiError::validation_failed("note は with か without"));
        }
    };
    let listings = state
        .list
        .execute(account.account_id(), filter)
        .await
        .map_err(ApiError::internal)?;
    let students = listings
        .into_iter()
        .map(|listing| {
            Ok(CoachStudentNoteSummaryBody {
                student_id: account_id_uuid::format(listing.student_id),
                student_display_name: listing.display_name.map(|name| name.as_str().to_owned()),
                note: listing
                    .note
                    .map(|note| {
                        Ok::<_, ApiError>(CoachStudentNoteExcerptBody {
                            excerpt: note.body().excerpt(),
                            updated_at: date_time_to_contract(note.updated_at())?,
                        })
                    })
                    .transpose()?,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    Ok(Json(CoachStudentNoteListBody { students }))
}

/// `GET /coaches/me/students/{student_id}/note`。
pub async fn get_my_student_note<N, S, R, C>(
    State(state): State<Shared<N, S, R, C>>,
    account: AuthenticatedAccount,
    Path(student): Path<String>,
) -> Result<Json<CoachStudentNoteDetailBody>, ApiError>
where
    N: CoachStudentNoteRepository,
    S: CoachStudentLookup,
    R: AccountRepository,
    C: Clock,
{
    let student = student_id(&student)?;
    let detail = state
        .get
        .execute(account.account_id(), student)
        .await
        .map_err(|error| match error {
            GetMyStudentNoteError::NotFound => student_not_found(),
            GetMyStudentNoteError::Unavailable(error) => ApiError::internal(error),
        })?;
    detail_body(detail)
}

/// `PUT /coaches/me/students/{student_id}/note`。
pub async fn save_my_student_note<N, S, R, C>(
    State(state): State<Shared<N, S, R, C>>,
    account: AuthenticatedAccount,
    Path(student): Path<String>,
    request: Result<Json<SaveCoachStudentNoteRequest>, JsonRejection>,
) -> Result<Json<CoachStudentNoteDetailBody>, ApiError>
where
    N: CoachStudentNoteRepository,
    S: CoachStudentLookup,
    R: AccountRepository,
    C: Clock,
{
    // UUID でない ID はないものとして扱う（本文より先に確かめる）
    let student = student_id(&student)?;
    // 拒否の文は本文を含まない（serde の型・欠けの説明だけ）
    let Json(request) =
        request.map_err(|rejection| ApiError::validation_failed(rejection.body_text()))?;
    if request.expected_revision == Some(0) {
        return Err(ApiError::validation_failed("expected_revision は 1 以上"));
    }
    let detail = state
        .save
        .execute(SaveMyStudentNoteCommand {
            coach: account.account_id(),
            student,
            body: request.body,
            expected_revision: request.expected_revision,
        })
        .await
        .map_err(|error| match error {
            SaveMyStudentNoteError::NotFound => student_not_found(),
            SaveMyStudentNoteError::Rejected(error) => matching_error(error),
            SaveMyStudentNoteError::Unavailable(error) => ApiError::internal(error),
        })?;
    detail_body(detail)
}

/// `DELETE /coaches/me/students/{student_id}/note?expected_revision=`。
pub async fn delete_my_student_note<N, S, R, C>(
    State(state): State<Shared<N, S, R, C>>,
    account: AuthenticatedAccount,
    Path(student): Path<String>,
    params: Result<Query<DeleteStudentNoteParams>, QueryRejection>,
) -> Result<Json<CoachStudentNoteDetailBody>, ApiError>
where
    N: CoachStudentNoteRepository,
    S: CoachStudentLookup,
    R: AccountRepository,
    C: Clock,
{
    let student = student_id(&student)?;
    let Query(params) =
        params.map_err(|rejection| ApiError::validation_failed(rejection.body_text()))?;
    if params.expected_revision == 0 {
        return Err(ApiError::validation_failed("expected_revision は 1 以上"));
    }
    let detail = state
        .delete
        .execute(account.account_id(), student, params.expected_revision)
        .await
        .map_err(|error| match error {
            DeleteMyStudentNoteError::NotFound => student_not_found(),
            DeleteMyStudentNoteError::Rejected(error) => matching_error(error),
            DeleteMyStudentNoteError::Unavailable(error) => ApiError::internal(error),
        })?;
    detail_body(detail)
}

/// コーチの生徒のメモ 4 操作のルーター。コーチだけ（本部・生徒は 403）。
pub fn coach_student_notes_router<N, S, R, C, T>(
    list: ListMyStudentNotes<N, S, R>,
    get_note: GetMyStudentNote<N, S, R, C>,
    save: SaveMyStudentNote<N, S, R, C>,
    delete: DeleteMyStudentNote<N, S, R, C>,
    tokens: T,
) -> Router
where
    N: CoachStudentNoteRepository + 'static,
    S: CoachStudentLookup + 'static,
    R: AccountRepository + 'static,
    C: Clock + 'static,
    T: TokenVerifier + 'static,
{
    let tokens: Arc<dyn TokenVerifier> = Arc::new(tokens);
    Router::new()
        .route(
            "/coaches/me/student-notes",
            get(self::list_my_student_notes::<N, S, R, C>),
        )
        .route(
            "/coaches/me/students/{student_id}/note",
            get(self::get_my_student_note::<N, S, R, C>)
                .put(self::save_my_student_note::<N, S, R, C>)
                .delete(self::delete_my_student_note::<N, S, R, C>),
        )
        .route_layer(require_role(&[Role::Coach]))
        .with_state(Arc::new(CoachStudentNotesState {
            list,
            get: get_note,
            save,
            delete,
        }))
        .layer(TokenVerification::layer(tokens))
}
