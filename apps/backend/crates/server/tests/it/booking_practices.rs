//! 予約の「次までの練習」のコーチの保存（admin-web の `saveMyCoachBookingPractice`。
//! `PUT /coaches/me/bookings/{booking_id}/practice`）、生徒の「やった」の記録・取り消し（student-app の
//! `markMyBookingPracticeDone`・`unmarkMyBookingPracticeDone`。`PUT`・`DELETE /bookings/{booking_id}/practice/done`）と、
//! 2 つの一覧（`listMyCoachBookings` の `practice`・`practice_editable_from`・`previous_practice`、`listMyBookings` の
//! `practice`・`previous_practice`）を、保存先を Postgres にした組み立て（`server::router_with_postgres`）で通す。
//! 受け入れの試験（作り手より先に書いた）。
//!
//! 作り手が満たす形: `server` が `interface::coach_booking_practices_router(..)`・`interface::my_booking_practices_router(..)` と、
//! 2 つの一覧の `with_practices(..)` を `infra::PgBookingPracticeRepository` で組み立てる（`crates/server/src/features/` と
//! `lib.rs` の repositories・`ports.rs`・`assembly.rs`）。interface は infra に依存しない。
//!
//! 条件と試験の対応:
//! - 保存 200・記録・取り消し（冪等）・書き直しで `done_at` を保つ。2 つの一覧が Postgres の内容を同じ表示で出す（コーチの一覧は境目と
//!   次の回の `previous_practice`）→ `save_mark_unmark_and_both_lists_in_postgres`
//! - 断る順: コーチ以外 403・不正な id 404・本文不正は無い予約でも 422・無い予約と他コーチの予約 404・キャンセル済み 409
//!   `invalid_booking_state`（開始前でも先）・開始前 409 `slot_not_started`。生徒の記録は 生徒以外 403・404（練習が無い予約・他人の予約）・
//!   キャンセル済み 409。どれも何も保存されない → `refusals_in_postgres_leave_nothing_saved`
//! - キャンセルした予約の練習は 2 つの一覧に載らず、次の回の `previous_practice` にもならない → `a_cancelled_booking_drops_its_practice_from_both_lists`
//! - 本部の `listBookings`・`getBooking` に出ない（D5）→ `headquarters_views_do_not_carry_the_practice_in_postgres`
//! - 同時の保存・保存と記録が、互いの分を失わない → `two_saves_at_the_same_time_leave_one_practice`・`a_save_and_a_mark_at_the_same_time_keep_both`
//!
//! 契約の形・全部の状態コードの細かい検査は interface の `tests/it/booking_practices.rs`。
//! 試験の入力は、この中に書いた固定のデータと、試験ごとの空の DB に作るものだけ（リポジトリの外の設定に頼らない）。
//!
//! Postgres が要るので既定では走らない（`#[ignore]`）。`DATABASE_URL` を設定して
//! `cargo test -p server --test it booking_practices:: -- --include-ignored` で走らせる。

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

/// 開始後（`router_at(.., STARTED)`）: 1 枠目（03:00Z）だけ始まっている。2 枠目は 04:00Z。
const STARTED: u64 = 27 * 3600;

async fn coach_put_raw(
    router: &Router,
    id: &str,
    token: Option<&str>,
    raw: &str,
) -> (StatusCode, Value) {
    call(
        router,
        Method::PUT,
        &format!("/coaches/me/bookings/{id}/practice"),
        token,
        Some(raw.to_string()),
    )
    .await
}

async fn coach_put(router: &Router, id: &str, token: &str, body: &str) -> (StatusCode, Value) {
    coach_put_raw(
        router,
        id,
        Some(token),
        &json!({ "body": body }).to_string(),
    )
    .await
}

async fn done(
    router: &Router,
    method: Method,
    id: &str,
    token: Option<&str>,
) -> (StatusCode, Value) {
    call(
        router,
        method,
        &format!("/bookings/{id}/practice/done"),
        token,
        None,
    )
    .await
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn save_mark_unmark_and_both_lists_in_postgres(pool: PgPool) {
    let world = world(pool).await;
    let [first, second, third] = &world.bookings;
    let router = router_at(&world.pool, STARTED);

    // 最初は練習が無い: コーチの一覧は null と境目（開始時刻）。次の回の前回の練習も無い
    let coaches = coach_list(&router, &world).await;
    assert!(item(&coaches, first)["practice"].is_null());
    assert_eq!(item(&coaches, first)["practice_editable_from"], STARTS[0]);
    assert!(item(&coaches, second)["previous_practice"].is_null());

    // 保存: 200・前後の空白を除き、改行は残す。done_at は null
    let (status, saved) = coach_put(
        &router,
        first,
        &world.coach,
        " サーブのトスを 10 回\n二つ目 ",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(
        saved,
        json!({ "body": "サーブのトスを 10 回\n二つ目", "updated_at": "2026-10-27T03:00:00Z", "done_at": null })
    );

    // 2 つの一覧: 自分の予約の practice と、次の回（2 枠目）の previous_practice。生徒には境目を返さない
    let previous = json!({ "booking_id": first, "starts_at": STARTS[0], "practice": saved });
    let coaches = coach_list(&router, &world).await;
    assert_eq!(item(&coaches, first)["practice"], saved);
    assert_eq!(item(&coaches, second)["previous_practice"], previous);
    assert_eq!(item(&coaches, second)["practice_editable_from"], STARTS[1]);
    assert!(item(&coaches, third)["previous_practice"].is_null());
    let mine = my_list(&router, &world).await;
    assert_eq!(item(&mine, first)["practice"], saved);
    assert_eq!(item(&mine, second)["previous_practice"], previous);
    assert!(
        !mine.to_string().contains("practice_editable_from"),
        "{mine}"
    );

    // 記録（1 時間後）: done_at が付く。もう一度（2 時間後）でも 200 で、done_at は最初のまま
    let hour_later = router_at(&world.pool, STARTED + 3600);
    let (status, marked) = done(&hour_later, Method::PUT, first, Some(&world.student)).await;
    assert_eq!(status, StatusCode::OK, "{marked}");
    assert_eq!(marked["done_at"], "2026-10-27T04:00:00Z", "{marked}");
    assert_eq!(marked["body"], saved["body"]);
    assert_eq!(marked["updated_at"], saved["updated_at"]);
    let two_hours_later = router_at(&world.pool, STARTED + 7200);
    let (status, again) = done(&two_hours_later, Method::PUT, first, Some(&world.student)).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again, marked);
    // 2 か所（自分の予約と次の回の前回）・コーチの一覧も同じ表示（一覧は 2 枠目がまだ始まっていない時刻で読む。
    // 2 時間後は 2 枠目が開始後・3 枠目が開始ちょうどで、次の回が無く previous_practice は載らない）
    let mine = my_list(&router, &world).await;
    assert_eq!(item(&mine, first)["practice"], marked);
    assert_eq!(item(&mine, second)["previous_practice"]["practice"], marked);
    let coaches = coach_list(&router, &world).await;
    assert_eq!(item(&coaches, first)["practice"], marked);
    assert_eq!(
        item(&coaches, second)["previous_practice"]["practice"],
        marked
    );

    // コーチの書き直し（2 時間後）: 本文と updated_at が変わり、done_at は保たれる
    let (status, replaced) = coach_put(&two_hours_later, first, &world.coach, "トスを 20 回").await;
    assert_eq!(status, StatusCode::OK, "{replaced}");
    assert_eq!(
        replaced,
        json!({ "body": "トスを 20 回", "updated_at": "2026-10-27T05:00:00Z", "done_at": "2026-10-27T04:00:00Z" })
    );

    // 取り消し: done_at だけ null に戻る。もう一度でも 200
    for _ in 0..2 {
        let (status, cleared) = done(
            &two_hours_later,
            Method::DELETE,
            first,
            Some(&world.student),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{cleared}");
        assert_eq!(
            cleared,
            json!({ "body": "トスを 20 回", "updated_at": "2026-10-27T05:00:00Z", "done_at": null })
        );
    }
    let mine = my_list(&router, &world).await;
    assert!(item(&mine, first)["practice"]["done_at"].is_null());
    assert!(item(&mine, second)["previous_practice"]["practice"]["done_at"].is_null());
    // 予約そのものには出ない
    assert!(
        !item(&mine, first)["booking"]
            .to_string()
            .contains("practice")
    );
    assert!(
        !item(&coach_list(&two_hours_later, &world).await, first)["booking"]
            .to_string()
            .contains("practice")
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn refusals_in_postgres_leave_nothing_saved(pool: PgPool) {
    let world = world(pool).await;
    let [first, second, third] = &world.bookings;
    let other_coach = register(&world.pool, "other-coach@example.com", Role::Coach).await;
    let router = router_at(&world.pool, STARTED);
    let ok = json!({ "body": "練習" }).to_string();
    let invalid = json!({ "body": "" }).to_string();
    let missing = "00000000-0000-4000-8000-000000000999";
    world.cancel(third).await;

    // コーチ以外は 403（本文・id が不正でも先）、トークンなしは 401
    for token in [&world.student, &world.headquarters] {
        for (id, raw) in [
            (first.as_str(), &ok),
            (first.as_str(), &invalid),
            ("not-a-uuid", &invalid),
        ] {
            let (status, body) = coach_put_raw(&router, id, Some(token), raw).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
        }
    }
    let (status, body) = coach_put_raw(&router, first, None, &ok).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    // UUID でない id は 404（本文が不正でも先）。本文が不正なら無い予約でも 422
    let (status, body) = coach_put_raw(&router, "not-a-uuid", Some(&world.coach), &invalid).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (status, body) = coach_put_raw(&router, missing, Some(&world.coach), &invalid).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["code"], "validation_failed", "{body}");
    // 無い予約・他コーチの予約は 404
    for (id, token) in [(missing, &world.coach), (first.as_str(), &other_coach)] {
        let (status, body) = coach_put_raw(&router, id, Some(token), &ok).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{id}: {body}");
        assert_eq!(body["code"], "not_found", "{id}: {body}");
    }
    // キャンセル済みは 409 invalid_booking_state（開始前でも slot_not_started より先）、開始前は 409 slot_not_started
    let (status, body) = coach_put(&router, third, &world.coach, "練習").await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "invalid_booking_state", "{body}");
    let (status, body) = coach_put(&router, second, &world.coach, "練習").await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "slot_not_started", "{body}");
    // 本文: 301 文字・body なしは 422
    for raw in [
        json!({ "body": "あ".repeat(301) }).to_string(),
        json!({}).to_string(),
    ] {
        let (status, body) = coach_put_raw(&router, first, Some(&world.coach), &raw).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }

    // 生徒の記録・取り消し: 練習がまだ無いので、自分の予約でも 404。生徒以外は 403、トークンなしは 401
    for method in [Method::PUT, Method::DELETE] {
        for id in [first.as_str(), second.as_str(), missing, "not-a-uuid"] {
            let (status, body) = done(&router, method.clone(), id, Some(&world.student)).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{method} {id}: {body}");
            assert_eq!(body["code"], "not_found", "{method} {id}: {body}");
        }
        for token in [&world.coach, &world.headquarters] {
            let (status, body) = done(&router, method.clone(), first, Some(token)).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
        }
        let (status, body) = done(&router, method.clone(), first, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
        // キャンセル済みは、練習が無くても 409（404 より先）
        let (status, body) = done(&router, method.clone(), third, Some(&world.student)).await;
        assert_eq!(status, StatusCode::CONFLICT, "{method}: {body}");
        assert_eq!(body["code"], "invalid_booking_state", "{method}: {body}");
    }
    // 他人の予約は 404（練習があっても）。ここで練習を 1 件残して確かめる
    let (status, saved) = coach_put(&router, first, &world.coach, "別の生徒には見えない").await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    for method in [Method::PUT, Method::DELETE] {
        let (status, body) = done(&router, method, first, Some(&world.other_student)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    }

    // ここまでに断られたものは何も保存されていない（1 件だけ）
    let coaches = coach_list(&router, &world).await;
    assert_eq!(item(&coaches, first)["practice"], saved);
    assert!(item(&coaches, second)["practice"].is_null());
    assert!(item(&coaches, third)["practice"].is_null());
    assert!(item(&coaches, first)["practice"]["done_at"].is_null());
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn a_cancelled_booking_drops_its_practice_from_both_lists(pool: PgPool) {
    let world = world(pool).await;
    let [first, second, _] = &world.bookings;
    let router = router_at(&world.pool, STARTED);
    let (status, saved) = coach_put(&router, first, &world.coach, "消える予約の練習").await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let mine = my_list(&router, &world).await;
    assert_eq!(item(&mine, second)["previous_practice"]["practice"], saved);

    world.cancel(first).await;

    for list in [
        my_list(&router, &world).await,
        coach_list(&router, &world).await,
    ] {
        assert!(item(&list, first)["practice"].is_null(), "{list}");
        assert!(item(&list, second)["previous_practice"].is_null(), "{list}");
        assert!(!list.to_string().contains("消える予約の練習"), "{list}");
    }
    assert!(item(&coach_list(&router, &world).await, first)["practice_editable_from"].is_null());
    for method in [Method::PUT, Method::DELETE] {
        let (status, body) = done(&router, method, first, Some(&world.student)).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert_eq!(body["code"], "invalid_booking_state", "{body}");
    }
    let (status, body) = coach_put(&router, first, &world.coach, "書き直したい").await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "invalid_booking_state", "{body}");
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn headquarters_views_do_not_carry_the_practice_in_postgres(pool: PgPool) {
    let world = world(pool).await;
    let [first, ..] = &world.bookings;
    let router = router_at(&world.pool, STARTED);
    let (status, body) = coach_put(&router, first, &world.coach, "本部には見せない").await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, list) = get(&router, "/bookings", &world.headquarters).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert!(item(&list, first).is_object());
    let (status, detail) = get(&router, &format!("/bookings/{first}"), &world.headquarters).await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    for view in [list, detail] {
        let text = view.to_string();
        assert!(
            !text.contains("practice") && !text.contains("本部には見せない"),
            "{text}"
        );
    }
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn two_saves_at_the_same_time_leave_one_practice(pool: PgPool) {
    let world = world(pool).await;
    let [first, ..] = &world.bookings;
    let router = router_at(&world.pool, STARTED);
    let (a, b) = tokio::join!(
        coach_put(&router, first, &world.coach, "A の本文"),
        coach_put(&router, first, &world.coach, "B の本文"),
    );
    assert_eq!((a.0, b.0), (StatusCode::OK, StatusCode::OK), "{a:?} {b:?}");
    // どちらか（後に届いた方）が 1 件だけ残る。2 行にも 500 にもならない
    let listed = item(&coach_list(&router, &world).await, first);
    let kept = listed["practice"]["body"].as_str().unwrap();
    assert!(kept == "A の本文" || kept == "B の本文", "{listed}");
    assert_eq!(
        item(&my_list(&router, &world).await, first)["practice"]["body"],
        kept
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn a_save_and_a_mark_at_the_same_time_keep_both(pool: PgPool) {
    let world = world(pool).await;
    let [first, ..] = &world.bookings;
    let router = router_at(&world.pool, STARTED);
    let (status, body) = coach_put(&router, first, &world.coach, "最初の本文").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (saved, marked) = tokio::join!(
        coach_put(&router, first, &world.coach, "書き直した本文"),
        done(&router, Method::PUT, first, Some(&world.student)),
    );
    assert_eq!(
        (saved.0, marked.0),
        (StatusCode::OK, StatusCode::OK),
        "{saved:?} {marked:?}"
    );
    // どちらの順でも、書き直しも記録も失われない
    let listed = item(&coach_list(&router, &world).await, first);
    assert_eq!(listed["practice"]["body"], "書き直した本文", "{listed}");
    assert!(!listed["practice"]["done_at"].is_null(), "{listed}");
}
