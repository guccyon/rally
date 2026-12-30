//! `/slots` を組み立て済みのルーター（`server::router()`）で通す。コーチのトークンは infra のモック
//! （`MockTokenService`）で発行し、生徒のトークンは `POST /accounts` が返したものを使う。
//! 契約の形・絞り込み・ページングの細かい検査は interface の `tests/slots.rs`。
//! コーチの自分の枠の一覧（`GET /coaches/me/slots`）は本人の枠だけを予約が入っているかと一緒に返し、コーチ以外は 403
//! （契約の形の細かい検査は interface の `tests/bookings.rs`）。
//! 枠の取り下げ（`POST /coaches/me/slots/{slot_id}/withdraw`）は予約の入っていない枠を閉じ、生徒の予約と同じ枠を
//! 共有する（予約の入った枠は 409、閉じた枠は予約できない）。細かい検査は interface の `tests/slot_withdrawals.rs`。

use crate::future_day;
use application::identity::{TokenClaims, TokenIssuer};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use domain::identity::{AccountId, Role};
use infra::MockTokenService;
use serde_json::{Value, json};
use tower::ServiceExt;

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

#[tokio::test]
async fn coach_publishes_and_student_finds_the_slot() {
    let router = server::router();
    let coach = MockTokenService
        .issue(TokenClaims {
            account_id: AccountId::from_u128(42),
            role: Role::Coach,
        })
        .into_string();
    let slot = json!({
        "sport": "tennis",
        "starts_at": format!("{}T10:00:00Z", future_day(0)),
        "ends_at": format!("{}T11:00:00Z", future_day(0)),
    });

    let (status, published) = send(&router, post_json("/slots", Some(&coach), slot.clone())).await;
    assert_eq!(status, StatusCode::CREATED, "{published}");
    let (status, body) = send(&router, post_json("/slots", Some(&coach), slot.clone())).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "slot_overlaps");

    let (status, body) = send(
        &router,
        post_json(
            "/accounts",
            None,
            json!({ "email": "taro@example.com", "display_name": "たろう", "sport": "tennis" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let student = body["access_token"].as_str().unwrap().to_string();

    // 生徒はコーチの操作を呼べない
    let (status, _) = send(&router, post_json("/slots", Some(&student), slot)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let request = Request::get("/slots?sport=tennis")
        .header(header::AUTHORIZATION, format!("Bearer {student}"))
        .body(Body::empty())
        .unwrap();
    let (status, body) = send(&router, request).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["items"].as_array().unwrap().len(), 1);
    assert_eq!(body["items"][0]["slot_id"], published["slot_id"]);
    assert_eq!(body["next_cursor"], Value::Null);
}

#[tokio::test]
async fn coach_lists_own_slots_with_whether_a_booking_is_in() {
    let router = server::router();
    let coach_token = |id: u128| {
        MockTokenService
            .issue(TokenClaims {
                account_id: AccountId::from_u128(id),
                role: Role::Coach,
            })
            .into_string()
    };
    let (coach, other_coach) = (coach_token(42), coach_token(43));
    let mut slots = Vec::new();
    for (token, hour) in [(&coach, "12"), (&coach, "10"), (&other_coach, "11")] {
        let (status, slot) = send(
            &router,
            post_json(
                "/slots",
                Some(token),
                json!({
                    "sport": "tennis",
                    "starts_at": format!("{}T{hour}:00:00Z", future_day(0)),
                    "ends_at": format!("{}T{hour}:30:00Z", future_day(0)),
                }),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{slot}");
        slots.push(slot);
    }
    let (status, body) = send(
        &router,
        post_json(
            "/accounts",
            None,
            json!({ "email": "taro@example.com", "display_name": "たろう", "sport": "tennis" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let student = body["access_token"].as_str().unwrap().to_string();
    let (status, body) = send(
        &router,
        post_json(
            "/bookings",
            Some(&student),
            json!({ "slot_id": slots[0]["slot_id"], "is_trial": true }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    let get = |token: &str| {
        Request::get("/coaches/me/slots")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap()
    };
    let (status, body) = send(&router, get(&coach)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // 予約した枠は、未確定の予約が席を押さえている（定員 1 なので残りは 0）
    let mut booked = slots[0].clone();
    booked["remaining_seats"] = json!(0);
    // 一覧の枠には結びついたレッスンメニューを載せる（公開の応答には載せない）。メニューを指定せずに公開したので null
    booked["lesson_menu"] = Value::Null;
    let mut open = slots[1].clone();
    open["lesson_menu"] = Value::Null;
    assert_eq!(
        body,
        json!({
            "slots": [
                { "slot": open, "has_active_booking": false },
                { "slot": booked, "has_active_booking": true },
            ]
        }),
        "開始時刻の古い順で、別のコーチの枠は出ない"
    );

    // 生徒は呼べない
    let (status, body) = send(&router, get(&student)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
}

#[tokio::test]
async fn coach_withdraws_a_slot_without_bookings_and_students_cannot_book_it() {
    let router = server::router();
    let coach = MockTokenService
        .issue(TokenClaims {
            account_id: AccountId::from_u128(42),
            role: Role::Coach,
        })
        .into_string();
    let mut slots = Vec::new();
    for hour in ["10", "12"] {
        let (status, slot) = send(
            &router,
            post_json(
                "/slots",
                Some(&coach),
                json!({
                    "sport": "tennis",
                    "starts_at": format!("{}T{hour}:00:00Z", future_day(0)),
                    "ends_at": format!("{}T{hour}:30:00Z", future_day(0)),
                }),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{slot}");
        slots.push(slot);
    }
    let (status, body) = send(
        &router,
        post_json(
            "/accounts",
            None,
            json!({ "email": "taro@example.com", "display_name": "たろう", "sport": "tennis" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let student = body["access_token"].as_str().unwrap().to_string();
    let book = |slot: &Value| {
        post_json(
            "/bookings",
            Some(&student),
            json!({ "slot_id": slot["slot_id"], "is_trial": false }),
        )
    };
    let (status, body) = send(&router, book(&slots[1])).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    let withdraw = |slot: &Value, token: &str| {
        let slot_id = slot["slot_id"].as_str().unwrap();
        let mut request = Request::post(format!("/coaches/me/slots/{slot_id}/withdraw"))
            .body(Body::empty())
            .unwrap();
        request.headers_mut().insert(
            header::AUTHORIZATION,
            format!("Bearer {token}").parse().unwrap(),
        );
        request
    };
    let (status, body) = send(&router, withdraw(&slots[0], &coach)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "closed");
    // 予約の入った枠は取り下げられない
    let (status, body) = send(&router, withdraw(&slots[1], &coach)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "slot_has_active_booking");
    // 生徒は呼べない
    let (status, _) = send(&router, withdraw(&slots[1], &student)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // 閉じた枠は予約できない（ない枠と同じ）
    let (status, body) = send(&router, book(&slots[0])).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
}
