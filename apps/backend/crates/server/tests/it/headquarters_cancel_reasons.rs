//! 本部が、生徒のキャンセルの理由（5 つの値と「そのほか」の一言）を、Postgres に直に入れた予約から読めること
//! （tk-110。設計書 7 章の手順 2「読む版」。書く版 tk-111 より先に、値を読めるサーバーを出す）を、保存先を Postgres にした
//! 組み立て（`server::router_with_postgres`）で確かめる。生徒の `POST /bookings/{id}/cancel` はまだ本文を読まないので、
//! 理由と一言は `scheduling.bookings` の列へ SQL で直に入れる。
//!
//! 一覧（`listCancelledBookings`）の `cancel_reason`・`cancel_reason_note`、クエリ `cancel_reason`（各理由・`none`・
//! `coach_leave`。不正な値は 422）、予約の詳細（`getBooking`）の `status_changes` の `cancel_reason_note`、
//! `cancel_reason` が NULL の古い本部のお休みのキャンセルが `coach_leave` に入り `none` に入らないこと、生徒とコーチの
//! 応答に 5 つの理由も一言も出ないことを確かめる。
//!
//! Postgres が要るので既定では走らない（`#[ignore]`）。`DATABASE_URL` を設定して
//! `cargo test -p server --test it headquarters_cancel_reasons:: -- --include-ignored` で走らせる。

use std::time::{Duration, SystemTime};

use application::{
    clock::SystemClock,
    identity::{
        RegisterAccount, RegisterAccountCommand, TokenClaims, TokenIssuer, account_id_uuid,
    },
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

/// 予約 `booking_id` の理由と一言を直に書く（古い版のアプリ・書く版が残すのと同じ列）。
async fn put_reason(pool: &PgPool, booking_id: &str, reason: Option<&str>, note: Option<&str>) {
    let result = sqlx::query(
        "UPDATE scheduling.bookings SET cancel_reason = $2, cancel_reason_note = $3
         WHERE booking_id = $1::uuid",
    )
    .bind(booking_id)
    .bind(reason)
    .bind(note)
    .execute(pool)
    .await
    .unwrap();
    assert_eq!(result.rows_affected(), 1, "{booking_id}");
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn headquarters_reads_the_five_reasons_the_note_and_the_old_coach_leave_from_postgres(
    pool: PgPool,
) {
    let (tanaka_id, tanaka_token) = register(&pool, "tanaka@example.com", Role::Coach).await;
    let (ito, ito_token) = register(&pool, "ito@example.com", Role::Coach).await;
    let (taro, taro_token) = register(&pool, "taro@example.com", Role::Student).await;
    let (_, hq_token) = register(&pool, "hq@example.com", Role::Headquarters).await;
    let clock = ManualClock::new(clock_at(0));
    let router = server::router_with_postgres(
        pool.clone(),
        clock.clone(),
        RecordingAnalyticsSink::default(),
    );
    subscribe(&router, &taro_token).await;
    let tanaka = account_id_uuid::format(tanaka_id);
    let ito = account_id_uuid::format(ito);
    let taro = account_id_uuid::format(taro);

    // 8 つの枠（11 月 20 日〜。どれもコーチ「いとう」。8 つ目だけ「たなか」で、11 月 10 日のお休みに入れる）を生徒が予約する
    let mut ids: Vec<String> = Vec::new();
    for day in 0..8u32 {
        let (coach, date) = if day == 7 {
            (&tanaka_token, "2026-11-10".to_string())
        } else {
            (&ito_token, format!("2026-11-{:02}", 20 + day))
        };
        let (status, slot) = send(
            &router,
            post_json(
                "/slots",
                coach,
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
            &router,
            post_json(
                "/bookings",
                &taro_token,
                json!({ "slot_id": slot["slot_id"], "is_trial": false }),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{booking}");
        ids.push(booking["booking_id"].as_str().unwrap().to_string());
    }

    // 0〜6 は生徒が 1 時間ずつずらしてキャンセルする（今の POST /bookings/{id}/cancel は本文を読まない）
    for (i, id) in ids.iter().take(7).enumerate() {
        clock.set(clock_at(1 + i as u64));
        let (status, body) = send(
            &router,
            post_json(&format!("/bookings/{id}/cancel"), &taro_token, json!({})),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        // 生徒への応答に、理由も一言も出ない
        assert_no_reason(&body);
    }
    // 7 はお休みで本部がキャンセルする（いちばん新しい）
    clock.set(clock_at(9));
    let (status, result) = send(
        &router,
        post_json(
            &format!("/coaches/{tanaka}/leaves"),
            &hq_token,
            json!({
                "from": "2026-11-10",
                "to": "2026-11-16",
                "note": "ご迷惑をおかけします。",
                "expected_booking_ids": [ids[7]],
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{result}");

    // DB に 5 つの値と一言を直に入れる。6: 理由なし（NULL のまま）。5: 一言のない「そのほか」。
    // 7: 古いお休みのキャンセル（本部がキャンセルし、cancel_reason の列は NULL。結びつきはお休みの記録の側にだけある）
    for (id, reason, note) in [
        (&ids[0], "schedule_conflict", None),
        (&ids[1], "illness_or_injury", None),
        (&ids[2], "coach_mismatch", None),
        (&ids[3], "app_trouble", None),
        (&ids[4], "other", Some(NOTE)),
        (&ids[5], "other", None),
    ] {
        put_reason(&pool, id, Some(reason), note).await;
    }
    put_reason(&pool, &ids[7], None, None).await;
    let stored: (Option<String>, Option<String>) = sqlx::query_as(
        "SELECT cancelled_by, cancel_reason FROM scheduling.bookings WHERE booking_id = $1::uuid",
    )
    .bind(&ids[7])
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        stored,
        (Some("headquarters".to_string()), None),
        "前提: 古いお休みのキャンセルは本部のキャンセルで理由の列が NULL"
    );
    clock.set(clock_at(24));

    // --- 一覧: 理由の列と一言（キャンセルの新しい順。8 件） ---
    let (status, body) = send(&router, get("/bookings/cancelled", &hq_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let newest_first: Vec<String> = ids.iter().rev().cloned().collect();
    assert_eq!(listed_ids(&body), newest_first, "{body}");
    for (i, reason) in [
        (0, "schedule_conflict"),
        (1, "illness_or_injury"),
        (2, "coach_mismatch"),
        (3, "app_trouble"),
        (4, "other"),
        (5, "other"),
    ] {
        let r = row(&body, &ids[i]);
        assert_eq!(r["cancel_reason"], reason, "{i}: {r}");
        assert_eq!(r["cancelled_by"], "student", "{i}: {r}");
        if i == 4 {
            assert_eq!(r["cancel_reason_note"], NOTE, "{r}");
        } else {
            assert!(
                r.get("cancel_reason_note").is_none(),
                "{i}: 一言がなければ欄を省く: {r}"
            );
        }
    }
    let none = row(&body, &ids[6]);
    assert_eq!(none["cancel_reason"], Value::Null, "{none}");
    assert!(none.get("cancel_reason_note").is_none(), "{none}");
    let leave = row(&body, &ids[7]);
    assert_eq!(leave["cancelled_by"], "headquarters", "{leave}");
    assert_eq!(
        leave["cancel_reason"], "coach_leave",
        "cancel_reason の列が NULL の古いお休みのキャンセルは、お休みを戻して coach_leave: {leave}"
    );
    assert!(leave.get("cancel_reason_note").is_none(), "{leave}");

    // --- 一覧の絞り込み ---
    let filtered = |query: String| {
        let router = router.clone();
        let hq_token = hq_token.clone();
        async move {
            let (status, body) = send(
                &router,
                get(&format!("/bookings/cancelled?{query}"), &hq_token),
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{query}: {body}");
            listed_ids(&body)
        }
    };
    for (reason, expected) in [
        ("schedule_conflict", vec![&ids[0]]),
        ("illness_or_injury", vec![&ids[1]]),
        ("coach_mismatch", vec![&ids[2]]),
        ("app_trouble", vec![&ids[3]]),
        ("other", vec![&ids[5], &ids[4]]),
        // 理由の記録がないのは 6 だけ。古いお休み（7）は理由の列が NULL でも none に入らない
        ("none", vec![&ids[6]]),
        ("coach_leave", vec![&ids[7]]),
    ] {
        let got = filtered(format!("cancel_reason={reason}")).await;
        assert_eq!(
            got,
            expected.into_iter().cloned().collect::<Vec<_>>(),
            "cancel_reason={reason}"
        );
    }
    // 別の条件と組み合わせられる（期間・コーチ・生徒・キャンセルした人）
    assert_eq!(
        filtered(format!("cancel_reason=coach_leave&coach_id={tanaka}")).await,
        vec![ids[7].clone()]
    );
    assert_eq!(
        filtered(format!("cancel_reason=coach_leave&coach_id={ito}")).await,
        Vec::<String>::new()
    );
    assert_eq!(
        filtered(format!("cancel_reason=none&coach_id={tanaka}")).await,
        Vec::<String>::new(),
        "お休みのキャンセルは none に入らない"
    );
    assert_eq!(
        filtered(format!(
            "cancel_reason=other&student_id={taro}&cancelled_by=student"
        ))
        .await,
        vec![ids[5].clone(), ids[4].clone()]
    );
    assert_eq!(
        filtered("cancel_reason=coach_leave&cancelled_by=student".to_string()).await,
        Vec::<String>::new()
    );
    assert_eq!(
        filtered("cancel_reason=other&from=2026-10-27&to=2026-10-27".to_string()).await,
        Vec::<String>::new(),
        "期間の外のキャンセルは理由が合っても出ない"
    );

    // --- 不正なクエリは 422 ---
    for value in ["bogus", "Other", "NONE", "", "student"] {
        let (status, body) = send(
            &router,
            get(
                &format!("/bookings/cancelled?cancel_reason={value}"),
                &hq_token,
            ),
        )
        .await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{value:?}: {body}"
        );
        assert_eq!(body["code"], "validation_failed", "{value:?}: {body}");
    }

    // --- 詳細: status_changes の cancelled に理由と一言 ---
    let detail = |id: String| {
        let router = router.clone();
        let hq_token = hq_token.clone();
        async move {
            let (status, body) = send(&router, get(&format!("/bookings/{id}"), &hq_token)).await;
            assert_eq!(status, StatusCode::OK, "{body}");
            body["status_changes"]
                .as_array()
                .unwrap()
                .iter()
                .find(|change| change["status"] == "cancelled")
                .unwrap_or_else(|| panic!("キャンセルの記録がない: {body}"))
                .clone()
        }
    };
    for (i, reason) in [
        (0, "schedule_conflict"),
        (1, "illness_or_injury"),
        (2, "coach_mismatch"),
        (3, "app_trouble"),
        (4, "other"),
        (5, "other"),
    ] {
        let change = detail(ids[i].clone()).await;
        assert_eq!(change["cancel_reason"], reason, "{i}: {change}");
        assert!(change["coach_leave"].is_null(), "{i}: {change}");
        if i == 4 {
            assert_eq!(change["cancel_reason_note"], NOTE, "{change}");
        } else {
            assert!(change.get("cancel_reason_note").is_none(), "{i}: {change}");
        }
    }
    let change = detail(ids[6].clone()).await;
    assert_eq!(change["cancel_reason"], Value::Null, "{change}");
    assert!(change.get("cancel_reason_note").is_none(), "{change}");
    // 古いお休みのキャンセルは今までどおり（getBooking のお休みの記録）
    let change = detail(ids[7].clone()).await;
    assert_eq!(change["cancel_reason"], "coach_leave", "{change}");
    assert_eq!(
        change["coach_leave"]["note"], "ご迷惑をおかけします。",
        "{change}"
    );
    assert!(change.get("cancel_reason_note").is_none(), "{change}");

    // --- 本部以外は 403（絞り込み付きでも） ---
    for token in [&tanaka_token, &taro_token] {
        let (status, body) = send(
            &router,
            get("/bookings/cancelled?cancel_reason=other", token),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    }

    // --- 生徒とコーチの応答に、5 つの理由も一言も出ない ---
    let (status, mine) = send(&router, get("/bookings/me", &taro_token)).await;
    assert_eq!(status, StatusCode::OK, "{mine}");
    assert!(
        mine.to_string().contains(&ids[4]),
        "前提: 生徒の一覧にキャンセルした予約が載っている: {mine}"
    );
    assert_no_reason(&mine);
    for coach_token in [&ito_token, &tanaka_token] {
        let (status, theirs) = send(
            &router,
            get(
                "/coaches/me/bookings?from=2026-11-01&to=2026-11-30",
                coach_token,
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{theirs}");
        assert_no_reason(&theirs);
    }
}

/// 生徒・コーチ向けの応答に、5 つの理由の値・理由の欄・一言が出ていない。
fn assert_no_reason(body: &Value) {
    let text = body.to_string();
    for forbidden in [
        "schedule_conflict",
        "illness_or_injury",
        "coach_mismatch",
        "app_trouble",
        "cancel_reason_note",
        NOTE,
    ] {
        assert!(!text.contains(forbidden), "{forbidden} が出ている: {body}");
    }
    assert!(
        !text.contains("\"cancel_reason\":\"other\""),
        "other が出ている: {body}"
    );
}
