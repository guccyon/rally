//! 本部が事業の KPI を見る（admin-web の `getBusinessKpis`。`GET /business-kpis`）ことを、組み立て済みのルーター
//! （`server::router_at`。メモリの保存先と行動イベントの記録）で通す。実装より先に書いた受け入れの試験（t-233。ADR 0017 の c5）。
//! ルートが組み立てに入るまでは 404 で落ちる。
//!
//! 確かめること:
//! - 行動イベントを 1 件も発火していなければ、6 指標の今の期間も前の期間も `no_population`（指標は省かれない）
//! - API を通して行動イベントを発火させる（枠の公開・予約の確定・キャンセル）と、同じ記録から読み戻した指標に値が出る
//!   （`slot_fill_rate`。staging の合成シードの代わりの確認）。期待する値は kpi.yaml の式から手で数えた数
//! - 本部以外は 403、トークンが無ければ 401
//!
//! 入力はこのファイルの中の固定の値と固定の時計だけ（K-0186）。契約の形・値なしの理由・読み出しの失敗の細かい検査は
//! interface の `tests/it/business_kpis.rs`。

use std::time::{Duration, SystemTime};

use application::{
    identity::{TokenClaims, TokenIssuer},
    in_memory::ManualClock,
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use domain::identity::{AccountId, Role};
use infra::MockTokenService;
use serde_json::{Value, json};
use tower::ServiceExt;

/// 2026-11-14T00:00:00Z
const START: u64 = 1_794_614_400;
/// 2026-11-16T00:00:00Z（枠の開始 11/15 のあと。集計する時刻）
const COMPUTED_AT: u64 = 1_794_787_200;

fn at(secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
}

async fn send(router: &Router, request: Request<Body>) -> (StatusCode, Value) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

fn post_json(path: &str, token: Option<&str>, body: Value) -> Request<Body> {
    let mut request = Request::post(path).header(header::CONTENT_TYPE, "application/json");
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    request.body(Body::from(body.to_string())).unwrap()
}

fn get(token: Option<&str>) -> Request<Body> {
    let mut request = Request::get("/business-kpis");
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    request.body(Body::empty()).unwrap()
}

fn token(id: u128, role: Role) -> String {
    MockTokenService
        .issue(TokenClaims {
            account_id: AccountId::from_u128(id),
            role,
        })
        .into_string()
}

async fn register(router: &Router, email: &str) -> String {
    let (status, body) = send(
        router,
        post_json(
            "/accounts",
            None,
            json!({ "email": email, "display_name": "たろう", "sport": "tennis" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["access_token"].as_str().unwrap().to_string()
}

/// コーチが開始 `starts_at`（RFC 3339）から 1 時間の枠を公開して、枠の ID を返す。
async fn publish(router: &Router, coach: &str, starts_at: &str, ends_at: &str) -> String {
    let (status, slot) = send(
        router,
        post_json(
            "/slots",
            Some(coach),
            json!({ "sport": "tennis", "starts_at": starts_at, "ends_at": ends_at }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{slot}");
    slot["slot_id"].as_str().unwrap().to_string()
}

/// 生徒が枠を予約して確定し、予約の ID を返す。
async fn book_and_confirm(router: &Router, student: &str, slot_id: &str) -> String {
    let (status, booking) = send(
        router,
        post_json(
            "/bookings",
            Some(student),
            json!({ "slot_id": slot_id, "is_trial": false }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{booking}");
    let booking_id = booking["booking_id"].as_str().unwrap().to_string();
    let (status, confirmed) = send(
        router,
        post_json(
            &format!("/bookings/{booking_id}/confirm"),
            Some(student),
            json!({}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{confirmed}");
    booking_id
}

/// RFC 3339 の時刻が `expected`（秒まで。例 `2026-11-16T00:00:00`）で始まる（UTC の `Z` でも `+00:00` でも通す）。
fn assert_starts_with(value: &Value, expected: &str, what: &str) {
    let actual = value.as_str().unwrap_or_else(|| panic!("{what}: 文字列でない: {value}"));
    assert!(
        actual.starts_with(expected) && (actual.ends_with('Z') || actual.ends_with("+00:00")),
        "{what}: {actual} は UTC の {expected}"
    );
}

fn kpi<'a>(body: &'a Value, id: &str) -> &'a Value {
    body["kpis"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["id"] == id)
        .unwrap_or_else(|| panic!("{id} がない: {body}"))
}

const IDS: [&str; 6] = [
    "first_lesson_retention_1m",
    "coach_retention_variance",
    "slot_fill_rate",
    "call_quality_score",
    "video_review_lead_time",
    "days_to_first_lesson",
];

#[tokio::test]
async fn without_any_behavior_event_every_kpi_has_no_population() {
    let router = server::router_at(ManualClock::new(at(COMPUTED_AT)));

    let (status, body) = send(&router, get(Some(&token(1, Role::Headquarters)))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_starts_with(
        &body["computed_at"],
        "2026-11-16T00:00:00",
        "集計した時刻は組み立てた時計",
    );
    let ids: Vec<&str> = body["kpis"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, IDS, "6 指標を kpi.yaml の順に、省かずに返す: {body}");
    for id in IDS {
        for period in ["current", "previous"] {
            let value = &kpi(&body, id)[period];
            assert!(value["value"].is_null(), "{id} {period}: {value}");
            assert_eq!(value["reason"]["code"], "no_population", "{id} {period}");
            assert!(
                !value["reason"]["message"].as_str().unwrap().is_empty(),
                "{id} {period}"
            );
        }
    }
}

/// 枠の公開・予約の確定・キャンセルで発火した行動イベントが、`slot_fill_rate` の値になる。
///
/// コーチが 11/15 に 3 つの枠（S1 10 時・S2 12 時・S3 14 時）を公開する。
/// 生徒 A が S1 を、生徒 B が S2 を予約して確定し、B は S2 をキャンセルする（キャンセルで枠は公開中に戻る）。S3 は予約なし。
/// 11/16 0 時に集計すると、今の期間 [10/17, 11/16) の枠は 3 つで、確定がキャンセルされずに残ったのは S1 だけなので 1 / 3。
/// 前の期間 [9/17, 10/17) に開始する枠は無いので `no_population`。
#[tokio::test]
async fn published_and_confirmed_slots_give_slot_fill_rate_a_value() {
    let clock = ManualClock::new(at(START));
    let router = server::router_at(clock.clone());
    let coach = token(42, Role::Coach);
    let headquarters = token(1, Role::Headquarters);

    let s1 = publish(&router, &coach, "2026-11-15T10:00:00Z", "2026-11-15T11:00:00Z").await;
    let s2 = publish(&router, &coach, "2026-11-15T12:00:00Z", "2026-11-15T13:00:00Z").await;
    let _s3 = publish(&router, &coach, "2026-11-15T14:00:00Z", "2026-11-15T15:00:00Z").await;
    let student_a = register(&router, "a@example.com").await;
    let student_b = register(&router, "b@example.com").await;
    book_and_confirm(&router, &student_a, &s1).await;
    let booking_b = book_and_confirm(&router, &student_b, &s2).await;
    let (status, cancelled) = send(
        &router,
        post_json(
            &format!("/bookings/{booking_b}/cancel"),
            Some(&student_b),
            json!({ "reason": "都合が悪くなった" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cancelled}");

    // 枠の開始（11/15）が過ぎた 11/16 0 時に集計する
    clock.set(at(COMPUTED_AT));
    let (status, body) = send(&router, get(Some(&headquarters))).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let fill = kpi(&body, "slot_fill_rate");
    let current = &fill["current"];
    let value = current["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("枠の充足率に値が出る: {fill}"));
    assert!((value - 1.0 / 3.0).abs() < 1e-9, "3 枠中 1 枠: {value}");
    assert!(current["reason"].is_null(), "値があるときの reason は null");
    assert_starts_with(
        &current["window_start"],
        "2026-10-17T00:00:00",
        "今の期間は集計した時刻までの 30 日（始まりは含む）",
    );
    assert_starts_with(
        &current["window_end"],
        "2026-11-16T00:00:00",
        "終わりは含まない",
    );
    assert_eq!(
        fill["previous"]["reason"]["code"], "no_population",
        "前の期間に開始する枠は無い: {fill}"
    );

    // 通話・動画の行動イベントは 1 件も発火していないので、その指標は今も母集団が無い
    for id in ["call_quality_score", "video_review_lead_time"] {
        assert_eq!(
            kpi(&body, id)["current"]["reason"]["code"],
            "no_population",
            "{id}"
        );
    }
}

#[tokio::test]
async fn coach_and_student_are_forbidden_and_anonymous_is_unauthorized() {
    let router = server::router_at(ManualClock::new(at(COMPUTED_AT)));
    let student = register(&router, "a@example.com").await;

    for (who, bearer) in [
        ("coach", token(42, Role::Coach)),
        ("student", student.clone()),
    ] {
        let (status, body) = send(&router, get(Some(&bearer))).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{who}: {body}");
        assert_eq!(body["code"], "forbidden", "{who}");
        assert!(body.get("kpis").is_none(), "{who}: 値を見せない: {body}");
    }
    let (status, body) = send(&router, get(None)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    assert_eq!(body["code"], "unauthorized");
}
