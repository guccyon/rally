//! 予約の「遅れの知らせ」（glossary の `booking_lateness`）の HTTP の口の統合テスト。
//! 生徒の知らせる・取り消す（student-app の `notifyMyBookingLateness`・`withdrawMyBookingLateness`。
//! `PUT`・`DELETE /bookings/{booking_id}/lateness`）と、それを載せる 2 つの一覧（student-app の `listMyBookings` の
//! `lateness`・`lateness_notifiable_from`・`lateness_notifiable_until`、admin-web の `listMyCoachBookings` の `lateness`）を、
//! application の in_memory の偽物で組み、応答を契約（OpenAPI）で検査する。
//!
//! 受け入れの試験（作り手より先に書いた）。判定の順・code・境目は t-781 の design.md §4 と student-app の openapi が正。
//! 作り手が満たす形:
//! - `interface::my_booking_latenesses_router(NotifyMyBookingLateness, WithdrawMyBookingLateness, tokens) -> Router`
//!   （生徒だけ。`/bookings/{booking_id}/lateness` の PUT・DELETE）
//! - `interface::my_bookings_router(ListMyBookings<..>.with_latenesses(latenesses), tokens)`・
//!   `interface::coach_bookings_router(ListCoachBookings<..>.with_latenesses(latenesses), tokens)`
//! - 断る順（router の順）。PUT: `require_role` の 403 → `booking_id_uuid` の 404 → 本文の 422（無い予約でも 422 が先）→
//!   予約の 404（無い・他の生徒の予約）→ 409 `invalid_booking_state`（キャンセル済み・確定待ち）→ 409 `booking_already_started`
//!   （開始時刻ちょうど以降）→ 409 `lateness_not_yet_notifiable`（開始の 2 時間前より前）。
//!   DELETE: 403 → 404（UUID でない・無い・他の生徒の予約）→ 409 `invalid_booking_state`（キャンセル済み）→
//!   409 `booking_already_started`。知らせが無くても・確定待ちでも 204。
//!
//! 知らせの有無で予約・確定・キャンセル・入室が変わらないこと（D5）・本部の応答・ほかのコーチ／生徒の一覧・境界間イベントに
//! 知らせが出ないこと（D6）は server の試験（`apps/backend/crates/server/tests/it/booking_latenesses.rs`）に寄せた。ここでは
//! 二重に書かない。
//!
//! 条件と試験の対応:
//! - 置き換え（後勝ち）。2 回送って 2 回とも 200 で 2 回目の値（E1）→ `put_twice_replaces_and_returns_200_each_time`
//! - 2 時間前ちょうど・開始時刻ちょうどの境目（E3・E4）→ `put_boundaries_are_two_hours_before_the_start_and_the_start`・
//!   `delete_boundary_is_the_start`
//! - 5 つ以外・本文が読めない → 422（E5）→ `put_invalid_bodies_are_422`
//! - PUT の断る順（E2・E9・E10）→ `put_refuses_in_the_documented_order`
//! - DELETE が知らせの無い・確定待ち・続けて 204（E6）→ `delete_is_204_without_lateness_while_pending_and_when_repeated`
//! - DELETE の断る順（E4・E7・E9）→ `delete_refuses_in_the_documented_order`
//! - 生徒の一覧（E12〜E14）→ `my_list_carries_lateness_and_the_notifiable_window`
//! - コーチの一覧（E13・E14）→ `coach_list_carries_lateness_including_after_the_start`
//!
//! 試験の入力はこの中に書いた固定のデータだけ（リポジトリの外の設定に頼らない）。

use std::{
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};

use application::{
    clock::Clock,
    entitlement::EntitlementQuotaGate,
    entitlement::EntitlementTrialUsageLookup,
    identity::{InvalidToken, TokenClaims, TokenVerifier},
    in_memory::{
        InMemoryAccountRepository, InMemoryBookingLatenessRepository, InMemoryBookingRepository,
        InMemoryEntitlementRepository, InMemoryLessonCompletionRepository,
        InMemoryLiveLessonSessionRepository, InMemorySlotRepository, InMemoryVideoRepository,
    },
    profile::{ProfileCoachIntroductionLookup, ProfileStudentDisplayNameLookup},
    scheduling::{
        BookingLatenessRepository, BookingRepository, ListCoachBookings, ListMyBookings,
        NotifyMyBookingLateness, WithdrawMyBookingLateness, booking_id_uuid,
    },
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use domain::{
    catalog::Sport,
    identity::{AccountId, Role},
    scheduling::{
        Booking, BookingId, BookingLateness, LatenessMinutes, Slot, SlotId, SlotSeats, SlotStatus,
    },
};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::support;

/// `<役割>:<ID の数値>` の形のトークンを通す偽物（interface は infra のモックに依存できない）。
struct FakeTokens;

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

/// 試験の中で進められる時計。
#[derive(Clone)]
struct SharedClock(Arc<Mutex<SystemTime>>);

impl Clock for SharedClock {
    fn now(&self) -> SystemTime {
        *self.0.lock().unwrap()
    }
}

const STUDENT: &str = "student:1";
const OTHER_STUDENT: &str = "student:2";
const COACH_TOKEN: &str = "coach:9";
const OTHER_COACH_TOKEN: &str = "coach:10";
const HEADQUARTERS: &str = "headquarters:900";
const COACH: AccountId = AccountId::from_u128(9);
const OTHER_COACH: AccountId = AccountId::from_u128(10);

const LATENESS_TEMPLATE: &str = "/bookings/{booking_id}/lateness";

/// 2026-11-01 の `hour` 時（UTC）。
fn nov1(hour: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_793_491_200 + hour * 3600)
}

/// 今は 2026-11-01T05:00:00Z。
fn now() -> SystemTime {
    nov1(5)
}

fn slot(id: u128, coach: AccountId, starts_hour: u64) -> Slot {
    Slot::restore(
        SlotId::from_u128(id),
        coach,
        Sport::Tennis,
        nov1(starts_hour),
        nov1(starts_hour + 1),
        SlotStatus::Open,
        SlotSeats::default(),
    )
    .unwrap()
}

// 予約。開始は今（5 時）を基準にする。知らせられるのは開始の 2 時間前から開始時刻まで。
/// 6 時開始（あと 1 時間・知らせられる）・生徒 1・コーチ 9・確定済み・知らせなし
const OPEN: u128 = 100;
/// 9 時開始（あと 4 時間。知らせられるのは 7 時から）・生徒 1・コーチ 9・確定済み・知らせなし
const FAR: u128 = 101;
/// 11 時開始（2 時間前より前でもある）・生徒 1・コーチ 9・確定待ち
const PENDING_FAR: u128 = 102;
/// 6 時開始・生徒 1・コーチ 9。4 時に知らせてからキャンセル済み（知らせの行が残っている）
const CANCELLED: u128 = 103;
/// 4 時開始（開始後）・生徒 1・コーチ 9・確定済み。3 時に 10 分で知らせてある
const STARTED: u128 = 104;
/// 6 時開始・生徒 2・コーチ 9・確定済み
const OF_OTHER_STUDENT: u128 = 105;
/// 6 時開始・生徒 1・コーチ 10・確定済み
const OF_OTHER_COACH: u128 = 106;
/// 3 時開始（開始後）・生徒 1・コーチ 9・確定待ち
const PENDING_STARTED: u128 = 107;
/// 3 時開始（開始後）・生徒 1・コーチ 9・確定してからキャンセル済み
const CANCELLED_STARTED: u128 = 108;
/// 6 時開始・生徒 2・コーチ 9・確定してからキャンセル済み
const CANCELLED_OF_OTHER_STUDENT: u128 = 109;
/// 11 時開始（2 時間前より前）・生徒 2・コーチ 9・確定待ち
const PENDING_OF_OTHER_STUDENT: u128 = 110;

struct App {
    lateness: Router,
    my_bookings: Router,
    coach_bookings: Router,
    clock: SharedClock,
}

fn id_of(booking: u128) -> String {
    booking_id_uuid::format(BookingId::from_u128(booking))
}

fn account(token: &str) -> AccountId {
    AccountId::from_u128(token.split_once(':').unwrap().1.parse().unwrap())
}

async fn reserve(bookings: &InMemoryBookingRepository, id: u128, student: &str, slot: u128) {
    let student = account(student);
    bookings
        .reserve(SlotId::from_u128(slot), student, |slot, existing| {
            Booking::reserve(
                BookingId::from_u128(id),
                student,
                false,
                slot,
                existing,
                SystemTime::UNIX_EPOCH,
            )
        })
        .await
        .unwrap();
}

async fn confirm(bookings: &InMemoryBookingRepository, id: u128, student: &str) {
    let student = account(student);
    bookings
        .update(BookingId::from_u128(id), |booking, slot| {
            booking.confirm(student, slot, nov1(0))
        })
        .await
        .unwrap();
}

async fn cancel(bookings: &InMemoryBookingRepository, id: u128, student: &str) {
    let student = account(student);
    bookings
        .update(BookingId::from_u128(id), |booking, slot| {
            booking
                .cancel(student, slot, nov1(0), false, None)
                .map(|_| ())
        })
        .await
        .unwrap();
}

/// 生徒 `student` が時刻 `at` に `minutes` 分と知らせたことにして、保存先に直に入れる（規則は本番と同じ）。
async fn seed(
    latenesses: &InMemoryBookingLatenessRepository,
    id: u128,
    student: &str,
    minutes: u32,
    at: SystemTime,
) {
    let student = account(student);
    latenesses
        .save(BookingId::from_u128(id), move |booking| {
            BookingLateness::notify(booking, student, LatenessMinutes::new(minutes).unwrap(), at)
        })
        .await
        .unwrap();
}

/// 世界（今は 11/1 05:00Z）。知らせ済みの分: 103（4 時に 30 分。あとでキャンセル）・104（3 時に 10 分。開始後）。
async fn app() -> App {
    let slots = InMemorySlotRepository::with_slots([
        slot(1, COACH, 6),
        slot(2, COACH, 9),
        slot(3, COACH, 11),
        slot(4, COACH, 6),
        slot(5, COACH, 4),
        slot(6, COACH, 6),
        slot(7, OTHER_COACH, 6),
        slot(8, COACH, 3),
        slot(9, COACH, 3),
        slot(10, COACH, 6),
        slot(11, COACH, 11),
    ]);
    let bookings = InMemoryBookingRepository::new(slots);
    for (id, student, slot) in [
        (OPEN, STUDENT, 1),
        (FAR, STUDENT, 2),
        (PENDING_FAR, STUDENT, 3),
        (CANCELLED, STUDENT, 4),
        (STARTED, STUDENT, 5),
        (OF_OTHER_STUDENT, OTHER_STUDENT, 6),
        (OF_OTHER_COACH, STUDENT, 7),
        (PENDING_STARTED, STUDENT, 8),
        (CANCELLED_STARTED, STUDENT, 9),
        (CANCELLED_OF_OTHER_STUDENT, OTHER_STUDENT, 10),
        (PENDING_OF_OTHER_STUDENT, OTHER_STUDENT, 11),
    ] {
        reserve(&bookings, id, student, slot).await;
    }
    for (id, student) in [
        (OPEN, STUDENT),
        (FAR, STUDENT),
        (CANCELLED, STUDENT),
        (STARTED, STUDENT),
        (OF_OTHER_STUDENT, OTHER_STUDENT),
        (OF_OTHER_COACH, STUDENT),
        (CANCELLED_STARTED, STUDENT),
        (CANCELLED_OF_OTHER_STUDENT, OTHER_STUDENT),
    ] {
        confirm(&bookings, id, student).await;
    }
    let latenesses = InMemoryBookingLatenessRepository::new(bookings.clone());
    seed(&latenesses, CANCELLED, STUDENT, 30, nov1(4)).await;
    seed(&latenesses, STARTED, STUDENT, 10, nov1(3)).await;
    cancel(&bookings, CANCELLED, STUDENT).await;
    cancel(&bookings, CANCELLED_STARTED, STUDENT).await;
    cancel(&bookings, CANCELLED_OF_OTHER_STUDENT, OTHER_STUDENT).await;

    let clock = SharedClock(Arc::new(Mutex::new(now())));
    let accounts = InMemoryAccountRepository::default();
    let entitlements = InMemoryEntitlementRepository::default();
    let trial_usage = EntitlementTrialUsageLookup::new(
        entitlements.clone(),
        InMemoryLessonCompletionRepository::default(),
        InMemoryVideoRepository::default(),
    );
    App {
        lateness: interface::my_booking_latenesses_router(
            NotifyMyBookingLateness::new(latenesses.clone(), clock.clone()),
            WithdrawMyBookingLateness::new(latenesses.clone(), clock.clone()),
            FakeTokens,
        ),
        my_bookings: interface::my_bookings_router(
            ListMyBookings::new(
                bookings.clone(),
                ProfileCoachIntroductionLookup::new(accounts.clone()),
                EntitlementQuotaGate::new(entitlements),
                trial_usage,
                clock.clone(),
            )
            .with_latenesses(latenesses.clone()),
            FakeTokens,
        ),
        coach_bookings: interface::coach_bookings_router(
            ListCoachBookings::new(
                bookings,
                InMemoryLiveLessonSessionRepository::default(),
                ProfileStudentDisplayNameLookup::new(accounts),
                clock.clone(),
            )
            .with_latenesses(latenesses),
            FakeTokens,
        ),
        clock,
    }
}

impl App {
    fn set_now(&self, at: SystemTime) {
        *self.clock.0.lock().unwrap() = at;
    }
}

async fn send(
    router: &Router,
    method: Method,
    path: &str,
    token: Option<&str>,
    body: Option<String>,
) -> (StatusCode, Value, String) {
    let mut request = Request::builder().method(method).uri(path);
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let body = match body {
        Some(body) => {
            request = request.header(header::CONTENT_TYPE, "application/json");
            Body::from(body)
        }
        None => Body::empty(),
    };
    let response = router
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 256 * 1024).await.unwrap();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    // ルートが無いときの 404・204 は本文が空。落とさず、各 assert の status の検査で落とす
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value, text)
}

/// 知らせる（`PUT`）。`path_id` と `raw_body` は生の文字列。500 以外で本文がある応答は student-app の契約で検査する。
async fn put_raw(
    app: &App,
    path_id: &str,
    token: Option<&str>,
    raw_body: &str,
) -> (StatusCode, Value, String) {
    let (status, value, text) = send(
        &app.lateness,
        Method::PUT,
        &format!("/bookings/{path_id}/lateness"),
        token,
        Some(raw_body.to_string()),
    )
    .await;
    if status != StatusCode::INTERNAL_SERVER_ERROR && !text.is_empty() {
        support::Contract::load("student-app").assert_response(
            "put",
            LATENESS_TEMPLATE,
            status,
            &value,
        );
    }
    (status, value, text)
}

async fn put(app: &App, booking: u128, token: &str, minutes: u32) -> (StatusCode, Value) {
    let (status, value, _) = put_raw(
        app,
        &id_of(booking),
        Some(token),
        &json!({ "minutes": minutes }).to_string(),
    )
    .await;
    (status, value)
}

/// 取り消す（`DELETE`）。`path_id` は生の文字列。
async fn delete_raw(app: &App, path_id: &str, token: Option<&str>) -> (StatusCode, Value, String) {
    let (status, value, text) = send(
        &app.lateness,
        Method::DELETE,
        &format!("/bookings/{path_id}/lateness"),
        token,
        None,
    )
    .await;
    if status != StatusCode::INTERNAL_SERVER_ERROR && !text.is_empty() {
        support::Contract::load("student-app").assert_response(
            "delete",
            LATENESS_TEMPLATE,
            status,
            &value,
        );
    }
    (status, value, text)
}

async fn delete(app: &App, booking: u128, token: &str) -> (StatusCode, Value) {
    let (status, value, text) = delete_raw(app, &id_of(booking), Some(token)).await;
    if status == StatusCode::NO_CONTENT {
        assert!(text.is_empty(), "204 は本文なし: {text}");
    }
    (status, value)
}

async fn my_list(app: &App) -> Value {
    let (status, body, _) = send(
        &app.my_bookings,
        Method::GET,
        "/bookings/me",
        Some(STUDENT),
        None,
    )
    .await;
    support::Contract::load("student-app").assert_response("get", "/bookings/me", status, &body);
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

async fn coach_list(app: &App, token: &str) -> Value {
    let (status, body, _) = send(
        &app.coach_bookings,
        Method::GET,
        "/coaches/me/bookings",
        Some(token),
        None,
    )
    .await;
    support::Contract::load("admin-web").assert_response(
        "get",
        "/coaches/me/bookings",
        status,
        &body,
    );
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

/// 一覧の中の予約 `booking` の項目。
fn item(list: &Value, booking: u128) -> Value {
    let id = id_of(booking);
    list["bookings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["booking"]["booking_id"] == id.as_str())
        .unwrap_or_else(|| panic!("{id} が一覧にない: {list}"))
        .clone()
}

fn has_item(list: &Value, booking: u128) -> bool {
    let id = id_of(booking);
    list["bookings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["booking"]["booking_id"] == id.as_str())
}

/// 知らせの応答・一覧の項目の形。
fn lateness(minutes: u32, notified_at: &str) -> Value {
    json!({ "minutes": minutes, "notified_at": notified_at })
}

#[tokio::test]
async fn put_twice_replaces_and_returns_200_each_time() {
    let app = app().await;
    // 初めて知らせる: 200 で、知らせた時刻は今
    let (status, first) = put(&app, OPEN, STUDENT, 10).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    assert_eq!(first, lateness(10, "2026-11-01T05:00:00Z"));
    assert_eq!(
        item(&my_list(&app).await, OPEN)["lateness"],
        first,
        "一覧にも同じ知らせ"
    );

    // 30 分後に時間を変えて送り直す: 409 にせず 200 で、2 回目の minutes と知らせた時刻に置き換わる（後勝ち）
    app.set_now(nov1(5) + Duration::from_secs(30 * 60));
    let (status, second) = put(&app, OPEN, STUDENT, 20).await;
    assert_eq!(status, StatusCode::OK, "{second}");
    assert_eq!(second, lateness(20, "2026-11-01T05:30:00Z"));
    assert_eq!(item(&my_list(&app).await, OPEN)["lateness"], second);

    // 同じ値の再送（2 台から同時に送るなど）も 200
    let (status, third) = put(&app, OPEN, STUDENT, 20).await;
    assert_eq!(status, StatusCode::OK, "{third}");
    assert_eq!(third["minutes"], 20);

    // 知らせられる 5 つの値は、どれも通る
    for minutes in [5, 10, 15, 20, 30] {
        let (status, body) = put(&app, OPEN, STUDENT, minutes).await;
        assert_eq!(status, StatusCode::OK, "{minutes}: {body}");
        assert_eq!(body["minutes"], minutes, "{body}");
    }
}

#[tokio::test]
async fn put_boundaries_are_two_hours_before_the_start_and_the_start() {
    let app = app().await;
    // FAR は 9 時開始。知らせられるのは 7 時ちょうどから、開始の 9 時ちょうどの前まで
    app.set_now(nov1(7) - Duration::from_secs(1));
    let (status, body) = put(&app, FAR, STUDENT, 10).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "lateness_not_yet_notifiable", "{body}");
    assert!(item(&my_list(&app).await, FAR)["lateness"].is_null());

    app.set_now(nov1(7));
    let (status, body) = put(&app, FAR, STUDENT, 10).await;
    assert_eq!(status, StatusCode::OK, "2 時間前ちょうどは通る: {body}");
    assert_eq!(body, lateness(10, "2026-11-01T07:00:00Z"));

    app.set_now(nov1(9) - Duration::from_secs(1));
    let (status, body) = put(&app, FAR, STUDENT, 15).await;
    assert_eq!(status, StatusCode::OK, "開始の 1 秒前は通る: {body}");

    app.set_now(nov1(9));
    let (status, body) = put(&app, FAR, STUDENT, 20).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(
        body["code"], "booking_already_started",
        "開始時刻ちょうどは開始後: {body}"
    );
    // 断られた 1 回分は残らない。直前の 15 分のまま
    assert_eq!(
        item(&my_list(&app).await, FAR)["lateness"],
        lateness(15, "2026-11-01T08:59:59Z")
    );
}

#[tokio::test]
async fn put_refuses_in_the_documented_order() {
    let app = app().await;
    let valid = json!({ "minutes": 10 }).to_string();
    let invalid = json!({ "minutes": 7 }).to_string();

    // 1. 生徒以外は 403（本文が不正でも・id が不正でも先）。トークンなしは 401
    for token in [COACH_TOKEN, OTHER_COACH_TOKEN, HEADQUARTERS] {
        for (path_id, raw) in [
            (id_of(OPEN), valid.clone()),
            (id_of(OPEN), invalid.clone()),
            ("not-a-uuid".to_string(), invalid.clone()),
        ] {
            let (status, value, text) = put_raw(&app, &path_id, Some(token), &raw).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{token}: {text}");
            assert_eq!(value["code"], "forbidden", "{token}: {text}");
        }
    }
    for token in [None, Some("garbage")] {
        let (status, _, text) = put_raw(&app, &id_of(OPEN), token, &valid).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{token:?}: {text}");
    }

    // 2. UUID でない id は 404 not_found（本文が不正でも 422 より先）
    for path_id in ["not-a-uuid", "100"] {
        for raw in [&valid, &invalid] {
            let (status, value, text) = put_raw(&app, path_id, Some(STUDENT), raw).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{path_id}: {text}");
            assert_eq!(value["code"], "not_found", "{path_id}: {text}");
        }
    }

    // 3. 本文が不正なら 422（無い予約・他の生徒の予約・キャンセル済み・確定待ち・開始後・2 時間前より前でも 404・409 より先）
    for booking in [999, OF_OTHER_STUDENT, CANCELLED, PENDING_FAR, STARTED, FAR] {
        let (status, value, text) = put_raw(&app, &id_of(booking), Some(STUDENT), &invalid).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{booking}: {text}"
        );
        assert_eq!(value["code"], "validation_failed", "{booking}: {text}");
    }

    // 4. 無い予約・他の生徒の予約は 404 not_found（状態が 409 になる他の生徒の予約でも 404。予約の有無を明かさない）
    for booking in [
        999,
        OF_OTHER_STUDENT,
        CANCELLED_OF_OTHER_STUDENT,
        PENDING_OF_OTHER_STUDENT,
    ] {
        let (status, value) = put(&app, booking, STUDENT, 10).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{booking}: {value}");
        assert_eq!(value["code"], "not_found", "{booking}: {value}");
    }
    // 他の生徒の予約には何も残らない（本人は知らせられる）
    let (status, value) = put(&app, OF_OTHER_STUDENT, OTHER_STUDENT, 5).await;
    assert_eq!(status, StatusCode::OK, "{value}");

    // 5. キャンセル済み・確定待ちは 409 invalid_booking_state（開始後・2 時間前より前でも、次の 409 より先）
    for booking in [CANCELLED, CANCELLED_STARTED, PENDING_FAR, PENDING_STARTED] {
        let (status, body) = put(&app, booking, STUDENT, 10).await;
        assert_eq!(status, StatusCode::CONFLICT, "{booking}: {body}");
        assert_eq!(body["code"], "invalid_booking_state", "{booking}: {body}");
    }

    // 6. 確定済みで開始後は 409 booking_already_started
    let (status, body) = put(&app, STARTED, STUDENT, 10).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "booking_already_started", "{body}");

    // 7. 確定済みで開始の 2 時間前より前は 409 lateness_not_yet_notifiable
    let (status, body) = put(&app, FAR, STUDENT, 10).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "lateness_not_yet_notifiable", "{body}");

    // 断られた予約には何も載らず、元の知らせも変わらない
    let list = my_list(&app).await;
    for booking in [FAR, PENDING_FAR, PENDING_STARTED, CANCELLED_STARTED] {
        assert!(item(&list, booking)["lateness"].is_null(), "{booking}");
    }
    assert_eq!(
        item(&list, STARTED)["lateness"],
        lateness(10, "2026-11-01T03:00:00Z"),
        "開始後に断られても、前に知らせた分は変わらない"
    );
}

#[tokio::test]
async fn put_invalid_bodies_are_422() {
    let app = app().await;
    for (label, raw) in [
        ("0 分", json!({ "minutes": 0 }).to_string()),
        ("1 分", json!({ "minutes": 1 }).to_string()),
        ("4 分", json!({ "minutes": 4 }).to_string()),
        ("7 分", json!({ "minutes": 7 }).to_string()),
        ("25 分", json!({ "minutes": 25 }).to_string()),
        ("31 分", json!({ "minutes": 31 }).to_string()),
        ("60 分", json!({ "minutes": 60 }).to_string()),
        ("負の数", json!({ "minutes": -5 }).to_string()),
        ("小数", json!({ "minutes": 10.5 }).to_string()),
        ("文字列", json!({ "minutes": "10" }).to_string()),
        ("真偽", json!({ "minutes": true }).to_string()),
        ("null", json!({ "minutes": null }).to_string()),
        ("minutes なし", json!({}).to_string()),
        ("配列", json!({ "minutes": [10] }).to_string()),
        ("壊れた JSON", "{\"minutes\": ".to_string()),
        ("空の本文", String::new()),
    ] {
        let (status, value, text) = put_raw(&app, &id_of(OPEN), Some(STUDENT), &raw).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{label}: {text}");
        assert_eq!(value["code"], "validation_failed", "{label}: {text}");
    }
    // どれも保存されない
    assert!(item(&my_list(&app).await, OPEN)["lateness"].is_null());
}

#[tokio::test]
async fn delete_is_204_without_lateness_while_pending_and_when_repeated() {
    let app = app().await;
    // 知らせの無い確定済みの予約・確定待ちの予約（取り消すものが無い）は 204 で、本文は無い
    for booking in [OPEN, PENDING_FAR] {
        let (status, _) = delete(&app, booking, STUDENT).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{booking}");
    }

    // 知らせた後に取り消して 204、続けてもう一度でも 204。取り消した後は一覧に出ない
    let (status, body) = put(&app, OPEN, STUDENT, 15).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        item(&my_list(&app).await, OPEN)["lateness"],
        lateness(15, "2026-11-01T05:00:00Z")
    );
    for _ in 0..2 {
        let (status, _) = delete(&app, OPEN, STUDENT).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    assert!(item(&my_list(&app).await, OPEN)["lateness"].is_null());
    assert!(item(&coach_list(&app, COACH_TOKEN).await, OPEN)["lateness"].is_null());

    // 取り消した後にもう一度知らせられる
    let (status, body) = put(&app, OPEN, STUDENT, 5).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["minutes"], 5);
}

#[tokio::test]
async fn delete_boundary_is_the_start() {
    let app = app().await;
    app.set_now(nov1(7));
    let (status, body) = put(&app, FAR, STUDENT, 10).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // 開始の 1 秒前は取り消せて、開始時刻ちょうどは取り消せない（知らせは残る）
    app.set_now(nov1(9));
    let (status, body) = delete(&app, FAR, STUDENT).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "booking_already_started", "{body}");
    assert_eq!(
        item(&my_list(&app).await, FAR)["lateness"],
        lateness(10, "2026-11-01T07:00:00Z"),
        "断られたので知らせは残る"
    );
    app.set_now(nov1(9) - Duration::from_secs(1));
    let (status, _) = delete(&app, FAR, STUDENT).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(item(&my_list(&app).await, FAR)["lateness"].is_null());
}

#[tokio::test]
async fn delete_refuses_in_the_documented_order() {
    let app = app().await;

    // 1. 生徒以外は 403（id が不正でも先）。トークンなしは 401
    for token in [COACH_TOKEN, HEADQUARTERS] {
        for path_id in [id_of(OPEN), "not-a-uuid".to_string()] {
            let (status, value, text) = delete_raw(&app, &path_id, Some(token)).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{token}: {text}");
            assert_eq!(value["code"], "forbidden", "{token}: {text}");
        }
    }
    for token in [None, Some("garbage")] {
        let (status, _, text) = delete_raw(&app, &id_of(OPEN), token).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{token:?}: {text}");
    }

    // 2. UUID でない・無い・他の生徒の予約は 404 not_found（他の生徒の予約が 409 になる状態でも 404）
    for path_id in [
        "not-a-uuid".to_string(),
        "100".to_string(),
        id_of(999),
        id_of(OF_OTHER_STUDENT),
        id_of(CANCELLED_OF_OTHER_STUDENT),
    ] {
        let (status, value, text) = delete_raw(&app, &path_id, Some(STUDENT)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path_id}: {text}");
        assert_eq!(value["code"], "not_found", "{path_id}: {text}");
    }

    // 3. キャンセル済みは 409 invalid_booking_state（開始後でも、次の 409 より先）
    for booking in [CANCELLED, CANCELLED_STARTED] {
        let (status, body) = delete(&app, booking, STUDENT).await;
        assert_eq!(status, StatusCode::CONFLICT, "{booking}: {body}");
        assert_eq!(body["code"], "invalid_booking_state", "{booking}: {body}");
    }

    // 4. 開始時刻ちょうど以降は 409 booking_already_started（確定待ちでも。開始後は知らせが残る）
    for booking in [STARTED, PENDING_STARTED] {
        let (status, body) = delete(&app, booking, STUDENT).await;
        assert_eq!(status, StatusCode::CONFLICT, "{booking}: {body}");
        assert_eq!(body["code"], "booking_already_started", "{booking}: {body}");
    }
    assert_eq!(
        item(&my_list(&app).await, STARTED)["lateness"],
        lateness(10, "2026-11-01T03:00:00Z"),
        "開始後は取り消せず、知らせは残る"
    );
}

#[tokio::test]
async fn my_list_carries_lateness_and_the_notifiable_window() {
    let app = app().await;
    let list = my_list(&app).await;

    // 確定済み: 開始の 2 時間前・開始時刻。知らせの有無に依らず返る（開始後でも時刻で返し、サーバーは今で切らない）
    for (booking, from, until) in [
        (OPEN, "2026-11-01T04:00:00Z", "2026-11-01T06:00:00Z"),
        (FAR, "2026-11-01T07:00:00Z", "2026-11-01T09:00:00Z"),
        (STARTED, "2026-11-01T02:00:00Z", "2026-11-01T04:00:00Z"),
        (
            OF_OTHER_COACH,
            "2026-11-01T04:00:00Z",
            "2026-11-01T06:00:00Z",
        ),
    ] {
        let entry = item(&list, booking);
        assert_eq!(entry["lateness_notifiable_from"], from, "{booking}");
        assert_eq!(entry["lateness_notifiable_until"], until, "{booking}");
    }
    assert!(item(&list, OPEN)["lateness"].is_null());
    assert_eq!(
        item(&list, STARTED)["lateness"],
        lateness(10, "2026-11-01T03:00:00Z"),
        "開始後でも知らせは載る"
    );

    // 確定待ち・キャンセル済み（知らせの行が残っていても）は 3 つとも null
    for booking in [PENDING_FAR, PENDING_STARTED, CANCELLED, CANCELLED_STARTED] {
        let entry = item(&list, booking);
        assert!(entry["lateness"].is_null(), "{booking}: {entry}");
        assert!(entry["lateness_notifiable_from"].is_null(), "{booking}");
        assert!(entry["lateness_notifiable_until"].is_null(), "{booking}");
    }

    // 知らせた後は、その予約の項目だけが変わる
    let (status, body) = put(&app, OPEN, STUDENT, 30).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let after = my_list(&app).await;
    assert_eq!(
        item(&after, OPEN)["lateness"],
        lateness(30, "2026-11-01T05:00:00Z")
    );
    assert_eq!(
        item(&after, OPEN)["lateness_notifiable_until"],
        "2026-11-01T06:00:00Z"
    );
    assert!(item(&after, FAR)["lateness"].is_null());
}

#[tokio::test]
async fn coach_list_carries_lateness_including_after_the_start() {
    let app = app().await;
    let (status, body) = put(&app, OPEN, STUDENT, 20).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // 別の生徒・別のコーチの予約への知らせは、その予約のコーチにだけ届く
    let (status, body) = put(&app, OF_OTHER_STUDENT, OTHER_STUDENT, 5).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = put(&app, OF_OTHER_COACH, STUDENT, 15).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let list = coach_list(&app, COACH_TOKEN).await;
    assert_eq!(
        item(&list, OPEN)["lateness"],
        lateness(20, "2026-11-01T05:00:00Z")
    );
    assert_eq!(
        item(&list, OF_OTHER_STUDENT)["lateness"],
        lateness(5, "2026-11-01T05:00:00Z")
    );
    assert_eq!(
        item(&list, STARTED)["lateness"],
        lateness(10, "2026-11-01T03:00:00Z"),
        "開始後の予約にも載る（境目は返さない）"
    );
    assert!(
        item(&list, STARTED)
            .get("lateness_notifiable_from")
            .is_none()
    );
    assert!(
        item(&list, FAR)["lateness"].is_null(),
        "知らせの無い予約は null"
    );
    // キャンセル済みは、知らせの行が残っていても載せない。確定待ちも null
    for booking in [CANCELLED, CANCELLED_STARTED, PENDING_FAR] {
        assert!(item(&list, booking)["lateness"].is_null(), "{booking}");
    }
    assert!(
        !has_item(&list, OF_OTHER_COACH),
        "別のコーチの予約は一覧に無い"
    );

    // 別のコーチの一覧には、そのコーチの予約の知らせだけ
    let other = coach_list(&app, OTHER_COACH_TOKEN).await;
    assert_eq!(
        item(&other, OF_OTHER_COACH)["lateness"],
        lateness(15, "2026-11-01T05:00:00Z")
    );
    assert!(!has_item(&other, OPEN));

    // 生徒が取り消すと、コーチの行から消える（コーチへの知らせは出さず、次に読んだときに消えているだけ）
    let (status, _) = delete(&app, OPEN, STUDENT).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(item(&coach_list(&app, COACH_TOKEN).await, OPEN)["lateness"].is_null());
}
