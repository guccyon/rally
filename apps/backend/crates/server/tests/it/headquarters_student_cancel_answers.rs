//! 生徒が `POST /bookings/{id}/cancel` に付けた理由と一言（tk-111。設計書 7 章の手順 3「書く版」）が、保存先を Postgres にした
//! 組み立て（`server::router_with_postgres`）で保存され、本部の一覧（`listCancelledBookings`）の `cancel_reason` と、
//! 予約の詳細（`getBooking`）の `status_changes` の `cancel_reason_note` から読めることを確かめる。
//! 5 つの理由・「そのほか」の一言・答えなし・空白だけの一言（一言なし）を実際に生徒の経路で書き、理由で絞った一覧にも出ること、
//! 付けられない値（422）のときは予約がキャンセルされず一覧にも出ないこと、生徒とコーチの応答には理由も一言も出ないことを見る。
//! 読む側の細かい確かめは `headquarters_cancel_reasons`（SQL で直に入れた行）が受け持つので、ここは書く経路から読む経路までを通す。
//!
//! Postgres が要るので既定では走らない（`#[ignore]`）。`DATABASE_URL` を設定して
//! `cargo test -p server --test it headquarters_student_cancel_answers:: -- --include-ignored` で走らせる。

use std::time::{Duration, SystemTime};

use application::{
    clock::SystemClock,
    identity::{RegisterAccount, RegisterAccountCommand, TokenClaims, TokenIssuer},
    in_memory::{ManualClock, RecordingAnalyticsSink},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use domain::{
    catalog::Sport,
    identity::{AccountId, Role},
};
use infra::{MockTokenService, PgAccountRepository};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

/// 2026-10-26T00:00:00Z（日本時間の 10 月 26 日 9 時）
const NOW: Duration = Duration::from_secs(1_792_972_800);
const HOUR: Duration = Duration::from_secs(3600);

fn at(offset: Duration) -> SystemTime {
    SystemTime::UNIX_EPOCH + NOW + offset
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

/// 提供スポーツ（生徒ならスポーツ）`sports` のアカウントを登録して ID とトークンを返す。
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

const NOTE: &str = "引っ越しで通えなくなりました。これまでありがとうございました。";

/// 日本時間の 10 月 26 日 9 時から `hours` 時間後
fn clock_at(hours: u64) -> SystemTime {
    at(HOUR * hours as u32)
}

async fn subscribe(router: &Router, token: &str) {
    let (status, body) = send(
        router,
        post_json(
            "/subscriptions",
            token,
            json!({ "sport": "tennis", "payment_method_token": "tok_mock" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

/// 一覧の `booking_id` を並びのまま。
fn listed_ids(body: &Value) -> Vec<String> {
    body["bookings"]
        .as_array()
        .unwrap_or_else(|| panic!("bookings が配列でない: {body}"))
        .iter()
        .map(|row| row["booking_id"].as_str().unwrap().to_string())
        .collect()
}

fn row<'a>(body: &'a Value, booking_id: &str) -> &'a Value {
    body["bookings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["booking_id"] == booking_id)
        .unwrap_or_else(|| panic!("{booking_id} が一覧にない: {body}"))
}

async fn create_slot_and_book(
    router: &Router,
    coach_token: &str,
    student_token: &str,
    day: u32,
) -> String {
    let date = format!("2026-11-{:02}", 20 + day);
    let (status, slot) = send(
        router,
        post_json(
            "/slots",
            coach_token,
            json!({
                "sport": "tennis",
                "starts_at": format!("{date}T01:00:00Z"),
                "ends_at": format!("{date}T02:00:00Z"),
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{slot}");
    let (status, booking) = send(
        router,
        post_json(
            "/bookings",
            student_token,
            json!({ "slot_id": slot["slot_id"], "is_trial": false }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{booking}");
    booking["booking_id"].as_str().unwrap().to_string()
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn headquarters_reads_the_reasons_and_notes_students_gave_when_cancelling_from_postgres(
    pool: PgPool,
) {
    let (_, ito_token) = register(&pool, "ito@example.com", Role::Coach).await;
    let (_, taro_token) = register(&pool, "taro@example.com", Role::Student).await;
    let (_, hq_token) = register(&pool, "hq@example.com", Role::Headquarters).await;
    let clock = ManualClock::new(clock_at(0));
    let router = server::router_with_postgres(
        pool.clone(),
        clock.clone(),
        RecordingAnalyticsSink::default(),
    );
    subscribe(&router, &taro_token).await;

    // 9 つの予約。0〜3: 4 つの理由、4: そのほか＋一言、5: そのほか（一言なし）、6: 答えなし（本文なし）、
    // 7: そのほか＋空白だけの一言、8: 付けられない理由（422 でキャンセルされない）
    let mut ids = Vec::new();
    for day in 0..9 {
        ids.push(create_slot_and_book(&router, &ito_token, &taro_token, day).await);
    }
    let answers: [Option<Value>; 8] = [
        Some(json!({ "cancel_reason": "schedule_conflict" })),
        Some(json!({ "cancel_reason": "illness_or_injury" })),
        Some(json!({ "cancel_reason": "coach_mismatch" })),
        Some(json!({ "cancel_reason": "app_trouble" })),
        Some(json!({ "cancel_reason": "other", "cancel_reason_note": format!(" {NOTE}\n") })),
        Some(json!({ "cancel_reason": "other" })),
        None,
        Some(json!({ "cancel_reason": "other", "cancel_reason_note": "  \n　" })),
    ];
    for (i, answer) in answers.iter().enumerate() {
        clock.set(clock_at(1 + i as u64));
        let path = format!("/bookings/{}/cancel", ids[i]);
        let request = match answer {
            Some(body) => post_json(&path, &taro_token, body.clone()),
            None => Request::post(&path)
                .header(header::AUTHORIZATION, format!("Bearer {taro_token}"))
                .body(Body::empty())
                .unwrap(),
        };
        let (status, body) = send(&router, request).await;
        assert_eq!(status, StatusCode::OK, "{i}: {body}");
        assert_eq!(body["status"], "cancelled", "{i}: {body}");
        // 生徒への応答に、理由も一言も出ない
        assert_no_answer_shown(&body);
    }
    // 付けられない理由は 422。キャンセルされない
    clock.set(clock_at(10));
    let (status, body) = send(
        &router,
        post_json(
            &format!("/bookings/{}/cancel", ids[8]),
            &taro_token,
            json!({ "cancel_reason": "coach_leave" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["code"], "validation_failed", "{body}");
    clock.set(clock_at(24));

    // --- 一覧: 付けた理由が出る（キャンセルの新しい順。422 の予約は出ない） ---
    let (status, list) = send(&router, get("/bookings/cancelled", &hq_token)).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    let newest_first: Vec<String> = ids[..8].iter().rev().cloned().collect();
    assert_eq!(listed_ids(&list), newest_first, "{list}");
    for (i, reason) in [
        (0, "schedule_conflict"),
        (1, "illness_or_injury"),
        (2, "coach_mismatch"),
        (3, "app_trouble"),
        (4, "other"),
        (5, "other"),
        (7, "other"),
    ] {
        let r = row(&list, &ids[i]);
        assert_eq!(r["cancel_reason"], reason, "{i}: {r}");
        assert_eq!(r["cancelled_by"], "student", "{i}: {r}");
        if i == 4 {
            assert_eq!(r["cancel_reason_note"], NOTE, "前後の空白は除いて残る: {r}");
        } else {
            assert!(r.get("cancel_reason_note").is_none(), "{i}: 一言なし: {r}");
        }
    }
    let unanswered = row(&list, &ids[6]);
    assert_eq!(unanswered["cancel_reason"], Value::Null, "{unanswered}");
    assert!(
        unanswered.get("cancel_reason_note").is_none(),
        "{unanswered}"
    );

    // --- 理由で絞った一覧にも出る ---
    for (query, expected) in [
        ("schedule_conflict", vec![&ids[0]]),
        ("illness_or_injury", vec![&ids[1]]),
        ("coach_mismatch", vec![&ids[2]]),
        ("app_trouble", vec![&ids[3]]),
        ("other", vec![&ids[7], &ids[5], &ids[4]]),
        ("none", vec![&ids[6]]),
        ("coach_leave", vec![]),
    ] {
        let (status, body) = send(
            &router,
            get(
                &format!("/bookings/cancelled?cancel_reason={query}"),
                &hq_token,
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{query}: {body}");
        assert_eq!(
            listed_ids(&body),
            expected.into_iter().cloned().collect::<Vec<_>>(),
            "cancel_reason={query}"
        );
    }

    // --- 詳細: キャンセルの記録に理由と一言 ---
    for (i, reason, note) in [
        (0, json!("schedule_conflict"), None),
        (4, json!("other"), Some(NOTE)),
        (5, json!("other"), None),
        (6, Value::Null, None),
        (7, json!("other"), None),
    ] {
        let (status, body) = send(&router, get(&format!("/bookings/{}", ids[i]), &hq_token)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let change = body["status_changes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|change| change["status"] == "cancelled")
            .unwrap_or_else(|| panic!("キャンセルの記録がない: {body}"));
        assert_eq!(change["cancel_reason"], reason, "{i}: {change}");
        match note {
            Some(note) => assert_eq!(change["cancel_reason_note"], note, "{i}: {change}"),
            None => assert!(change.get("cancel_reason_note").is_none(), "{i}: {change}"),
        }
    }
    // 422 の予約はキャンセルされておらず、理由も残っていない
    let (status, body) = send(&router, get(&format!("/bookings/{}", ids[8]), &hq_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["booking"]["status"], "pending", "{body}");
    let stored: (Option<String>, Option<String>) = sqlx::query_as(
        "SELECT cancel_reason, cancel_reason_note FROM scheduling.bookings WHERE booking_id = $1::uuid",
    )
    .bind(&ids[8])
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, (None, None));

    // --- 生徒の応答に、理由も一言も出ない ---
    let (status, mine) = send(&router, get("/bookings/me", &taro_token)).await;
    assert_eq!(status, StatusCode::OK, "{mine}");
    assert!(
        mine.to_string().contains(&ids[4]),
        "前提: 載っている: {mine}"
    );
    assert_no_answer_shown(&mine);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn cancelling_without_an_answer_from_postgres_stays_without_a_reason(pool: PgPool) {
    let (_, ito_token) = register(&pool, "ito@example.com", Role::Coach).await;
    let (_, taro_token) = register(&pool, "taro@example.com", Role::Student).await;
    let (_, hq_token) = register(&pool, "hq@example.com", Role::Headquarters).await;
    let clock = ManualClock::new(clock_at(0));
    let router =
        server::router_with_postgres(pool, clock.clone(), RecordingAnalyticsSink::default());
    subscribe(&router, &taro_token).await;
    let id = create_slot_and_book(&router, &ito_token, &taro_token, 0).await;
    clock.set(clock_at(1));

    // 本文なし・Content-Type なし。古い版のアプリ（`reason` だけ）も同じ
    let (status, body) = send(
        &router,
        Request::post(format!("/bookings/{id}/cancel"))
            .header(header::AUTHORIZATION, format!("Bearer {taro_token}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    clock.set(clock_at(24));

    let (status, list) = send(&router, get("/bookings/cancelled", &hq_token)).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    let r = row(&list, &id);
    assert_eq!(r["cancel_reason"], Value::Null, "{r}");
    assert!(r.get("cancel_reason_note").is_none(), "{r}");
    let (status, list) = send(
        &router,
        get("/bookings/cancelled?cancel_reason=none", &hq_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(listed_ids(&list), vec![id]);
}

/// 生徒向けの応答に、理由の値・理由の欄・一言が出ていない。
fn assert_no_answer_shown(body: &Value) {
    let text = body.to_string();
    for forbidden in [
        "schedule_conflict",
        "illness_or_injury",
        "coach_mismatch",
        "app_trouble",
        "cancel_reason",
        NOTE,
    ] {
        assert!(!text.contains(forbidden), "{forbidden} が出ている: {body}");
    }
}
