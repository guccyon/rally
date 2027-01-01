//! 予約の「次までの練習」（glossary の `booking_practice`）の HTTP の口の統合テスト。
//! コーチの保存（admin-web の `saveMyCoachBookingPractice`。`PUT /coaches/me/bookings/{booking_id}/practice`）、生徒の
//! 「やった」の記録・取り消し（student-app の `markMyBookingPracticeDone`・`unmarkMyBookingPracticeDone`。
//! `PUT`・`DELETE /bookings/{booking_id}/practice/done`）と、それを載せる 2 つの一覧（admin-web の `listMyCoachBookings` の
//! `practice`・`practice_editable_from`・`previous_practice`、student-app の `listMyBookings` の `practice`・`previous_practice`）、
//! 本部の一覧・詳細（`listBookings`・`getBooking`）に出ないこと（D5）を、application の in_memory の偽物で組み、応答を契約
//! （OpenAPI）で検査する。
//!
//! 受け入れの試験（作り手より先に書いた）。作り手が満たす形:
//! - `interface::coach_booking_practices_router(SaveMyCoachBookingPractice, tokens) -> Router`（コーチだけ。PUT）
//! - `interface::my_booking_practices_router(MarkMyBookingPracticeDone, tokens) -> Router`（生徒だけ。PUT・DELETE）
//! - `interface::my_bookings_router(ListMyBookings<..>.with_practices(practices), tokens)`・
//!   `interface::coach_bookings_router(ListCoachBookings<..>.with_practices(practices), tokens)`
//! - 断る順（router の順）: `require_role` の 403 → `booking_id_uuid` の 404 → 本文の 422（コーチの保存だけ。無い予約でも 422 が先）→
//!   予約の 404（無い・他コーチ・他の生徒・練習が無い〈記録のみ〉）→ 409 `invalid_booking_state`（キャンセル済み。開始前でも先）→
//!   409 `slot_not_started`（コーチの保存だけ）。code の文字列は interface のマッパーにだけ置く。
//!
//! 条件と試験の対応（D10）:
//! - 保存 200 で `BookingPractice`（`body`・`updated_at`・`done_at`）・前後の空白を除き改行を残す・書き直しで `done_at` を保つ、
//!   開始ちょうどから書ける → `coach_save_returns_200_and_a_rewrite_keeps_done_at`・`a_coach_can_save_from_the_exact_start`
//! - 保存の断る順 → `coach_save_refuses_in_the_documented_order`
//! - 空・空白だけ・301 文字・`body` なし・文字列でない・壊れた JSON は 422、300 文字ちょうどは 200 → `coach_save_invalid_bodies_are_422`
//! - 記録・取り消し 200・冪等・本文に触れない、2 か所の表示が同じ → `mark_and_unmark_are_idempotent_and_keep_the_body`
//! - 記録・取り消しの断る順（練習が無い予約でも、他人の予約 404・キャンセル済み 409 が先）→ `mark_and_unmark_refuse_in_the_documented_order`
//! - コーチの一覧 → `coach_list_carries_practice_editable_from_and_previous_practice`
//! - 生徒の一覧 → `my_list_carries_practice_and_previous_practice_without_the_editable_boundary`
//! - 本部・`booking` に出ない（D5）→ `headquarters_views_and_booking_bodies_never_carry_the_practice`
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
        InMemoryAccountRepository, InMemoryBookingPracticeRepository, InMemoryBookingRepository,
        InMemoryEntitlementRepository, InMemoryLessonCompletionRepository,
        InMemoryLiveLessonSessionRepository, InMemorySlotRepository, InMemoryVideoRepository,
    },
    profile::{
        ProfileCoachAccountLookup, ProfileCoachDisplayNameLookup, ProfileCoachIntroductionLookup,
        ProfileStudentDisplayNameLookup,
    },
    scheduling::{
        BookingPracticeRepository, BookingRepository, GetBooking, ListBookings, ListCoachBookings,
        ListMyBookings, MarkBookingPracticeError, MarkMyBookingPracticeDone,
        SaveMyCoachBookingPractice, booking_id_uuid,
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
        Booking, BookingId, BookingPractice, BookingPracticeBody, Slot, SlotId, SlotSeats,
        SlotStatus,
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

/// 試験の中で進められる時計（2 回目の保存の `updated_at` が進むことを見る）。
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

const SAVE_TEMPLATE: &str = "/coaches/me/bookings/{booking_id}/practice";
const DONE_TEMPLATE: &str = "/bookings/{booking_id}/practice/done";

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

// 予約（生徒がコーチの枠を予約した）。練習のあるものは「練習」の列に書く。
/// 1 時開始（開始後）・生徒 1・コーチ 9。練習あり（記録済み）。生徒 1 の「前回の回」
const PREV: u128 = 100;
/// 10 時開始（開始前）・生徒 1・コーチ 9。練習なし。生徒 1 の「次の回」
const NEXT: u128 = 101;
/// 11 時開始（開始前）・生徒 1・コーチ 9。練習が残っていたがキャンセル済み
const CANCELLED_FUTURE: u128 = 102;
/// 2 時開始（開始後）・生徒 1・コーチ 9。練習が残っていたが開始後にキャンセル済み
const CANCELLED_STARTED: u128 = 103;
/// 12 時開始（開始前）・生徒 1・コーチ 9。練習なし
const NO_PRACTICE: u128 = 104;
/// 3 時開始（開始後）・生徒 2・コーチ 9。練習あり
const OF_OTHER_STUDENT: u128 = 105;
/// 4 時開始（開始後）・生徒 2・コーチ 9。練習なし。生徒 2 の「前回の回」（練習なし）
const STARTED_BLANK: u128 = 106;
/// 13 時開始（開始前）・生徒 2・コーチ 9。練習なし。さらに前の回に練習があっても前回の回（106）に無いので出さない
const NEXT_OF_OTHER_STUDENT: u128 = 107;
/// 4 時開始（開始後）・生徒 1・コーチ 10。練習あり（コーチ 10 が残した）
const OF_OTHER_COACH: u128 = 108;
/// 14 時開始（開始前）・生徒 1・コーチ 9。キャンセル済み・練習なし
const CANCELLED_NO_PRACTICE: u128 = 109;

struct App {
    save: Router,
    done: Router,
    my_bookings: Router,
    coach_bookings: Router,
    headquarters_list: Router,
    headquarters_detail: Router,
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

/// コーチ `coach` が時刻 `at` に予約 `id` へ書いたことにして、保存先に直に入れる（`at` は予約の開始以降にする。規則は本番と同じ）。
async fn seed(
    practices: &InMemoryBookingPracticeRepository,
    id: u128,
    coach: AccountId,
    text: &str,
    at: SystemTime,
) {
    let body = BookingPracticeBody::parse(text).unwrap();
    practices
        .save_body(BookingId::from_u128(id), move |booking, previous| {
            BookingPractice::write(booking, coach, previous, body, at)
        })
        .await
        .unwrap();
}

/// 生徒 `student` が時刻 `at` に「やった」を記録したことにする。
async fn seed_done(
    practices: &InMemoryBookingPracticeRepository,
    id: u128,
    student: &str,
    at: SystemTime,
) {
    let student = account(student);
    practices
        .save_done(BookingId::from_u128(id), move |booking, practice| {
            practice
                .ok_or(MarkBookingPracticeError::PracticeNotFound)?
                .mark_done(booking, student, at)
                .map_err(MarkBookingPracticeError::Rejected)
        })
        .await
        .unwrap();
}

/// 世界（今は 11/1 05:00Z）。練習の分: 100「サーブのトスを 10 回」（3 時に書き、4 時に記録済み）・102・103（どちらも後でキャンセル）・
/// 105（生徒 2）・108（コーチ 10）。
async fn app() -> App {
    let slots = InMemorySlotRepository::with_slots([
        slot(1, COACH, 1),
        slot(2, COACH, 10),
        slot(3, COACH, 11),
        slot(4, COACH, 2),
        slot(5, COACH, 12),
        slot(6, COACH, 3),
        slot(7, COACH, 4),
        slot(8, COACH, 13),
        slot(9, OTHER_COACH, 4),
        slot(10, COACH, 14),
    ]);
    let bookings = InMemoryBookingRepository::new(slots);
    for (id, student, slot) in [
        (PREV, STUDENT, 1),
        (NEXT, STUDENT, 2),
        (CANCELLED_FUTURE, STUDENT, 3),
        (CANCELLED_STARTED, STUDENT, 4),
        (NO_PRACTICE, STUDENT, 5),
        (OF_OTHER_STUDENT, OTHER_STUDENT, 6),
        (STARTED_BLANK, OTHER_STUDENT, 7),
        (NEXT_OF_OTHER_STUDENT, OTHER_STUDENT, 8),
        (OF_OTHER_COACH, STUDENT, 9),
        (CANCELLED_NO_PRACTICE, STUDENT, 10),
    ] {
        reserve(&bookings, id, student, slot).await;
    }
    let practices = InMemoryBookingPracticeRepository::new(bookings.clone());
    seed(&practices, PREV, COACH, "サーブのトスを 10 回", nov1(3)).await;
    seed_done(&practices, PREV, STUDENT, nov1(4)).await;
    seed(
        &practices,
        CANCELLED_FUTURE,
        COACH,
        "消える予約の練習",
        nov1(11),
    )
    .await;
    seed(
        &practices,
        CANCELLED_STARTED,
        COACH,
        "始まって消えた練習",
        nov1(3),
    )
    .await;
    seed(
        &practices,
        OF_OTHER_STUDENT,
        COACH,
        "別の生徒の練習",
        nov1(4),
    )
    .await;
    seed(
        &practices,
        OF_OTHER_COACH,
        OTHER_COACH,
        "別のコーチの練習",
        nov1(4),
    )
    .await;
    cancel(&bookings, CANCELLED_FUTURE, STUDENT).await;
    cancel(&bookings, CANCELLED_STARTED, STUDENT).await;
    cancel(&bookings, CANCELLED_NO_PRACTICE, STUDENT).await;

    let clock = SharedClock(Arc::new(Mutex::new(now())));
    let accounts = InMemoryAccountRepository::default();
    let entitlements = InMemoryEntitlementRepository::default();
    let trial_usage = EntitlementTrialUsageLookup::new(
        entitlements.clone(),
        InMemoryLessonCompletionRepository::default(),
        InMemoryVideoRepository::default(),
    );
    App {
        save: interface::coach_booking_practices_router(
            SaveMyCoachBookingPractice::new(practices.clone(), clock.clone()),
            FakeTokens,
        ),
        done: interface::my_booking_practices_router(
            MarkMyBookingPracticeDone::new(practices.clone(), clock.clone()),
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
            .with_practices(practices.clone()),
            FakeTokens,
        ),
        coach_bookings: interface::coach_bookings_router(
            ListCoachBookings::new(
                bookings.clone(),
                InMemoryLiveLessonSessionRepository::default(),
                ProfileStudentDisplayNameLookup::new(accounts.clone()),
                clock.clone(),
            )
            .with_practices(practices.clone()),
            FakeTokens,
        ),
        headquarters_list: interface::headquarters_bookings_router(
            ListBookings::new(
                bookings.clone(),
                ProfileCoachAccountLookup::new(accounts.clone()),
                ProfileCoachDisplayNameLookup::new(accounts.clone()),
                ProfileStudentDisplayNameLookup::new(accounts.clone()),
                clock.clone(),
            ),
            FakeTokens,
        ),
        headquarters_detail: interface::headquarters_booking_detail_router(
            GetBooking::new(
                bookings,
                ProfileCoachDisplayNameLookup::new(accounts.clone()),
                ProfileStudentDisplayNameLookup::new(accounts),
            ),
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
    // ルートが無いときの 404 は本文が空。落とさず、各 assert の status の検査で落とす
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value, text)
}

/// コーチの保存。500 以外で本文がある応答は admin-web の契約で検査する。`path_id` は生の文字列。
async fn put_raw(
    app: &App,
    path_id: &str,
    token: Option<&str>,
    raw_body: &str,
) -> (StatusCode, Value, String) {
    let (status, value, text) = send(
        &app.save,
        Method::PUT,
        &format!("/coaches/me/bookings/{path_id}/practice"),
        token,
        Some(raw_body.to_string()),
    )
    .await;
    if status != StatusCode::INTERNAL_SERVER_ERROR && !text.is_empty() {
        support::Contract::load("admin-web").assert_response("put", SAVE_TEMPLATE, status, &value);
    }
    (status, value, text)
}

async fn put(app: &App, booking: u128, token: &str, body: &str) -> (StatusCode, Value) {
    let (status, value, _) = put_raw(
        app,
        &id_of(booking),
        Some(token),
        &json!({ "body": body }).to_string(),
    )
    .await;
    (status, value)
}

/// 記録（`PUT`）・取り消し（`DELETE`）。`path_id` は生の文字列。契約は student-app。
async fn done_raw(
    app: &App,
    method: Method,
    path_id: &str,
    token: Option<&str>,
) -> (StatusCode, Value, String) {
    let contract_method = method.as_str().to_lowercase();
    let (status, value, text) = send(
        &app.done,
        method,
        &format!("/bookings/{path_id}/practice/done"),
        token,
        None,
    )
    .await;
    if status != StatusCode::INTERNAL_SERVER_ERROR && !text.is_empty() {
        support::Contract::load("student-app").assert_response(
            &contract_method,
            DONE_TEMPLATE,
            status,
            &value,
        );
    }
    (status, value, text)
}

async fn mark(app: &App, booking: u128, token: &str) -> (StatusCode, Value) {
    let (status, value, _) = done_raw(app, Method::PUT, &id_of(booking), Some(token)).await;
    (status, value)
}

async fn unmark(app: &App, booking: u128, token: &str) -> (StatusCode, Value) {
    let (status, value, _) = done_raw(app, Method::DELETE, &id_of(booking), Some(token)).await;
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

async fn coach_list(app: &App) -> Value {
    let (status, body, _) = send(
        &app.coach_bookings,
        Method::GET,
        "/coaches/me/bookings",
        Some(COACH_TOKEN),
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

fn prev_practice() -> Value {
    json!({ "body": "サーブのトスを 10 回", "updated_at": "2026-11-01T03:00:00Z", "done_at": "2026-11-01T04:00:00Z" })
}

#[tokio::test]
async fn coach_save_returns_200_and_a_rewrite_keeps_done_at() {
    let app = app().await;
    // 開始後で練習が無い予約に初めて残す: 前後の空白を除き、改行は残す。done_at は null
    let (status, body) = put(
        &app,
        STARTED_BLANK,
        COACH_TOKEN,
        "  ラリーを 20 回続ける\n二つ目は後で \n",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        json!({ "body": "ラリーを 20 回続ける\n二つ目は後で", "updated_at": "2026-11-01T05:00:00Z", "done_at": null })
    );
    // 生徒が記録した練習を 1 時間後に書き直す: 本文と updated_at だけ変わり、done_at は保つ
    app.set_now(nov1(6));
    let (status, body) = put(&app, PREV, COACH_TOKEN, "トスを 20 回").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        json!({ "body": "トスを 20 回", "updated_at": "2026-11-01T06:00:00Z", "done_at": "2026-11-01T04:00:00Z" })
    );
    // 一覧も新しい方だけ（履歴は持たない）
    assert_eq!(item(&coach_list(&app).await, PREV)["practice"], body);
}

#[tokio::test]
async fn a_coach_can_save_from_the_exact_start() {
    let app = app().await;
    // NEXT は 10 時開始。開始の 1 秒前は 409 slot_not_started、ちょうどから 200
    app.set_now(nov1(10) - Duration::from_secs(1));
    let (status, body) = put(&app, NEXT, COACH_TOKEN, "始まる直前").await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "slot_not_started", "{body}");
    app.set_now(nov1(10));
    let (status, body) = put(&app, NEXT, COACH_TOKEN, "始まった").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["body"], "始まった");
}

#[tokio::test]
async fn coach_save_refuses_in_the_documented_order() {
    let app = app().await;
    let valid = json!({ "body": "練習" }).to_string();
    let invalid = json!({ "body": "" }).to_string();

    // 1. コーチ以外は 403（本文が不正でも・id が不正でも先）。トークンなしは 401
    for token in [STUDENT, HEADQUARTERS] {
        for (path_id, raw) in [
            (id_of(STARTED_BLANK), valid.clone()),
            (id_of(STARTED_BLANK), invalid.clone()),
            ("not-a-uuid".to_string(), invalid.clone()),
        ] {
            let (status, value, text) = put_raw(&app, &path_id, Some(token), &raw).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{token}: {text}");
            assert_eq!(value["code"], "forbidden", "{token}: {text}");
        }
    }
    for token in [None, Some("garbage")] {
        let (status, _, text) = put_raw(&app, &id_of(STARTED_BLANK), token, &valid).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{token:?}: {text}");
    }

    // 2. UUID でない id は 404（本文が不正でも 422 より先）
    for path_id in ["not-a-uuid", "100"] {
        let (status, value, text) = put_raw(&app, path_id, Some(COACH_TOKEN), &invalid).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path_id}: {text}");
        assert_eq!(value["code"], "not_found", "{path_id}: {text}");
    }

    // 3. 本文が不正なら 422（無い予約・他コーチの予約・キャンセル済み・開始前でも 404・409 より先）
    for booking in [999, OF_OTHER_COACH, CANCELLED_FUTURE, NO_PRACTICE] {
        let (status, value, text) =
            put_raw(&app, &id_of(booking), Some(COACH_TOKEN), &invalid).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{booking}: {text}"
        );
        assert_eq!(value["code"], "validation_failed", "{booking}: {text}");
    }

    // 4. 無い予約・他コーチの予約は 404（他コーチの練習は変わらない）
    for booking in [999, OF_OTHER_COACH] {
        let (status, value, text) = put_raw(&app, &id_of(booking), Some(COACH_TOKEN), &valid).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{booking}: {text}");
        assert_eq!(value["code"], "not_found", "{booking}: {text}");
    }
    let (status, value, text) = put_raw(
        &app,
        &id_of(OF_OTHER_COACH),
        Some(OTHER_COACH_TOKEN),
        &json!({ "body": "自分の予約" }).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(value["body"], "自分の予約");

    // 5. キャンセル済みは 409 invalid_booking_state（開始前でも開始後でも。開始前の slot_not_started より先）
    for booking in [CANCELLED_FUTURE, CANCELLED_STARTED, CANCELLED_NO_PRACTICE] {
        let (status, body) = put(&app, booking, COACH_TOKEN, "書き直したい").await;
        assert_eq!(status, StatusCode::CONFLICT, "{booking}: {body}");
        assert_eq!(body["code"], "invalid_booking_state", "{booking}: {body}");
    }

    // 6. 開始前は 409 slot_not_started
    for booking in [NEXT, NO_PRACTICE] {
        let (status, body) = put(&app, booking, COACH_TOKEN, "まだ書けない").await;
        assert_eq!(status, StatusCode::CONFLICT, "{booking}: {body}");
        assert_eq!(body["code"], "slot_not_started", "{booking}: {body}");
    }

    // 断られた予約には何も残らず、元の練習も変わらない
    let list = coach_list(&app).await;
    for booking in [NEXT, NO_PRACTICE] {
        assert!(item(&list, booking)["practice"].is_null(), "{booking}");
    }
    assert_eq!(item(&list, PREV)["practice"], prev_practice());
    assert!(!list.to_string().contains("まだ書けない"), "{list}");
}

#[tokio::test]
async fn coach_save_invalid_bodies_are_422() {
    let app = app().await;
    let too_long = "あ".repeat(301);
    for (label, raw) in [
        ("空", json!({ "body": "" }).to_string()),
        ("空白だけ", json!({ "body": " \n\t　" }).to_string()),
        ("301 文字", json!({ "body": too_long }).to_string()),
        (
            "空白を除いて 301 文字",
            json!({ "body": format!(" {} ", "い".repeat(301)) }).to_string(),
        ),
        ("body なし", json!({}).to_string()),
        ("文字列でない", json!({ "body": 5 }).to_string()),
        ("null", json!({ "body": null }).to_string()),
        ("壊れた JSON", "{\"body\": ".to_string()),
    ] {
        let (status, value, text) =
            put_raw(&app, &id_of(STARTED_BLANK), Some(COACH_TOKEN), &raw).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{label}: {text}");
        assert_eq!(value["code"], "validation_failed", "{label}: {text}");
        assert!(
            !text.contains("あああ") && !text.contains("いいい"),
            "{label}: 誤りの応答に本文を載せない: {text}"
        );
    }
    assert!(item(&coach_list(&app).await, STARTED_BLANK)["practice"].is_null());

    // 300 文字ちょうど（バイトでなく文字で数える。前後の空白は数えない）は通る
    let exact = "あ".repeat(300);
    let (status, body) = put(&app, STARTED_BLANK, COACH_TOKEN, &format!("  {exact}\n")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["body"], exact.as_str());
}

#[tokio::test]
async fn mark_and_unmark_are_idempotent_and_keep_the_body() {
    let app = app().await;
    // 生徒 2 の開始後の予約 105 には、まだ記録が無い
    let (status, first) = mark(&app, OF_OTHER_STUDENT, OTHER_STUDENT).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    assert_eq!(
        first,
        json!({ "body": "別の生徒の練習", "updated_at": "2026-11-01T04:00:00Z", "done_at": "2026-11-01T05:00:00Z" })
    );
    // もう一度押しても 200 で、done_at は最初のまま（1 時間後でも）
    app.set_now(nov1(6));
    let (status, again) = mark(&app, OF_OTHER_STUDENT, OTHER_STUDENT).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again, first);
    // 取り消し: done_at だけ null に戻り、本文と updated_at は変わらない。もう一度でも 200
    for _ in 0..2 {
        let (status, cleared) = unmark(&app, OF_OTHER_STUDENT, OTHER_STUDENT).await;
        assert_eq!(status, StatusCode::OK, "{cleared}");
        assert_eq!(
            cleared,
            json!({ "body": "別の生徒の練習", "updated_at": "2026-11-01T04:00:00Z", "done_at": null })
        );
    }
    // 記録し直せる（取り消し後は新しい時刻）
    let (status, remarked) = mark(&app, OF_OTHER_STUDENT, OTHER_STUDENT).await;
    assert_eq!(status, StatusCode::OK, "{remarked}");
    assert_eq!(remarked["done_at"], "2026-11-01T06:00:00Z");

    // 生徒 1 の前回の回 100: 生徒の一覧の 2 か所（100 の practice と、次の回 101 の previous_practice.practice）は同じ表示
    let (status, cleared) = unmark(&app, PREV, STUDENT).await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    assert!(cleared["done_at"].is_null(), "{cleared}");
    let list = my_list(&app).await;
    assert_eq!(item(&list, PREV)["practice"], cleared);
    assert_eq!(item(&list, NEXT)["previous_practice"]["practice"], cleared);
    // コーチの一覧も同じ done_at
    let coaches = coach_list(&app).await;
    assert_eq!(item(&coaches, PREV)["practice"], cleared);
    let (status, marked) = mark(&app, PREV, STUDENT).await;
    assert_eq!(status, StatusCode::OK, "{marked}");
    assert_eq!(marked["done_at"], "2026-11-01T06:00:00Z");
    assert_eq!(
        item(&my_list(&app).await, NEXT)["previous_practice"]["practice"],
        marked
    );
}

#[tokio::test]
async fn mark_and_unmark_refuse_in_the_documented_order() {
    let app = app().await;
    for method in [Method::PUT, Method::DELETE] {
        // 生徒以外は 403（id が不正でも先）。トークンなしは 401
        for token in [COACH_TOKEN, HEADQUARTERS] {
            for path_id in [id_of(PREV), "not-a-uuid".to_string()] {
                let (status, value, text) =
                    done_raw(&app, method.clone(), &path_id, Some(token)).await;
                assert_eq!(status, StatusCode::FORBIDDEN, "{method} {token}: {text}");
                assert_eq!(value["code"], "forbidden", "{method} {token}: {text}");
            }
        }
        for token in [None, Some("garbage")] {
            let (status, _, text) = done_raw(&app, method.clone(), &id_of(PREV), token).await;
            assert_eq!(
                status,
                StatusCode::UNAUTHORIZED,
                "{method} {token:?}: {text}"
            );
        }
        // 404: UUID でない id・無い予約・他人の予約（練習がある・無い）・練習が無い自分の予約
        for (label, path_id) in [
            ("UUID でない", "not-a-uuid".to_string()),
            ("数字", "100".to_string()),
            ("無い予約", id_of(999)),
            ("他人の予約（練習あり）", id_of(OF_OTHER_STUDENT)),
            ("他人の予約（練習なし）", id_of(STARTED_BLANK)),
            ("練習が無い自分の予約", id_of(NO_PRACTICE)),
            ("練習が無い次の回", id_of(NEXT)),
        ] {
            let (status, value, text) =
                done_raw(&app, method.clone(), &path_id, Some(STUDENT)).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{method} {label}: {text}");
            assert_eq!(value["code"], "not_found", "{method} {label}: {text}");
        }
        // 409 invalid_booking_state: キャンセル済み（練習がある・無い。開始の前後を問わない）。練習が無くても 404 より先
        for booking in [CANCELLED_FUTURE, CANCELLED_STARTED, CANCELLED_NO_PRACTICE] {
            let (status, value, text) =
                done_raw(&app, method.clone(), &id_of(booking), Some(STUDENT)).await;
            assert_eq!(status, StatusCode::CONFLICT, "{method} {booking}: {text}");
            assert_eq!(
                value["code"], "invalid_booking_state",
                "{method} {booking}: {text}"
            );
        }
    }
    // 断られても、ほかの人・ほかの予約の練習は変わらない
    let list = my_list(&app).await;
    assert_eq!(item(&list, PREV)["practice"], prev_practice());
    assert!(item(&list, NEXT)["practice"].is_null());
    assert!(item(&list, NO_PRACTICE)["practice"].is_null());
    let (status, body) = mark(&app, OF_OTHER_STUDENT, OTHER_STUDENT).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["done_at"], "2026-11-01T05:00:00Z");
}

#[tokio::test]
async fn coach_list_carries_practice_editable_from_and_previous_practice() {
    let app = app().await;
    let list = coach_list(&app).await;

    // 練習のある開始後の予約: practice と、残せる境目（開始時刻）。前回の回は無い
    let prev = item(&list, PREV);
    assert_eq!(prev["practice"], prev_practice());
    assert_eq!(prev["practice_editable_from"], "2026-11-01T01:00:00Z");
    assert!(prev["previous_practice"].is_null(), "{prev}");

    // 次の回: 練習は無く境目は開始時刻。前回の回（100。キャンセル済みの 103 は飛ばす）の練習が載る
    let next = item(&list, NEXT);
    assert!(next["practice"].is_null(), "{next}");
    assert_eq!(next["practice_editable_from"], "2026-11-01T10:00:00Z");
    assert_eq!(
        next["previous_practice"],
        json!({
            "booking_id": id_of(PREV),
            "starts_at": "2026-11-01T01:00:00Z",
            "practice": prev_practice(),
        })
    );
    // 次の回より先の予約には載らない
    assert!(item(&list, NO_PRACTICE)["previous_practice"].is_null());
    assert_eq!(
        item(&list, NO_PRACTICE)["practice_editable_from"],
        "2026-11-01T12:00:00Z"
    );

    // キャンセル済み（開始の前後を問わず・練習が残っていても）: practice も境目も null。練習の文は出ない
    for booking in [CANCELLED_FUTURE, CANCELLED_STARTED, CANCELLED_NO_PRACTICE] {
        let cancelled = item(&list, booking);
        assert!(cancelled["practice"].is_null(), "{booking}: {cancelled}");
        assert!(
            cancelled["practice_editable_from"].is_null(),
            "{booking}: {cancelled}"
        );
    }
    let text = list.to_string();
    assert!(!text.contains("消える予約の練習"), "{text}");
    assert!(!text.contains("始まって消えた練習"), "{text}");

    // 別の生徒: 練習のある回はそのまま。次の回（107）の前回の回（106）に練習が無ければ、さらに前の回（105）の練習は出さない
    assert_eq!(
        item(&list, OF_OTHER_STUDENT)["practice"]["body"],
        "別の生徒の練習"
    );
    assert!(item(&list, STARTED_BLANK)["practice"].is_null());
    assert!(
        item(&list, NEXT_OF_OTHER_STUDENT)["previous_practice"].is_null(),
        "{}",
        item(&list, NEXT_OF_OTHER_STUDENT)
    );

    // 別のコーチの予約は一覧に出ず、その練習の文も出ない
    assert!(
        list["bookings"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["booking"]["booking_id"] != id_of(OF_OTHER_COACH).as_str()),
        "{list}"
    );
    assert!(!text.contains("別のコーチの練習"), "{text}");

    // 保存した練習は次の回の previous_practice にも出る（同じ内容・同じ done_at）
    let (status, saved) = put(&app, STARTED_BLANK, COACH_TOKEN, "フォアの打点").await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let list = coach_list(&app).await;
    assert_eq!(item(&list, STARTED_BLANK)["practice"], saved);
    assert_eq!(
        item(&list, NEXT_OF_OTHER_STUDENT)["previous_practice"]["practice"],
        saved
    );
    assert_eq!(
        item(&list, NEXT_OF_OTHER_STUDENT)["previous_practice"]["booking_id"],
        id_of(STARTED_BLANK).as_str()
    );
}

#[tokio::test]
async fn my_list_carries_practice_and_previous_practice_without_the_editable_boundary() {
    let app = app().await;
    let list = my_list(&app).await;

    assert_eq!(item(&list, PREV)["practice"], prev_practice());
    let next = item(&list, NEXT);
    assert!(next["practice"].is_null(), "{next}");
    assert_eq!(
        next["previous_practice"],
        json!({
            "booking_id": id_of(PREV),
            "starts_at": "2026-11-01T01:00:00Z",
            "practice": prev_practice(),
        })
    );
    // 練習のない予約・キャンセル済みの予約には載せない。練習が残っていても
    for booking in [
        NO_PRACTICE,
        CANCELLED_FUTURE,
        CANCELLED_STARTED,
        CANCELLED_NO_PRACTICE,
    ] {
        let other = item(&list, booking);
        assert!(other["practice"].is_null(), "{booking}: {other}");
        assert!(other["previous_practice"].is_null(), "{booking}: {other}");
    }
    // 別のコーチとの予約（108）の練習は、その予約そのものに載る。同じコーチの次の回の前回の回にはならない
    assert_eq!(
        item(&list, OF_OTHER_COACH)["practice"]["body"],
        "別のコーチの練習"
    );
    // コーチが直せる境目は生徒には返さない（どの項目にも出ない）
    let text = list.to_string();
    assert!(!text.contains("practice_editable_from"), "{text}");
    assert!(!text.contains("消える予約の練習"), "{text}");
    assert!(!text.contains("始まって消えた練習"), "{text}");
    // 別の生徒の練習は出ない
    assert!(!text.contains("別の生徒の練習"), "{text}");
}

#[tokio::test]
async fn headquarters_views_and_booking_bodies_never_carry_the_practice() {
    let app = app().await;
    let (status, saved) = put(&app, STARTED_BLANK, COACH_TOKEN, "本部には見せない").await;
    assert_eq!(status, StatusCode::OK, "{saved}");

    // 本部の一覧: 練習のある予約を含めて、どの項目にも practice もその本文も出ない
    let (status, list, text) = send(
        &app.headquarters_list,
        Method::GET,
        "/bookings?from=2026-11-01&to=2026-11-02",
        Some(HEADQUARTERS),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(list["bookings"].as_array().unwrap().len() >= 10, "{text}");
    for word in [
        "practice",
        "サーブのトスを 10 回",
        "本部には見せない",
        "別のコーチの練習",
    ] {
        assert!(
            !text.contains(word),
            "listBookings に {word} が出た: {text}"
        );
    }

    // 本部の詳細
    for booking in [PREV, STARTED_BLANK, OF_OTHER_COACH] {
        let (status, _, text) = send(
            &app.headquarters_detail,
            Method::GET,
            &format!("/bookings/{}", id_of(booking)),
            Some(HEADQUARTERS),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{text}");
        for word in ["practice", "サーブのトスを 10 回", "本部には見せない"] {
            assert!(!text.contains(word), "getBooking に {word} が出た: {text}");
        }
    }

    // 2 つの一覧の `booking`（Booking の応答）にも出ない
    for list in [my_list(&app).await, coach_list(&app).await] {
        for item in list["bookings"].as_array().unwrap() {
            assert!(!item["booking"].to_string().contains("practice"), "{item}");
        }
    }
}
