//! 予約の「やりたいこと」（glossary の `booking_lesson_goal`）の HTTP の口の統合テスト。
//! 生徒の保存（student-app の `saveMyBookingLessonGoal`。`PUT /bookings/{booking_id}/lesson-goal`）と、それを載せる 2 つの一覧
//! （student-app の `listMyBookings` の `lesson_goal`・`lesson_goal_editable_until`、admin-web の `listMyCoachBookings` の
//! `lesson_goal`）、本部の一覧・詳細（`listBookings`・`getBooking`）に出ないこと（W4・W5）を、application の in_memory の
//! 偽物で組み、応答を契約（OpenAPI）で検査する。
//!
//! 受け入れの試験（作り手より先に書いた）。作り手が満たす形:
//! - `interface::my_booking_lesson_goals_router(SaveMyBookingLessonGoal, tokens) -> Router`（生徒だけ。
//!   `PUT /bookings/{booking_id}/lesson-goal`）
//! - `interface::my_bookings_router(ListMyBookings<..>.with_lesson_goals(goals), tokens)`・
//!   `interface::coach_bookings_router(ListCoachBookings<..>.with_lesson_goals(goals), tokens)` が、`with_lesson_goals` で
//!   差し替えた保存先の型のまま受け取れる（今は既定の `NoBookingLessonGoals` の型だけ）
//! - 誤りの対応: `SaveBookingLessonGoalError` を 404 `not_found` / 409 `invalid_booking_state` / 409 `booking_already_started` /
//!   503 に写す。本文の誤り・JSON として読めない・`body` が無い/文字列でない→422 `validation_failed`。
//!   本文は前後の空白を除き、1〜300 文字（Unicode のスカラー値）。code の文字列は interface のマッパーにだけ置く。
//!
//! 条件と試験の対応:
//! - 200 で `BookingLessonGoal`（`body`・`updated_at` だけ）・前後の空白を除き改行は残す → `save_returns_200_with_body_and_updated_at_only`
//! - 2 回目の保存で置き換わる（`updated_at` が進む）→ `a_second_save_replaces_the_first`
//! - 本人でない・無い予約・UUID でない id は 404 → `another_students_missing_and_malformed_booking_ids_are_404`
//! - 生徒以外は 403、トークンなしは 401 → `only_students_can_save_and_the_goal_is_not_written_otherwise`
//! - キャンセル済みは 409 `invalid_booking_state`（開始後でもこちら）・開始後と開始ちょうどは 409 `booking_already_started`、
//!   どちらも前の本文は変わらない → `cancelled_and_started_bookings_are_409_and_keep_the_saved_goal`
//! - 空・空白だけ・301 文字・`body` なし・文字列でない・壊れた JSON は 422、300 文字ちょうどは 200、誤りの応答に本文を載せない
//!   → `invalid_bodies_are_422_and_the_limit_is_300_characters`
//! - listMyBookings: 書いた予約は `lesson_goal` と `lesson_goal_editable_until`（開始時刻）、書いていない予約は `lesson_goal` が
//!   null で境目は出る、キャンセル済みは両方 null・開始後は境目だけ null（本文は返す） → `my_bookings_carry_the_goal_and_the_deadline`
//! - listMyCoachBookings: 書いた予約に `lesson_goal`、書いていない・キャンセル済みには載せない →
//!   `coach_bookings_carry_the_goal_except_for_cancelled_bookings`
//! - 本部の `listBookings`・`getBooking` と、2 つの一覧の `booking` には出ない → `headquarters_views_and_booking_bodies_never_carry_the_goal`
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
        InMemoryAccountRepository, InMemoryBookingLessonGoalRepository, InMemoryBookingRepository,
        InMemoryEntitlementRepository, InMemoryLessonCompletionRepository,
        InMemoryLiveLessonSessionRepository, InMemorySlotRepository, InMemoryVideoRepository,
    },
    profile::{
        ProfileCoachAccountLookup, ProfileCoachDisplayNameLookup, ProfileCoachIntroductionLookup,
        ProfileStudentDisplayNameLookup,
    },
    scheduling::{
        BookingLessonGoalRepository, BookingRepository, GetBooking, ListBookings,
        ListCoachBookings, ListMyBookings, SaveMyBookingLessonGoal, booking_id_uuid,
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
        Booking, BookingId, BookingLessonGoal, BookingLessonGoalBody, Slot, SlotId, SlotSeats,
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
const HEADQUARTERS: &str = "headquarters:900";
const COACH: AccountId = AccountId::from_u128(9);

const SAVE_TEMPLATE: &str = "/bookings/{booking_id}/lesson-goal";

/// 2026-11-01 の `hour` 時（UTC）。
fn nov1(hour: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_793_491_200 + hour * 3600)
}

/// 今は 2026-11-01T05:00:00Z。
fn now() -> SystemTime {
    nov1(5)
}

fn slot(id: u128, starts_hour: u64) -> Slot {
    Slot::restore(
        SlotId::from_u128(id),
        COACH,
        Sport::Tennis,
        nov1(starts_hour),
        nov1(starts_hour + 1),
        SlotStatus::Open,
        SlotSeats::default(),
    )
    .unwrap()
}

/// 予約（生徒 `student` が枠 `slot_id` を予約した）。
const OPEN_FUTURE: u128 = 100; // 10 時開始。生徒 1。書ける
const CANCELLED_FUTURE: u128 = 101; // 11 時開始。生徒 1。書いてからキャンセル
const STARTED: u128 = 102; // 1 時開始（開始後）。生徒 1。開始前に書いた
const NO_GOAL: u128 = 103; // 12 時開始。生徒 1。書いていない
const OF_OTHER_STUDENT: u128 = 104; // 13 時開始。生徒 2
const STARTS_NOW: u128 = 105; // 5 時開始（今ちょうど）。生徒 1
const CANCELLED_STARTED: u128 = 106; // 2 時開始（開始後）。生徒 1。キャンセル済み

struct App {
    save: Router,
    my_bookings: Router,
    coach_bookings: Router,
    headquarters_list: Router,
    headquarters_detail: Router,
    goals: InMemoryBookingLessonGoalRepository,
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

/// 開始前（時刻 `at`）に `student` が予約 `id` に書いたことにして、保存先に直に入れる。
async fn seed(
    goals: &InMemoryBookingLessonGoalRepository,
    id: u128,
    student: &str,
    text: &str,
    at: SystemTime,
) {
    let student = account(student);
    let body = BookingLessonGoalBody::parse(text).unwrap();
    goals
        .save(BookingId::from_u128(id), move |booking, previous| {
            BookingLessonGoal::write(booking, student, previous, body, at)
        })
        .await
        .unwrap();
}

/// 世界（コーチ 9 の枠。今は 11/1 05:00Z）。書いた分: 100「サーブ」・101（キャンセル済み）・102（開始後）・104（生徒 2）。
async fn app() -> App {
    let slots = InMemorySlotRepository::with_slots([
        slot(1, 10),
        slot(2, 11),
        slot(3, 1),
        slot(4, 12),
        slot(5, 13),
        slot(6, 5),
        slot(7, 2),
    ]);
    let bookings = InMemoryBookingRepository::new(slots);
    for (id, student, slot) in [
        (OPEN_FUTURE, STUDENT, 1),
        (CANCELLED_FUTURE, STUDENT, 2),
        (STARTED, STUDENT, 3),
        (NO_GOAL, STUDENT, 4),
        (OF_OTHER_STUDENT, OTHER_STUDENT, 5),
        (STARTS_NOW, STUDENT, 6),
        (CANCELLED_STARTED, STUDENT, 7),
    ] {
        reserve(&bookings, id, student, slot).await;
    }
    let goals = InMemoryBookingLessonGoalRepository::new(bookings.clone());
    seed(&goals, OPEN_FUTURE, STUDENT, "サーブを見てほしい", nov1(3)).await;
    seed(&goals, CANCELLED_FUTURE, STUDENT, "消える予約の分", nov1(3)).await;
    seed(&goals, STARTED, STUDENT, "始まった予約の分", nov1(0)).await;
    seed(
        &goals,
        CANCELLED_STARTED,
        STUDENT,
        "始まって消えた分",
        nov1(0),
    )
    .await;
    seed(
        &goals,
        OF_OTHER_STUDENT,
        OTHER_STUDENT,
        "別の生徒の分",
        nov1(3),
    )
    .await;
    cancel(&bookings, CANCELLED_FUTURE, STUDENT).await;
    cancel(&bookings, CANCELLED_STARTED, STUDENT).await;

    let clock = SharedClock(Arc::new(Mutex::new(now())));
    let accounts = InMemoryAccountRepository::default();
    let entitlements = InMemoryEntitlementRepository::default();
    let trial_usage = EntitlementTrialUsageLookup::new(
        entitlements.clone(),
        InMemoryLessonCompletionRepository::default(),
        InMemoryVideoRepository::default(),
    );
    App {
        save: interface::my_booking_lesson_goals_router(
            SaveMyBookingLessonGoal::new(goals.clone(), clock.clone()),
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
            .with_lesson_goals(goals.clone()),
            FakeTokens,
        ),
        coach_bookings: interface::coach_bookings_router(
            ListCoachBookings::new(
                bookings.clone(),
                InMemoryLiveLessonSessionRepository::default(),
                ProfileStudentDisplayNameLookup::new(accounts.clone()),
                clock.clone(),
            )
            .with_lesson_goals(goals.clone()),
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
        goals,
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

/// 保存。500 以外で本文がある応答は student-app の契約で検査する。`path` の id は生の文字列。
async fn put_raw(
    app: &App,
    path_id: &str,
    token: Option<&str>,
    raw_body: &str,
) -> (StatusCode, Value, String) {
    let (status, value, text) = send(
        &app.save,
        Method::PUT,
        &format!("/bookings/{path_id}/lesson-goal"),
        token,
        Some(raw_body.to_string()),
    )
    .await;
    if status != StatusCode::INTERNAL_SERVER_ERROR && !text.is_empty() {
        support::Contract::load("student-app").assert_response(
            "put",
            SAVE_TEMPLATE,
            status,
            &value,
        );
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

#[tokio::test]
async fn save_returns_200_with_body_and_updated_at_only() {
    let app = app().await;
    let (status, body) = put(
        &app,
        NO_GOAL,
        STUDENT,
        "  サーブを見てほしい\n二つ目は後で \n",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        json!({ "body": "サーブを見てほしい\n二つ目は後で", "updated_at": "2026-11-01T05:00:00Z" })
    );
    // 一覧にも同じ内容で出る
    let listed = item(&my_list(&app).await, NO_GOAL);
    assert_eq!(listed["lesson_goal"], body);
}

#[tokio::test]
async fn a_second_save_replaces_the_first() {
    let app = app().await;
    let (status, first) = put(&app, NO_GOAL, STUDENT, "最初に書いたこと").await;
    assert_eq!(status, StatusCode::OK, "{first}");
    app.set_now(nov1(6));
    let (status, second) = put(&app, NO_GOAL, STUDENT, "書き直したこと").await;
    assert_eq!(status, StatusCode::OK, "{second}");
    assert_eq!(
        second,
        json!({ "body": "書き直したこと", "updated_at": "2026-11-01T06:00:00Z" })
    );
    // 履歴は持たない: 一覧には新しい方だけ
    let listed = item(&my_list(&app).await, NO_GOAL);
    assert_eq!(listed["lesson_goal"], second);
}

#[tokio::test]
async fn another_students_missing_and_malformed_booking_ids_are_404() {
    let app = app().await;
    let body = json!({ "body": "書きたいこと" }).to_string();
    let missing = id_of(999);
    for (label, path_id) in [
        ("別の生徒の予約", id_of(OF_OTHER_STUDENT)),
        ("無い予約", missing),
        ("UUID でない", "not-a-uuid".to_string()),
        ("数字", "100".to_string()),
    ] {
        let (status, value, text) = put_raw(&app, &path_id, Some(STUDENT), &body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{label}: {text}");
        assert_eq!(value["code"], "not_found", "{label}: {text}");
    }
    // 別の生徒の予約の本文は変わらない（生徒 2 が見ると元のまま）
    let stored = app
        .goals
        .find_many(
            &[BookingId::from_u128(OF_OTHER_STUDENT)]
                .into_iter()
                .collect(),
        )
        .await
        .unwrap();
    assert_eq!(
        stored[&BookingId::from_u128(OF_OTHER_STUDENT)]
            .body()
            .as_str(),
        "別の生徒の分"
    );
}

#[tokio::test]
async fn only_students_can_save_and_the_goal_is_not_written_otherwise() {
    let app = app().await;
    let body = json!({ "body": "書きたいこと" }).to_string();
    for token in [COACH_TOKEN, HEADQUARTERS] {
        let (status, value, text) = put_raw(&app, &id_of(NO_GOAL), Some(token), &body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{token}: {text}");
        assert_eq!(value["code"], "forbidden", "{token}: {text}");
    }
    for token in [None, Some("garbage")] {
        let (status, _, text) = put_raw(&app, &id_of(NO_GOAL), token, &body).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{token:?}: {text}");
    }
    let listed = item(&my_list(&app).await, NO_GOAL);
    assert!(listed["lesson_goal"].is_null(), "{listed}");
}

#[tokio::test]
async fn cancelled_and_started_bookings_are_409_and_keep_the_saved_goal() {
    let app = app().await;
    // キャンセル済み（開始前）・キャンセル済みで開始後: どちらも invalid_booking_state（開始後でもキャンセルが先）
    for booking in [CANCELLED_FUTURE, CANCELLED_STARTED] {
        let (status, body) = put(&app, booking, STUDENT, "書き直したい").await;
        assert_eq!(status, StatusCode::CONFLICT, "{booking}: {body}");
        assert_eq!(body["code"], "invalid_booking_state", "{booking}: {body}");
    }
    // 開始後・開始時刻ちょうど（境目は書けない）
    for booking in [STARTED, STARTS_NOW] {
        let (status, body) = put(&app, booking, STUDENT, "書き直したい").await;
        assert_eq!(status, StatusCode::CONFLICT, "{booking}: {body}");
        assert_eq!(body["code"], "booking_already_started", "{booking}: {body}");
    }
    // 開始の 1 秒前なら書ける
    app.set_now(nov1(5) - Duration::from_secs(1));
    let (status, body) = put(&app, STARTS_NOW, STUDENT, "始まる直前").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    app.set_now(now());
    // 断られた予約の本文は変わらない（コーチの一覧で、開始後の予約の元の本文が読める）
    let listed = item(&coach_list(&app).await, STARTED);
    assert_eq!(listed["lesson_goal"]["body"], "始まった予約の分");
}

#[tokio::test]
async fn invalid_bodies_are_422_and_the_limit_is_300_characters() {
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
        let (status, value, text) = put_raw(&app, &id_of(NO_GOAL), Some(STUDENT), &raw).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{label}: {text}");
        assert_eq!(value["code"], "validation_failed", "{label}: {text}");
        assert!(
            !text.contains("あああ") && !text.contains("いいい"),
            "{label}: 誤りの応答に本文を載せない: {text}"
        );
    }
    let listed = item(&my_list(&app).await, NO_GOAL);
    assert!(listed["lesson_goal"].is_null(), "{listed}");

    // 300 文字ちょうど（バイトでなく文字で数える。前後の空白は数えない）は通る
    let exact = "あ".repeat(300);
    let (status, body) = put(&app, NO_GOAL, STUDENT, &format!("  {exact}\n")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["body"], exact.as_str());
}

#[tokio::test]
async fn my_bookings_carry_the_goal_and_the_deadline() {
    let app = app().await;
    let list = my_list(&app).await;

    // 書いた予約: 本文と updated_at、書ける境目は予約の開始時刻
    let written = item(&list, OPEN_FUTURE);
    assert_eq!(
        written["lesson_goal"],
        json!({ "body": "サーブを見てほしい", "updated_at": "2026-11-01T03:00:00Z" })
    );
    assert_eq!(
        written["lesson_goal_editable_until"],
        "2026-11-01T10:00:00Z"
    );

    // 書いていない予約: 未記入（null）。境目は出る（書き始められる）
    let empty = item(&list, NO_GOAL);
    assert!(empty["lesson_goal"].is_null(), "{empty}");
    assert_eq!(empty["lesson_goal_editable_until"], "2026-11-01T12:00:00Z");

    // キャンセル済み・開始後: 境目は null。開始ちょうども書けない
    for booking in [CANCELLED_FUTURE, CANCELLED_STARTED, STARTED, STARTS_NOW] {
        let closed = item(&list, booking);
        assert!(
            closed["lesson_goal_editable_until"].is_null(),
            "{booking}: {closed}"
        );
    }
    // キャンセル済みは書いてあっても lesson_goal も null
    for booking in [CANCELLED_FUTURE, CANCELLED_STARTED] {
        let closed = item(&list, booking);
        assert!(closed["lesson_goal"].is_null(), "{booking}: {closed}");
    }
    // 開始後で未キャンセル: 書いてあれば本文を返し、境目だけ null
    assert_eq!(
        item(&list, STARTED)["lesson_goal"]["body"],
        "始まった予約の分"
    );

    // 別の生徒の分は出ない（生徒 1 の一覧に別の生徒の予約自体が無い）
    assert!(!list.to_string().contains("別の生徒の分"), "{list}");

    // 保存した直後の一覧は新しい本文（保存と一覧が同じ保存先を読む）
    let (status, saved) = put(&app, OPEN_FUTURE, STUDENT, "書き直した").await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let again = item(&my_list(&app).await, OPEN_FUTURE);
    assert_eq!(again["lesson_goal"], saved);
}

#[tokio::test]
async fn coach_bookings_carry_the_goal_except_for_cancelled_bookings() {
    let app = app().await;
    let list = coach_list(&app).await;

    let written = item(&list, OPEN_FUTURE);
    assert_eq!(
        written["lesson_goal"],
        json!({ "body": "サーブを見てほしい", "updated_at": "2026-11-01T03:00:00Z" })
    );
    // 開始後の予約は（キャンセルされていなければ）載る
    assert_eq!(
        item(&list, STARTED)["lesson_goal"]["body"],
        "始まった予約の分"
    );
    assert_eq!(
        item(&list, OF_OTHER_STUDENT)["lesson_goal"]["body"],
        "別の生徒の分"
    );
    // 書いていない予約には載らない（null か項目なし）
    assert!(item(&list, NO_GOAL)["lesson_goal"].is_null());
    // キャンセル済みには、開始の前後を問わず載らない
    for booking in [CANCELLED_FUTURE, CANCELLED_STARTED] {
        let cancelled = item(&list, booking);
        assert!(cancelled["lesson_goal"].is_null(), "{booking}: {cancelled}");
    }
    assert!(!list.to_string().contains("消える予約の分"), "{list}");
    assert!(!list.to_string().contains("始まって消えた分"), "{list}");

    // 生徒が保存した内容は、次のコーチの一覧に出る
    let (status, saved) = put(&app, NO_GOAL, STUDENT, "フォアの打点").await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(item(&coach_list(&app).await, NO_GOAL)["lesson_goal"], saved);
}

#[tokio::test]
async fn headquarters_views_and_booking_bodies_never_carry_the_goal() {
    let app = app().await;
    let (status, saved) = put(&app, NO_GOAL, STUDENT, "本部には見せない").await;
    assert_eq!(status, StatusCode::OK, "{saved}");

    // 本部の一覧: 書いた予約を含めて、どの項目にも lesson_goal もその本文も出ない
    let (status, list, text) = send(
        &app.headquarters_list,
        Method::GET,
        "/bookings?from=2026-11-01&to=2026-11-02",
        Some(HEADQUARTERS),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(list["bookings"].as_array().unwrap().len() >= 7, "{text}");
    for word in ["lesson_goal", "サーブを見てほしい", "本部には見せない"] {
        assert!(
            !text.contains(word),
            "listBookings に {word} が出た: {text}"
        );
    }

    // 本部の詳細
    for booking in [OPEN_FUTURE, NO_GOAL] {
        let (status, _, text) = send(
            &app.headquarters_detail,
            Method::GET,
            &format!("/bookings/{}", id_of(booking)),
            Some(HEADQUARTERS),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{text}");
        for word in ["lesson_goal", "サーブを見てほしい", "本部には見せない"] {
            assert!(!text.contains(word), "getBooking に {word} が出た: {text}");
        }
    }

    // 2 つの一覧の `booking`（Booking の応答）にも出ない
    for list in [my_list(&app).await, coach_list(&app).await] {
        for item in list["bookings"].as_array().unwrap() {
            assert!(item["booking"].get("lesson_goal").is_none(), "{item}");
            assert!(
                item["booking"].to_string().find("lesson_goal").is_none(),
                "{item}"
            );
        }
    }
}
