//! 本部が `registerCoach`（`POST /coaches`）で登録したコーチを、保存先を Postgres にした組み立て
//! （`server::router_with_postgres`）で使えること（K-0142）。本部の `listCoaches`（`GET /coaches`）にそのコーチの
//! `coach_id` が載り、そのコーチのトークンで提供スポーツ（tennis）の `createMyLessonMenu` が成功すること。入力の検査・
//! 権限・重複の細かい検査は interface の `tests/coach_registrations.rs`。
//!
//! Postgres が要るので既定では走らない（`#[ignore]`）。`DATABASE_URL` を設定して
//! `cargo test -p server --test it coach_registrations:: -- --include-ignored` で走らせる。

use std::time::{Duration, SystemTime};

use application::{
    identity::{
        RegisterAccount, RegisterAccountCommand, TokenClaims, TokenIssuer, account_id_uuid,
    },
    in_memory::{FixedClock, RecordingAnalyticsSink},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use domain::identity::Role;
use infra::{MockTokenService, PgAccountRepository};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

/// 2026-10-26T00:00:00Z
const NOW: Duration = Duration::from_secs(1_792_972_800);

async fn send(
    router: &Router,
    method: &str,
    path: &str,
    token: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

/// 本部のアカウントを作ってトークンを返す（運用コマンドの代わりに、ユースケースを直に呼ぶ）。
async fn headquarters_token(pool: &PgPool) -> String {
    let account = RegisterAccount::new(
        PgAccountRepository::new(pool.clone()),
        RecordingAnalyticsSink::default(),
        FixedClock(SystemTime::UNIX_EPOCH + NOW),
    )
    .execute(RegisterAccountCommand {
        email: "headquarters@example.com".to_string(),
        display_name: "本部".to_string(),
        role: Role::Headquarters,
        sports: vec![],
    })
    .await
    .unwrap();
    MockTokenService
        .issue(TokenClaims {
            account_id: account.id(),
            role: Role::Headquarters,
        })
        .into_string()
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn registered_coach_is_listed_and_can_create_a_menu_for_the_offered_sport(pool: PgPool) {
    let headquarters = headquarters_token(&pool).await;
    let router = server::router_with_postgres(
        pool,
        FixedClock(SystemTime::UNIX_EPOCH + NOW),
        RecordingAnalyticsSink::default(),
    );

    let (status, registered) = send(
        &router,
        "POST",
        "/coaches",
        &headquarters,
        Some(json!({
            "email": "new-coach@example.com",
            "display_name": "あたらしいコーチ",
            "sports": ["tennis"],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{registered}");
    let coach_id = registered["coach_id"].as_str().unwrap().to_string();

    // 本部の一覧に載る
    let (status, list) = send(&router, "GET", "/coaches", &headquarters, None).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    let ids: Vec<&str> = list["coaches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|coach| coach["coach_id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&coach_id.as_str()), "{ids:?}");

    // そのコーチのトークンで、提供スポーツのレッスンメニューを作れる
    let coach = MockTokenService
        .issue(TokenClaims {
            account_id: account_id_uuid::parse(&coach_id).unwrap(),
            role: Role::Coach,
        })
        .into_string();
    let (status, menu) = send(
        &router,
        "POST",
        "/coaches/me/lesson-menus",
        &coach,
        Some(json!({
            "sport": "tennis",
            "lesson_type": "async_lesson",
            "name": "フォームの添削",
        })),
    )
    .await;
    assert!(status.is_success(), "{status}: {menu}");
}
