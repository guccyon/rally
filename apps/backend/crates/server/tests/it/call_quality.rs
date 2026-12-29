//! 本部が通話品質の悪いレッスンを見つける 2 つの API（admin-web の `listCallQualitySessions`・`listCoachCallQuality`。Issue #1539・tk-87）を、
//! 保存先を Postgres にした組み立て（`server::router_with_postgres_and_video_call`）で通す。ルートが組み立てに入っていること、
//! API で開始・終了した Postgres のセッション（通話基盤の偽物が返す 4 つの値）から、埋め込んだ kpi.yaml の評価器がスコアを出して
//! 契約の形（`low_quality_threshold`・`limit`・`from`・`to`・各行の項目）で返すこと、通話中と本部が終わらせたセッションは
//! 一覧にもコーチ別の集計にも入らないこと、表示名が引けないとき `student_display_name` が null になること、省略時の期間（今日を含む 30 日）、
//! 31 日と 32 日の境目、コーチ・生徒が 403 になることを確かめる。
//! スコアの手計算の期待値は application の `tests/call_quality_score.rs`、並べ方・件数・期間の境目の細部は interface の
//! `tests/call_quality.rs`。
//!
//! Postgres が要るので既定では走らない（`#[ignore]`）。`DATABASE_URL` を設定して
//! `cargo test -p server --test it call_quality:: -- --include-ignored` で走らせる。
//!
//! 手計算: 損失率 2.5・ジッター 50・往復 250・切断 1 は 100 - 20 - 4 - 6 - 10 = 60。損失 0・ジッター 10・往復 50・切断 0 は 100。

use std::time::{Duration, SystemTime};

use application::{
    clock::SystemClock,
    identity::{
        RegisterAccount, RegisterAccountCommand, TokenClaims, TokenIssuer, account_id_uuid,
    },
    in_memory::{FixedVideoCallProvider, ManualClock, RecordingAnalyticsSink},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use domain::{
    catalog::Sport,
    identity::{AccountId, Role},
    live_lesson::ConnectionQuality,
};
use infra::{MockTokenService, PgAccountRepository};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

const HOUR: Duration = Duration::from_secs(3600);

/// 2026-11-01T00:00:00Z
fn nov1() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_793_491_200)
}

async fn send(router: &Router, request: Request<Body>) -> (StatusCode, Value) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

fn get(path: &str, token: &str) -> Request<Body> {
    Request::get(path)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap()
}

fn post_json(path: &str, token: &str, body: Value) -> Request<Body> {
    Request::post(path)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

/// アカウントを登録して ID とトークンを返す。契約にコーチ・本部の登録の操作がないので、ユースケースを直に呼ぶ。
async fn register(pool: &PgPool, email: &str, role: Role) -> (AccountId, String) {
    let sports = if role == Role::Headquarters {
        vec![]
    } else {
        vec![Sport::Tennis]
    };
    register_with_sports(pool, email, role, sports).await
}

/// スポーツ `sports` のアカウントを登録して ID とトークンを返す。
async fn register_with_sports(
    pool: &PgPool,
    email: &str,
    role: Role,
    sports: Vec<Sport>,
) -> (AccountId, String) {
    let account = RegisterAccount::new(
        PgAccountRepository::new(pool.clone()),
        RecordingAnalyticsSink::default(),
        SystemClock,
    )
    .execute(RegisterAccountCommand {
        email: email.to_string(),
        display_name: email.split('@').next().unwrap().to_string(),
        role,
        sports,
    })
    .await
    .unwrap();
    let token = MockTokenService
        .issue(TokenClaims {
            account_id: account.id(),
            role,
        })
        .into_string();
    (account.id(), token)
}

/// コーチ `coach` が `starts_at` から `ends_at` までの枠を公開し、生徒 `student` が予約して確定した予約の ID。
async fn confirmed_booking(
    router: &Router,
    coach: &str,
    student: &str,
    period: (&str, &str),
) -> Value {
    confirmed_booking_of_menu(router, coach, student, period, None).await
}

/// [`confirmed_booking`] の、枠にレッスンメニュー `lesson_menu_id`（あれば）を結びつけたもの（予約がメニューの写しを残す）。
async fn confirmed_booking_of_menu(
    router: &Router,
    coach: &str,
    student: &str,
    (starts_at, ends_at): (&str, &str),
    lesson_menu_id: Option<&str>,
) -> Value {
    let mut slot = json!({ "sport": "tennis", "starts_at": starts_at, "ends_at": ends_at });
    if let Some(lesson_menu_id) = lesson_menu_id {
        slot["lesson_menu_id"] = json!(lesson_menu_id);
    }
    let (status, slot) = send(router, post_json("/slots", coach, slot)).await;
    assert_eq!(status, StatusCode::CREATED, "{slot}");
    let (status, booking) = send(
        router,
        post_json(
            "/bookings",
            student,
            json!({ "slot_id": slot["slot_id"], "is_trial": true }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{booking}");
    let booking_id = booking["booking_id"].clone();
    let (status, body) = send(
        router,
        post_json(
            &format!("/bookings/{}/confirm", booking_id.as_str().unwrap()),
            student,
            json!({}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    booking_id
}

const PATH_SESSIONS: &str = "/headquarters/call-quality/sessions";
const PATH_COACHES: &str = "/headquarters/call-quality/coaches";

/// 通話基盤の偽物が終了時に返す値を `quality` にしたルーター（同じ保存先・時計を共有する）。
fn router_with_quality(
    pool: &PgPool,
    clock: &ManualClock,
    quality: (f64, u32, u32, u32),
) -> Router {
    server::router_with_postgres_and_video_call(
        pool.clone(),
        clock.clone(),
        RecordingAnalyticsSink::default(),
        FixedVideoCallProvider::new(
            ConnectionQuality::new(quality.0, quality.1, quality.2, quality.3).unwrap(),
        ),
    )
}

/// `booking` のセッションを `router` で `start`（UTC の時刻の時間数）に始める。
async fn start_session(
    router: &Router,
    clock: &ManualClock,
    token: &str,
    booking: &Value,
    hours: u64,
) -> String {
    clock.set(nov1() + HOUR * hours as u32);
    let (status, session) = send(
        router,
        post_json(
            "/live-lesson-sessions",
            token,
            json!({ "booking_id": booking }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{session}");
    session["session_id"].as_str().unwrap().to_string()
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn headquarters_reads_call_quality_from_postgres(pool: PgPool) {
    let (tanaka, tanaka_token) = register(&pool, "tanaka@example.com", Role::Coach).await;
    let (_, suzuki_token) = register(&pool, "suzuki@example.com", Role::Coach).await;
    let (taro, taro_token) = register(&pool, "taro@example.com", Role::Student).await;
    let (_, hanako_token) = register(&pool, "hanako@example.com", Role::Student).await;
    let (_, jiro_token) = register(&pool, "jiro@example.com", Role::Student).await;
    let (_, hq_token) = register(&pool, "hq@example.com", Role::Headquarters).await;
    let clock = ManualClock::new(nov1() - 24 * HOUR);
    let default_router = router_with_quality(&pool, &clock, (0.0, 10, 50, 0));
    let poor_router = router_with_quality(&pool, &clock, (2.5, 50, 250, 1));

    let slot = |from: &'static str, to: &'static str| (from, to);
    // A: たなか×たろう 10 時〜（60 点で終了）。B: たなか×はなこ 11 時〜（100 点で終了）
    // C: すずき×じろう 12 時〜（通話中のまま）。D: すずき×たろう 13 時〜（本部が終わらせる）
    let a = confirmed_booking(
        &default_router,
        &tanaka_token,
        &taro_token,
        slot("2026-11-01T10:00:00Z", "2026-11-01T11:00:00Z"),
    )
    .await;
    let b = confirmed_booking(
        &default_router,
        &tanaka_token,
        &hanako_token,
        slot("2026-11-01T11:00:00Z", "2026-11-01T12:00:00Z"),
    )
    .await;
    let c = confirmed_booking(
        &default_router,
        &suzuki_token,
        &jiro_token,
        slot("2026-11-01T12:00:00Z", "2026-11-01T13:00:00Z"),
    )
    .await;
    let d = confirmed_booking(
        &default_router,
        &suzuki_token,
        &taro_token,
        slot("2026-11-01T13:00:00Z", "2026-11-01T14:00:00Z"),
    )
    .await;

    let session_a = start_session(&poor_router, &clock, &taro_token, &a, 10).await;
    clock.set(nov1() + 10 * HOUR + Duration::from_secs(40 * 60));
    let (status, body) = send(
        &poor_router,
        post_json(
            &format!("/live-lesson-sessions/{session_a}/end"),
            &taro_token,
            json!({}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let session_b = start_session(&default_router, &clock, &hanako_token, &b, 11).await;
    clock.set(nov1() + 11 * HOUR + Duration::from_secs(30 * 60));
    let (status, body) = send(
        &default_router,
        post_json(
            &format!("/live-lesson-sessions/{session_b}/end"),
            &hanako_token,
            json!({}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let _open = start_session(&default_router, &clock, &jiro_token, &c, 12).await;
    let session_d = start_session(&default_router, &clock, &taro_token, &d, 13).await;
    clock.set(nov1() + 14 * HOUR + Duration::from_secs(30 * 60));
    let (status, body) = send(
        &default_router,
        post_json(
            &format!("/live-lesson-sessions/{session_d}/headquarters-end"),
            &hq_token,
            json!({}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // 今は 11/02 12:00（日本時間）
    clock.set(nov1() + 27 * HOUR);

    // 低い順の一覧。通話中（C）と本部が終わらせた（D）は入らない。契約の項目がそろう
    let (status, body) = send(
        &default_router,
        get(
            &format!("{PATH_SESSIONS}?from=2026-11-01&to=2026-11-01"),
            &hq_token,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["from"], "2026-11-01");
    assert_eq!(body["to"], "2026-11-01");
    assert_eq!(body["low_quality_threshold"], 80);
    assert_eq!(body["limit"], 100);
    assert_eq!(body["total_count"], 2, "{body}");
    assert_eq!(body["low_quality_count"], 1);
    let rows = body["sessions"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{body}");
    assert_eq!(rows[0]["session_id"], session_a);
    assert_eq!(rows[0]["booking_id"], a);
    assert_eq!(rows[0]["started_at"], "2026-11-01T10:00:00Z");
    assert_eq!(rows[0]["ended_at"], "2026-11-01T10:40:00Z");
    assert_eq!(rows[0]["duration_sec"], 2400);
    assert_eq!(rows[0]["coach_id"], account_id_uuid::format(tanaka));
    assert_eq!(rows[0]["coach_display_name"], "tanaka");
    assert_eq!(rows[0]["student_display_name"], "taro");
    assert_eq!(rows[0]["participant_count"], 1);
    assert_eq!(rows[0]["packet_loss_rate"].as_f64(), Some(2.5));
    assert_eq!(rows[0]["jitter_ms"].as_f64(), Some(50.0));
    assert_eq!(rows[0]["round_trip_ms"].as_f64(), Some(250.0));
    assert_eq!(rows[0]["disconnect_count"], 1);
    assert_eq!(rows[0]["score"].as_i64(), Some(60));
    assert_eq!(rows[0]["is_low_quality"], true);
    assert_eq!(rows[1]["session_id"], session_b);
    assert_eq!(rows[1]["score"].as_i64(), Some(100));
    assert_eq!(rows[1]["is_low_quality"], false);

    // コーチ別: たなかだけ（すずきは対象のセッションが 0 件なので載せない）。平均は (60+100)/2
    let (status, body) = send(
        &default_router,
        get(
            &format!("{PATH_COACHES}?from=2026-11-01&to=2026-11-01"),
            &hq_token,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["low_quality_threshold"], 80);
    assert_eq!(body["from"], "2026-11-01");
    assert_eq!(body["to"], "2026-11-01");
    assert_eq!(body["coaches"].as_array().unwrap().len(), 1, "{body}");
    let coach = &body["coaches"][0];
    assert_eq!(coach["coach_id"], account_id_uuid::format(tanaka));
    assert_eq!(coach["coach_display_name"], "tanaka");
    assert_eq!(coach["session_count"], 2);
    assert_eq!(coach["average_score"].as_f64(), Some(80.0));
    assert_eq!(coach["low_quality_count"], 1);
    assert_eq!(coach["low_quality_rate"].as_f64(), Some(0.5));

    // 省略時の期間は今日（日本時間 11/02）を含む 30 日
    for path in [PATH_SESSIONS, PATH_COACHES] {
        let (status, body) = send(&default_router, get(path, &hq_token)).await;
        assert_eq!(status, StatusCode::OK, "{path}: {body}");
        assert_eq!(body["from"], "2026-10-04", "{path}");
        assert_eq!(body["to"], "2026-11-02", "{path}");
    }
    let (_, body) = send(&default_router, get(PATH_SESSIONS, &hq_token)).await;
    assert_eq!(body["total_count"], 2, "{body}");

    // 31 日は 200、32 日は 422
    for path in [PATH_SESSIONS, PATH_COACHES] {
        let (status, body) = send(
            &default_router,
            get(&format!("{path}?from=2026-10-01&to=2026-10-31"), &hq_token),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{path}: {body}");
        let (status, body) = send(
            &default_router,
            get(&format!("{path}?from=2026-10-01&to=2026-11-01"), &hq_token),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{path}: {body}");
        assert_eq!(body["code"], "validation_failed");
        // コーチ・生徒は 403
        for token in [&tanaka_token, &taro_token] {
            let (status, body) = send(
                &default_router,
                get(&format!("{path}?from=2026-11-01&to=2026-11-01"), token),
            )
            .await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{path}: {body}");
        }
    }

    // 生徒のアカウントが引けなくなったら、代表の生徒の表示名は null（一覧は出る）
    let mut connection = pool.acquire().await.unwrap();
    sqlx::query("SET session_replication_role = replica")
        .execute(&mut *connection)
        .await
        .unwrap();
    sqlx::query("DELETE FROM identity.accounts WHERE account_id = $1::uuid")
        .bind(account_id_uuid::format(taro))
        .execute(&mut *connection)
        .await
        .unwrap();
    sqlx::query("RESET session_replication_role")
        .execute(&mut *connection)
        .await
        .unwrap();
    drop(connection);
    let (status, body) = send(
        &default_router,
        get(
            &format!("{PATH_SESSIONS}?from=2026-11-01&to=2026-11-01"),
            &hq_token,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["sessions"][0]["session_id"], session_a);
    assert_eq!(
        body["sessions"][0].get("student_display_name"),
        Some(&Value::Null),
        "{body}"
    );
    assert_eq!(body["sessions"][0]["coach_display_name"], "tanaka");
}
