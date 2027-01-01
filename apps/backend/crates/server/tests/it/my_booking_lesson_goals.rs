//! 予約の「やりたいこと」の保存（student-app の `saveMyBookingLessonGoal`。`PUT /bookings/{booking_id}/lesson-goal`）と、
//! 2 つの一覧（`listMyBookings` の `lesson_goal`・`lesson_goal_editable_until`、`listMyCoachBookings` の `lesson_goal`）を、
//! 保存先を Postgres にした組み立て（`server::router_with_postgres`）で通す。受け入れの試験（作り手より先に書いた）。
//!
//! 作り手が満たす形: `server` が `interface::my_booking_lesson_goals_router(..)` と、2 つの一覧の `with_lesson_goals(..)` を
//! `infra::PgBookingLessonGoalRepository` で組み立てる（`crates/server/src/features/` と `lib.rs` の repositories・
//! `ports.rs`・`assembly.rs`）。interface は infra に依存しない。
//!
//! 条件と試験の対応:
//! - 生徒の保存が 200 で `BookingLessonGoal`（`body`・`updated_at`）を返し、書き直しが置き換わる（`updated_at` が進む）。
//!   2 つの一覧が Postgres の本文を読む（`listMyBookings` は境目 = 予約の開始時刻、コーチの一覧は `lesson_goal`）
//!   → `save_replace_and_both_lists_in_postgres`
//! - キャンセル済みは 409 `invalid_booking_state`・開始後は 409 `booking_already_started`（保存は変わらない）、
//!   2 つの一覧はキャンセル済みに載せない・生徒の一覧は開始後に境目だけ null（本文は返す） → `cancelled_and_started_bookings_in_postgres`
//! - 別の生徒の予約・無い予約・UUID でない id は 404、コーチ・本部は 403、トークンなしは 401、空・301 文字・`body` なしは 422
//!   で、どれも保存されない → `refusals_in_postgres_leave_nothing_saved`
//! - 本部の `listBookings`・`getBooking` に出ない → `headquarters_views_do_not_carry_the_goal_in_postgres`
//! - 同時に 2 回書いても 1 件だけが残る（後に届いた方）→ `two_saves_at_the_same_time_leave_one_goal`
//!
//! 契約の形・全部の状態コードの細かい検査は interface の `tests/it/my_booking_lesson_goals.rs`。
//! 試験の入力は、この中に書いた固定のデータと、試験ごとの空の DB に作るものだけ（リポジトリの外の設定に頼らない）。
//!
//! Postgres が要るので既定では走らない（`#[ignore]`）。`DATABASE_URL` を設定して
//! `cargo test -p server --test it my_booking_lesson_goals:: -- --include-ignored` で走らせる。

use std::time::{Duration, SystemTime};

use application::{
    clock::SystemClock,
    identity::{RegisterAccount, RegisterAccountCommand, TokenClaims, TokenIssuer},
    in_memory::{FixedClock, RecordingAnalyticsSink},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use domain::{catalog::Sport, identity::Role};
use infra::{MockTokenService, PgAccountRepository};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

/// 2026-10-26T00:00:00Z
const NOW: Duration = Duration::from_secs(1_792_972_800);

/// 枠の開始（コーチ 1 人の 3 枠）。`NOW` より後。
const STARTS: [&str; 3] = [
    "2026-10-27T03:00:00Z",
    "2026-10-27T04:00:00Z",
    "2026-10-27T05:00:00Z",
];
const ENDS: [&str; 3] = [
    "2026-10-27T04:00:00Z",
    "2026-10-27T05:00:00Z",
    "2026-10-27T06:00:00Z",
];

fn clock_at(offset_secs: u64) -> FixedClock {
    FixedClock(SystemTime::UNIX_EPOCH + NOW + Duration::from_secs(offset_secs))
}

/// `NOW` に `offset_secs` 足した時刻を固定した組み立て（同じ DB に、時刻だけ違うルーターを重ねる）。
fn router_at(pool: &PgPool, offset_secs: u64) -> Router {
    server::router_with_postgres(
        pool.clone(),
        clock_at(offset_secs),
        RecordingAnalyticsSink::default(),
    )
}

async fn call(
    router: &Router,
    method: Method,
    path: &str,
    token: Option<&str>,
    body: Option<String>,
) -> (StatusCode, Value) {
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
    // ルートが無いときの 404 は本文が空。パースで落とさず、各 assert の status の検査で落とす
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn get(router: &Router, path: &str, token: &str) -> (StatusCode, Value) {
    call(router, Method::GET, path, Some(token), None).await
}

async fn put_raw(router: &Router, id: &str, token: Option<&str>, raw: &str) -> (StatusCode, Value) {
    call(
        router,
        Method::PUT,
        &format!("/bookings/{id}/lesson-goal"),
        token,
        Some(raw.to_string()),
    )
    .await
}

async fn put(router: &Router, id: &str, token: &str, body: &str) -> (StatusCode, Value) {
    put_raw(
        router,
        id,
        Some(token),
        &json!({ "body": body }).to_string(),
    )
    .await
}

/// アカウントを登録してトークンを返す。契約にコーチ・本部の登録の操作がないので、ユースケースを直に呼ぶ。
async fn register(pool: &PgPool, email: &str, role: Role) -> String {
    let account = RegisterAccount::new(
        PgAccountRepository::new(pool.clone()),
        RecordingAnalyticsSink::default(),
        SystemClock,
    )
    .execute(RegisterAccountCommand {
        email: email.to_string(),
        display_name: email.split('@').next().unwrap().to_string(),
        role,
        sports: if role == Role::Headquarters {
            vec![]
        } else {
            vec![Sport::Tennis]
        },
    })
    .await
    .unwrap();
    MockTokenService
        .issue(TokenClaims {
            account_id: account.id(),
            role,
        })
        .into_string()
}

struct World {
    pool: PgPool,
    coach: String,
    student: String,
    other_student: String,
    headquarters: String,
    /// 生徒の予約 3 件（`STARTS` の順。1 件目は書ける、2 件目は後でキャンセル、3 件目は書かない）
    bookings: [String; 3],
}

/// 月額契約の生徒 `student` が、コーチの 3 枠を予約する。
async fn world(pool: PgPool) -> World {
    let coach = register(&pool, "tanaka@example.com", Role::Coach).await;
    let student = register(&pool, "taro@example.com", Role::Student).await;
    let other_student = register(&pool, "hanako@example.com", Role::Student).await;
    let headquarters = register(&pool, "hq@example.com", Role::Headquarters).await;
    let router = router_at(&pool, 0);
    let (status, body) = call(
        &router,
        Method::POST,
        "/subscriptions",
        Some(&student),
        Some(json!({ "sport": "tennis", "payment_method_token": "tok_mock" }).to_string()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let mut bookings = Vec::new();
    for (starts_at, ends_at) in STARTS.into_iter().zip(ENDS) {
        let (status, slot) = call(
            &router,
            Method::POST,
            "/slots",
            Some(&coach),
            Some(
                json!({ "sport": "tennis", "starts_at": starts_at, "ends_at": ends_at })
                    .to_string(),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{slot}");
        let (status, booking) = call(
            &router,
            Method::POST,
            "/bookings",
            Some(&student),
            Some(json!({ "slot_id": slot["slot_id"], "is_trial": false }).to_string()),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{booking}");
        bookings.push(booking["booking_id"].as_str().unwrap().to_owned());
    }
    World {
        pool,
        coach,
        student,
        other_student,
        headquarters,
        bookings: bookings.try_into().unwrap(),
    }
}

impl World {
    async fn cancel(&self, booking: &str) {
        let (status, body) = call(
            &router_at(&self.pool, 0),
            Method::POST,
            &format!("/bookings/{booking}/cancel"),
            Some(&self.student),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
}

/// 一覧の中の予約 `booking` の項目。
fn item(list: &Value, booking: &str) -> Value {
    list["bookings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["booking"]["booking_id"] == booking)
        .unwrap_or_else(|| panic!("{booking} が一覧にない: {list}"))
        .clone()
}

async fn my_list(router: &Router, world: &World) -> Value {
    let (status, body) = get(router, "/bookings/me", &world.student).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

async fn coach_list(router: &Router, world: &World) -> Value {
    let (status, body) = get(router, "/coaches/me/bookings", &world.coach).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn save_replace_and_both_lists_in_postgres(pool: PgPool) {
    let world = world(pool).await;
    let [first, _, third] = &world.bookings;
    let router = router_at(&world.pool, 0);

    // 最初は書いていない: 生徒の一覧は null と境目（予約の開始時刻）、コーチの一覧には載らない
    let listed = item(&my_list(&router, &world).await, first);
    assert!(listed["lesson_goal"].is_null(), "{listed}");
    assert_eq!(listed["lesson_goal_editable_until"], STARTS[0], "{listed}");
    assert!(item(&coach_list(&router, &world).await, first)["lesson_goal"].is_null());

    // 保存: 200・前後の空白を除き、改行は残す
    let (status, saved) = put(
        &router,
        first,
        &world.student,
        " サーブを見てほしい\n二つ目 ",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(
        saved,
        json!({ "body": "サーブを見てほしい\n二つ目", "updated_at": "2026-10-26T00:00:00Z" })
    );

    // 書き直し（1 時間後）: 置き換わり、updated_at が進む
    let later = router_at(&world.pool, 3600);
    let (status, replaced) = put(&later, first, &world.student, "フォアの打点").await;
    assert_eq!(status, StatusCode::OK, "{replaced}");
    assert_eq!(
        replaced,
        json!({ "body": "フォアの打点", "updated_at": "2026-10-26T01:00:00Z" })
    );

    // 2 つの一覧が Postgres の今の本文を読む
    let mine = my_list(&later, &world).await;
    assert_eq!(item(&mine, first)["lesson_goal"], replaced);
    assert_eq!(item(&mine, first)["lesson_goal_editable_until"], STARTS[0]);
    assert!(item(&mine, third)["lesson_goal"].is_null());
    assert_eq!(item(&mine, third)["lesson_goal_editable_until"], STARTS[2]);
    let coaches = coach_list(&later, &world).await;
    assert_eq!(item(&coaches, first)["lesson_goal"], replaced);
    assert!(item(&coaches, third)["lesson_goal"].is_null());
    // 予約そのものには出ない
    assert!(item(&mine, first)["booking"].get("lesson_goal").is_none());
    assert!(
        item(&coaches, first)["booking"]
            .get("lesson_goal")
            .is_none()
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn cancelled_and_started_bookings_in_postgres(pool: PgPool) {
    let world = world(pool).await;
    let [first, second, _] = &world.bookings;
    let router = router_at(&world.pool, 0);
    for (booking, text) in [(first, "書いておく"), (second, "消える予約の分")] {
        let (status, body) = put(&router, booking, &world.student, text).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    // キャンセル済み: 409 invalid_booking_state。保存は変わらず、2 つの一覧には載らない
    world.cancel(second).await;
    let (status, body) = put(&router, second, &world.student, "書き直したい").await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "invalid_booking_state", "{body}");
    let mine = item(&my_list(&router, &world).await, second);
    assert!(mine["lesson_goal"].is_null(), "{mine}");
    assert!(mine["lesson_goal_editable_until"].is_null(), "{mine}");
    let coaches = coach_list(&router, &world).await;
    assert!(item(&coaches, second)["lesson_goal"].is_null(), "{coaches}");
    assert!(!coaches.to_string().contains("消える予約の分"), "{coaches}");
    assert_eq!(item(&coaches, first)["lesson_goal"]["body"], "書いておく");

    // 1 件目の開始時刻ちょうど: 409 booking_already_started。生徒の一覧は本文を返し境目だけ null、コーチの一覧にも前の本文が残る
    let started = router_at(&world.pool, 27 * 3600);
    let (status, body) = put(&started, first, &world.student, "もう書けない").await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "booking_already_started", "{body}");
    let mine = item(&my_list(&started, &world).await, first);
    assert_eq!(mine["lesson_goal"]["body"], "書いておく", "{mine}");
    assert!(mine["lesson_goal_editable_until"].is_null(), "{mine}");
    let coaches = coach_list(&started, &world).await;
    assert_eq!(item(&coaches, first)["lesson_goal"]["body"], "書いておく");
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn refusals_in_postgres_leave_nothing_saved(pool: PgPool) {
    let world = world(pool).await;
    let [first, ..] = &world.bookings;
    let router = router_at(&world.pool, 0);
    let ok = json!({ "body": "書きたいこと" }).to_string();

    // 別の生徒・無い予約・UUID でない id は 404
    for id in [
        "00000000-0000-4000-8000-000000000999",
        "not-a-uuid",
        first.as_str(),
    ] {
        let token = if id == first.as_str() {
            &world.other_student
        } else {
            &world.student
        };
        let (status, body) = put_raw(&router, id, Some(token), &ok).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{id}: {body}");
        assert_eq!(body["code"], "not_found", "{id}: {body}");
    }
    // コーチ・本部は 403、トークンなしは 401
    for token in [&world.coach, &world.headquarters] {
        let (status, body) = put_raw(&router, first, Some(token), &ok).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    }
    let (status, body) = put_raw(&router, first, None, &ok).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    // 空・空白だけ・301 文字・body なしは 422。300 文字ちょうどは 200
    for raw in [
        json!({ "body": "" }).to_string(),
        json!({ "body": "  \n" }).to_string(),
        json!({ "body": "あ".repeat(301) }).to_string(),
        json!({}).to_string(),
    ] {
        let (status, body) = put_raw(&router, first, Some(&world.student), &raw).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["code"], "validation_failed", "{body}");
    }
    // ここまでで何も保存されていない
    let listed = item(&my_list(&router, &world).await, first);
    assert!(listed["lesson_goal"].is_null(), "{listed}");
    let (status, body) = put(&router, first, &world.student, &"あ".repeat(300)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["body"].as_str().unwrap().chars().count(), 300);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn headquarters_views_do_not_carry_the_goal_in_postgres(pool: PgPool) {
    let world = world(pool).await;
    let [first, ..] = &world.bookings;
    let router = router_at(&world.pool, 0);
    let (status, body) = put(&router, first, &world.student, "本部には見せない").await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, list) = get(&router, "/bookings", &world.headquarters).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert!(item(&list, first).is_object());
    let (status, detail) = get(&router, &format!("/bookings/{first}"), &world.headquarters).await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    for view in [list, detail] {
        let text = view.to_string();
        assert!(
            !text.contains("lesson_goal") && !text.contains("本部には見せない"),
            "{text}"
        );
    }
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn two_saves_at_the_same_time_leave_one_goal(pool: PgPool) {
    let world = world(pool).await;
    let [first, ..] = &world.bookings;
    let router = router_at(&world.pool, 0);
    let (a, b) = tokio::join!(
        put(&router, first, &world.student, "A の本文"),
        put(&router, first, &world.student, "B の本文"),
    );
    assert_eq!((a.0, b.0), (StatusCode::OK, StatusCode::OK), "{a:?} {b:?}");
    // どちらか（後に届いた方）が 1 件だけ残る。2 行にも 500 にもならない
    let listed = item(&my_list(&router, &world).await, first);
    let kept = listed["lesson_goal"]["body"].as_str().unwrap();
    assert!(kept == "A の本文" || kept == "B の本文", "{listed}");
    let coaches = coach_list(&router, &world).await;
    assert_eq!(item(&coaches, first)["lesson_goal"]["body"], kept);
}
