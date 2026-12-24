//! `POST /coaches`（admin-web の `registerCoach`）の統合テスト（K-0124）。本部だけが呼べ（コーチ・生徒は 403、トークンなしは 401）、
//! 登録したコーチを `listCoaches` と同じ形（受付中・直近のレッスンは 0）で 201 で返すこと、すでにあるメールアドレス（大文字・
//! 小文字だけ違うものを含む）は 409 `email_already_registered` で何も増やさないこと、不正な入力は 422 `validation_failed` で
//! 何も作らないことを、admin-web の OpenAPI のスキーマで検査する。
//!
//! 組み立て: `POST /coaches` は本部だけのルーター `interface::coach_registrations_router(register_account, tokens)` にあり、
//! 一覧の `coaches_router`（本部と生徒）と `merge` する。

use std::time::{Duration, SystemTime};

use application::{
    async_lesson::AsyncLessonCoachPendingVideoReviewCountsLookup,
    catalog::CatalogPublishedLessonMenuCountLookup,
    identity::{
        AccessToken, AccountRepository, InvalidToken, RegisterAccount, TokenClaims, TokenIssuer,
        TokenVerifier,
    },
    in_memory::{
        FixedClock, InMemoryAccountRepository, InMemoryCoachAcceptanceRepository,
        InMemoryFavoriteCoachRepository, InMemoryLessonCompletionRepository,
        InMemoryLessonMenuRepository, InMemoryLessonReviewRepository,
        InMemoryMessageThreadRepository, InMemoryVideoRepository, RecordingAnalyticsSink,
    },
    lesson::LessonCoachRecentLessonCountLookup,
    matching::ListCoachesForStudent,
    messaging::MessagingCoachUnansweredMessageThreadCountLookup,
    profile::{ListCoaches, ProfileCoachCandidateLookup, ProfileStudentSportLookup},
    review::{ReviewCoachLowRatedReviewCountLookup, ReviewCoachReviewSummaryLookup},
    scheduling::SchedulingCoachAcceptanceLookup,
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use domain::{
    catalog::Sport,
    identity::{Account, AccountId, Email, Role},
    profile::DisplayName,
};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::support;

/// 2026-10-31T00:00:00Z
fn now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_793_404_800)
}

/// `<役割>:<ID の数値>` の形のトークンを通す偽物（interface は infra のモックに依存できない）。
struct FakeTokens;

impl TokenIssuer for FakeTokens {
    fn issue(&self, _claims: TokenClaims) -> AccessToken {
        unreachable!("このテストでは発行しない")
    }
}

impl TokenVerifier for FakeTokens {
    fn verify(&self, token: &str) -> Result<TokenClaims, InvalidToken> {
        let (role, id) = token.split_once(':').ok_or(InvalidToken)?;
        let role = match role {
            "student" => Role::Student,
            "coach" => Role::Coach,
            "headquarters" => Role::Headquarters,
            _ => return Err(InvalidToken),
        };
        let id = id.parse().map_err(|_| InvalidToken)?;
        Ok(TokenClaims {
            account_id: AccountId::from_u128(id),
            role,
        })
    }
}

const HEADQUARTERS: &str = "headquarters:1";
const COACH: &str = "coach:2";
const STUDENT: &str = "student:3";

struct App {
    router: Router,
    accounts: InMemoryAccountRepository,
    analytics: RecordingAnalyticsSink,
}

/// 本部（1）・コーチ（2）・生徒（3）が登録済み。コーチのメールは `coach@example.com`。
async fn app() -> App {
    let accounts = InMemoryAccountRepository::default();
    for (id, role, sports) in [
        (1, Role::Headquarters, vec![]),
        (2, Role::Coach, vec![Sport::Tennis]),
        (3, Role::Student, vec![Sport::Tennis]),
    ] {
        let email = match role {
            Role::Coach => "coach@example.com".to_string(),
            _ => format!("user{id}@example.com"),
        };
        accounts
            .insert(
                Account::new(
                    AccountId::from_u128(id),
                    Email::new(email).unwrap(),
                    DisplayName::new("既存").unwrap(),
                    role,
                    sports,
                    SystemTime::UNIX_EPOCH,
                )
                .unwrap(),
            )
            .await
            .unwrap();
    }
    let analytics = RecordingAnalyticsSink::default();
    let acceptances = SchedulingCoachAcceptanceLookup::new(InMemoryCoachAcceptanceRepository::default());
    let clock = FixedClock(now());
    let router = interface::coaches_router(
        ListCoaches::new(
            accounts.clone(),
            acceptances.clone(),
            LessonCoachRecentLessonCountLookup::new(
                InMemoryLessonCompletionRepository::default(),
                clock,
            ),
            ReviewCoachLowRatedReviewCountLookup::new(
                InMemoryLessonReviewRepository::default(),
                clock,
            ),
            MessagingCoachUnansweredMessageThreadCountLookup::new(
                InMemoryMessageThreadRepository::default(),
                clock,
            ),
            AsyncLessonCoachPendingVideoReviewCountsLookup::new(
                InMemoryVideoRepository::default(),
                clock,
            ),
        ),
        ListCoachesForStudent::new(
            ProfileStudentSportLookup::new(accounts.clone()),
            ProfileCoachCandidateLookup::new(accounts.clone()),
            ReviewCoachReviewSummaryLookup::new(InMemoryLessonReviewRepository::default()),
            CatalogPublishedLessonMenuCountLookup::new(InMemoryLessonMenuRepository::default()),
            InMemoryFavoriteCoachRepository::default(),
            acceptances,
        ),
        FakeTokens,
    )
    .merge(interface::coach_registrations_router(
        RegisterAccount::new(accounts.clone(), analytics.clone(), clock),
        FakeTokens,
    ));
    App {
        router,
        accounts,
        analytics,
    }
}

async fn post_coaches(router: &Router, token: Option<&str>, body: String) -> (StatusCode, Value) {
    let mut request = Request::post("/coaches").header(header::CONTENT_TYPE, "application/json");
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let response = router
        .clone()
        .oneshot(request.body(Body::from(body)).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

fn request(email: &str, display_name: &str, sports: &[&str]) -> String {
    json!({ "email": email, "display_name": display_name, "sports": sports }).to_string()
}

fn assert_contract(status: StatusCode, body: &Value) {
    support::Contract::load("admin-web").assert_response("post", "/coaches", status, body);
}

async fn coach_count(app: &App) -> usize {
    app.accounts.list_coaches().await.unwrap().len()
}

// --- テスト ---

#[tokio::test]
async fn headquarters_registers_a_coach_with_the_contract_shape() {
    let app = app().await;

    let (status, body) = post_coaches(
        &app.router,
        Some(HEADQUARTERS),
        request("new@example.com", "あたらしい", &["tennis", "golf"]),
    )
    .await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_contract(status, &body);
    assert_eq!(body["display_name"], "あたらしい");
    assert_eq!(body["acceptance_status"], "accepting");
    assert_eq!(body["recent_lesson_count"], 0);
    assert_eq!(coach_count(&app).await, 2);
    assert!(
        app.analytics.events().is_empty(),
        "本部の運営の操作なので行動イベントは発火しない"
    );
}

#[tokio::test]
async fn accepts_a_50_character_display_name() {
    let app = app().await;

    let (status, body) = post_coaches(
        &app.router,
        Some(HEADQUARTERS),
        request("new@example.com", &"あ".repeat(50), &["tennis"]),
    )
    .await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
}

#[tokio::test]
async fn coach_and_student_are_403_and_nothing_is_created() {
    let app = app().await;
    for token in [COACH, STUDENT] {
        let (status, body) = post_coaches(
            &app.router,
            Some(token),
            request("new@example.com", "あたらしい", &["tennis"]),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{token}: {body}");
        assert_contract(status, &body);
    }
    assert_eq!(coach_count(&app).await, 1);
}

#[tokio::test]
async fn no_token_is_401() {
    let app = app().await;

    let (status, body) = post_coaches(
        &app.router,
        None,
        request("new@example.com", "あたらしい", &["tennis"]),
    )
    .await;

    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    assert_contract(status, &body);
    assert_eq!(coach_count(&app).await, 1);
}

#[tokio::test]
async fn existing_email_is_409_email_already_registered_ignoring_case() {
    let app = app().await;
    // 同じコーチ・生徒・本部のメールアドレス、と大文字・小文字だけ違うもの
    for email in [
        "coach@example.com",
        "Coach@Example.com",
        "USER3@example.com",
        "user1@EXAMPLE.COM",
    ] {
        let (status, body) = post_coaches(
            &app.router,
            Some(HEADQUARTERS),
            request(email, "あたらしい", &["tennis"]),
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT, "{email}: {body}");
        assert_contract(status, &body);
        assert_eq!(body["code"], "email_already_registered", "{email}");
    }
    assert_eq!(coach_count(&app).await, 1, "何も増えない");
}

#[tokio::test]
async fn invalid_input_is_422_validation_failed_without_creating() {
    let app = app().await;
    let cases = [
        (
            "email の欠け",
            json!({ "display_name": "あたらしい", "sports": ["tennis"] }).to_string(),
        ),
        (
            "メールの形でない email",
            request("new", "あたらしい", &["tennis"]),
        ),
        (
            "0 文字の display_name",
            request("new@example.com", "", &["tennis"]),
        ),
        (
            "空白だけの display_name",
            request("new@example.com", "  ", &["tennis"]),
        ),
        (
            "51 文字の display_name",
            request("new@example.com", &"あ".repeat(51), &["tennis"]),
        ),
        (
            "空の sports",
            request("new@example.com", "あたらしい", &[]),
        ),
        (
            "同じ値の sports",
            request("new@example.com", "あたらしい", &["tennis", "tennis"]),
        ),
        (
            "Sport にない値の sports",
            request("new@example.com", "あたらしい", &["cricket"]),
        ),
        ("JSON でない本文", "{".to_string()),
    ];

    for (case, body) in cases {
        let (status, body) = post_coaches(&app.router, Some(HEADQUARTERS), body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{case}: {body}");
        assert_contract(status, &body);
        assert_eq!(body["code"], "validation_failed", "{case}");
    }
    assert_eq!(coach_count(&app).await, 1, "何も作らない");
    assert!(app.analytics.events().is_empty());
}
