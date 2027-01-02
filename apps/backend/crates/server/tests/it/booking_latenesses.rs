//! 予約の「遅れの知らせ」（glossary の `booking_lateness`）の保存・取り消し（student-app の `notifyMyBookingLateness`・
//! `withdrawMyBookingLateness`。`PUT`・`DELETE /bookings/{booking_id}/lateness`）と、それを載せる 2 つの一覧
//! （`listMyBookings` の `lateness`・`lateness_notifiable_from`・`lateness_notifiable_until`、`listMyCoachBookings` の
//! `lateness`）を、保存先を Postgres にした組み立て（`server::router_with_postgres`）で通す。
//! 受け入れの試験（作り手より先に書いた）。
//!
//! 作り手が満たす形: `server` が `interface::my_booking_latenesses_router(NotifyMyBookingLateness, WithdrawMyBookingLateness, ..)` と、
//! 2 つの一覧の `with_latenesses(..)` を `infra::PgBookingLatenessRepository` で組み立てる（`crates/server/src/features/
//! my_booking_latenesses.rs`・`features.rs`・`features/my_bookings.rs`・`features/coach_bookings.rs`・`lib.rs` の repositories・
//! `ports.rs`・`assembly.rs`）。interface は infra に依存しない。
//!
//! 条件と試験の対応（t-822 design.md §2.3 の B の列）:
//! - 組み立てに入っていて、Postgres に保存した知らせを 2 つの一覧が同じ表示で出し、置き換え・取り消し・境目・断る順が
//!   本番の保存先でも通る → `notify_replace_withdraw_and_both_lists_in_postgres`（E1〜E7・E12〜E14 の組み立ての分）
//! - 知らせた予約と知らせていない予約で、確定・キャンセル（規定・`consumes_quota`）・`trial_available`・入室・一覧の残りの項目が
//!   変わらない（D5・E15）→ `a_notified_booking_behaves_like_an_unnotified_one`
//! - 本部の `Booking`・`listBookings`・`getBooking`・ほかのコーチの一覧・ほかの生徒の一覧に知らせが出ず、ほかの生徒は知らせられも
//!   取り消せもせず、知らせる・取り消すで行動イベントとコーチのお知らせが増えない（D6 のサーバーの分・E16）→
//!   `a_lateness_never_shows_outside_the_student_and_the_coach_of_the_booking`
//!
//! 境界間イベント（`DomainEventPublisher`）は、`server` の組み立てが infra の標準出力のモックに固定していて、試験から記録用の
//! 発行元を差す口が無い。そのため「境界間イベントが出ない」は、同じ発行元を使う行動イベント（`RecordingAnalyticsSink`）・コーチの
//! お知らせ（`/notifications/me`）が増えないことで固め、発行元を差せる口を実装が足したら、記録用の発行元で 0 件を見る試験に足す。
//!
//! 契約の形・判定の順の細かい検査は interface の `tests/it/booking_latenesses.rs`。
//! 試験の入力は、この中に書いた固定のデータと、試験ごとの空の DB に作るものだけ（リポジトリの外の設定に頼らない）。
//!
//! Postgres が要るので既定では走らない（`#[ignore]`）。`DATABASE_URL` を設定して
//! `cargo test -p server --test it booking_latenesses:: -- --include-ignored` で走らせる。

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
const NOW: u64 = 1_792_972_800;

/// 枠の開始・終わり（コーチ 1 人の 2 枠）。`NOW` より後。1 枠目は `NOW` の 27 時間後、2 枠目は 30 時間後。
const STARTS: [&str; 2] = ["2026-10-27T03:00:00Z", "2026-10-27T06:00:00Z"];
const ENDS: [&str; 2] = ["2026-10-27T04:00:00Z", "2026-10-27T07:00:00Z"];

/// `NOW` からの経過（時間）。1 枠目の開始の 1 時間前・2 枠目の開始の 2 時間前ちょうど・1 時間前・開始。
const FIRST_STARTS: u64 = 27;
const FIRST_NOTIFIABLE_FROM: u64 = 25;
const FIRST_ONE_HOUR_BEFORE: u64 = 26;
const SECOND_ONE_HOUR_BEFORE: u64 = 29;
const SECOND_STARTS: u64 = 30;

fn hours(h: u64) -> Duration {
    Duration::from_secs(h * 3600)
}

fn clock_at(offset: Duration) -> FixedClock {
    FixedClock(SystemTime::UNIX_EPOCH + Duration::from_secs(NOW) + offset)
}

/// `NOW` に `offset` を足した時刻を固定した組み立て（同じ DB に、時刻だけ違うルーターを重ねる）。
fn router_at(pool: &PgPool, offset: Duration) -> Router {
    router_with(pool, offset, RecordingAnalyticsSink::default())
}

fn router_with(pool: &PgPool, offset: Duration, sink: RecordingAnalyticsSink) -> Router {
    server::router_with_postgres(pool.clone(), clock_at(offset), sink)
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
    // ルートが無いときの 404・204 は本文が空。パースで落とさず、各 assert の status の検査で落とす
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn get(router: &Router, path: &str, token: &str) -> (StatusCode, Value) {
    call(router, Method::GET, path, Some(token), None).await
}

/// アカウントを登録してトークンを返す。契約にコーチ・本部の登録の操作がないので、ユースケースを直に呼ぶ。
/// 表示名は `display_name`（比べる 2 組で同じ表示にするため、メールから決めない）。
async fn register(pool: &PgPool, email: &str, display_name: &str, role: Role) -> String {
    let account = RegisterAccount::new(
        PgAccountRepository::new(pool.clone()),
        RecordingAnalyticsSink::default(),
        SystemClock,
    )
    .execute(RegisterAccountCommand {
        email: email.to_string(),
        display_name: display_name.to_string(),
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

/// 月額契約の生徒 1 人と、そのコーチ 1 人。生徒はコーチの 2 枠を予約して確定する前（確定待ち）。
struct Pair {
    coach: String,
    student: String,
    /// `STARTS` の順の予約の ID
    bookings: [String; 2],
}

/// `suffix` のコーチと生徒を作り、生徒がコーチの 2 枠を予約する（表示名はどの組でも同じ）。
async fn pair(pool: &PgPool, suffix: &str) -> Pair {
    let coach = register(
        pool,
        &format!("coach-{suffix}@example.com"),
        "たなか",
        Role::Coach,
    )
    .await;
    let student = register(
        pool,
        &format!("student-{suffix}@example.com"),
        "たろう",
        Role::Student,
    )
    .await;
    let router = router_at(pool, Duration::ZERO);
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
    Pair {
        coach,
        student,
        bookings: bookings.try_into().unwrap(),
    }
}

impl Pair {
    async fn confirm(&self, pool: &PgPool, booking: &str) -> Value {
        let (status, body) = call(
            &router_at(pool, Duration::ZERO),
            Method::POST,
            &format!("/bookings/{booking}/confirm"),
            Some(&self.student),
            Some("{}".to_string()),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    }

    async fn cancel(&self, router: &Router, booking: &str) -> Value {
        let (status, body) = call(
            router,
            Method::POST,
            &format!("/bookings/{booking}/cancel"),
            Some(&self.student),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    }

    async fn my_list(&self, router: &Router) -> Value {
        let (status, body) = get(router, "/bookings/me", &self.student).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    }

    async fn coach_list(&self, router: &Router) -> Value {
        let (status, body) = get(router, "/coaches/me/bookings", &self.coach).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    }
}

async fn put(router: &Router, booking: &str, token: &str, minutes: u32) -> (StatusCode, Value) {
    call(
        router,
        Method::PUT,
        &format!("/bookings/{booking}/lateness"),
        Some(token),
        Some(json!({ "minutes": minutes }).to_string()),
    )
    .await
}

async fn delete(router: &Router, booking: &str, token: &str) -> (StatusCode, Value) {
    call(
        router,
        Method::DELETE,
        &format!("/bookings/{booking}/lateness"),
        Some(token),
        None,
    )
    .await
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

fn lateness(minutes: u32, notified_at: &str) -> Value {
    json!({ "minutes": minutes, "notified_at": notified_at })
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn notify_replace_withdraw_and_both_lists_in_postgres(pool: PgPool) {
    let pair = pair(&pool, "a").await;
    let [first, second] = &pair.bookings;
    pair.confirm(&pool, first).await;
    pair.confirm(&pool, second).await;

    // 2 時間前より前（NOW は 1 枠目の開始の 27 時間前）は 409。一覧は境目だけ返し、知らせは null
    let early = router_at(&pool, Duration::ZERO);
    let (status, body) = put(&early, first, &pair.student, 10).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "lateness_not_yet_notifiable", "{body}");
    let mine = pair.my_list(&early).await;
    assert!(item(&mine, first)["lateness"].is_null());
    assert_eq!(
        item(&mine, first)["lateness_notifiable_from"],
        "2026-10-27T01:00:00Z"
    );
    assert_eq!(item(&mine, first)["lateness_notifiable_until"], STARTS[0]);

    // 2 時間前ちょうどから知らせられる。200 で、知らせた時刻は今
    let from = router_at(&pool, hours(FIRST_NOTIFIABLE_FROM));
    let (status, saved) = put(&from, first, &pair.student, 10).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved, lateness(10, "2026-10-27T01:00:00Z"));

    // 1 時間後に 20 分へ知らせ直す: 409 にせず 200 で置き換わる（後勝ち）。2 つの一覧が同じ内容を出す
    let hour_before = router_at(&pool, hours(FIRST_ONE_HOUR_BEFORE));
    let (status, replaced) = put(&hour_before, first, &pair.student, 20).await;
    assert_eq!(status, StatusCode::OK, "{replaced}");
    assert_eq!(replaced, lateness(20, "2026-10-27T02:00:00Z"));
    let mine = pair.my_list(&hour_before).await;
    assert_eq!(item(&mine, first)["lateness"], replaced);
    assert!(
        item(&mine, second)["lateness"].is_null(),
        "知らせた予約だけ"
    );
    let coaches = pair.coach_list(&hour_before).await;
    assert_eq!(item(&coaches, first)["lateness"], replaced);
    assert!(item(&coaches, second)["lateness"].is_null());

    // 開始時刻ちょうどは知らせるも取り消すも 409 booking_already_started で、知らせは残る。コーチの一覧には開始後も載る
    let started = router_at(&pool, hours(FIRST_STARTS));
    let (status, body) = put(&started, first, &pair.student, 5).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "booking_already_started", "{body}");
    let (status, body) = delete(&started, first, &pair.student).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "booking_already_started", "{body}");
    assert_eq!(
        item(&pair.my_list(&started).await, first)["lateness"],
        replaced
    );
    assert_eq!(
        item(&pair.coach_list(&started).await, first)["lateness"],
        replaced
    );

    // 取り消し（開始前）: 204。続けてもう一度でも、知らせが無い予約でも 204。2 つの一覧から消える
    for _ in 0..2 {
        let (status, body) = delete(&hour_before, first, &pair.student).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    }
    let (status, body) = delete(&hour_before, second, &pair.student).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert!(item(&pair.my_list(&hour_before).await, first)["lateness"].is_null());
    assert!(item(&pair.coach_list(&hour_before).await, first)["lateness"].is_null());

    // 知らせてからキャンセルすると、行が残っていても 2 つの一覧に載らず、それ以降は知らせる・取り消すとも 409 invalid_booking_state
    let second_hour_before = router_at(&pool, hours(SECOND_ONE_HOUR_BEFORE));
    let (status, body) = put(&second_hour_before, second, &pair.student, 15).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    pair.cancel(&second_hour_before, second).await;
    let mine = pair.my_list(&second_hour_before).await;
    let cancelled = item(&mine, second);
    assert!(cancelled["lateness"].is_null(), "{cancelled}");
    assert!(
        cancelled["lateness_notifiable_from"].is_null(),
        "{cancelled}"
    );
    assert!(
        cancelled["lateness_notifiable_until"].is_null(),
        "{cancelled}"
    );
    assert!(item(&pair.coach_list(&second_hour_before).await, second)["lateness"].is_null());
    for (status, body) in [
        put(&second_hour_before, second, &pair.student, 15).await,
        delete(&second_hour_before, second, &pair.student).await,
    ] {
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert_eq!(body["code"], "invalid_booking_state", "{body}");
    }
}

/// 値の中の UUID（36 文字の `8-4-4-4-12` の 16 進）を `<uuid>` に置き換える。比べる 2 組の ID の違いを消すため。
fn normalize(value: &Value) -> Value {
    match value {
        Value::String(text) if is_uuid(text) => json!("<uuid>"),
        Value::Array(items) => Value::Array(items.iter().map(normalize).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, value)| (key.clone(), normalize(value)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.char_indices().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// 一覧の各項目から `lateness` だけを取り除く（ほかの項目はそのまま比べる）。
fn without_lateness(mut list: Value) -> Value {
    for item in list["bookings"].as_array_mut().unwrap() {
        item.as_object_mut().unwrap().remove("lateness");
    }
    list
}

/// 1 組（生徒・コーチ・2 予約）に同じ一連の操作をした記録。`notify` なら、操作の合間に生徒が遅れを知らせる。
/// 知らせの有無の違いだけが結果に効くかを見るため、操作・時刻・表示名はどちらの組でも同じにしてある。
async fn transcript(pool: &PgPool, suffix: &str, notify: bool) -> Vec<(&'static str, Value)> {
    let pair = pair(pool, suffix).await;
    let [first, second] = &pair.bookings;
    let mut log = Vec::new();
    log.push(("confirm 1", pair.confirm(pool, first).await));
    log.push(("confirm 2", pair.confirm(pool, second).await));

    // 1 枠目の開始の 1 時間前: 知らせる → 一覧 → キャンセル（規定・回数の消費は一覧の項目と応答に出る）→ 一覧
    let first_hour_before = router_at(pool, hours(FIRST_ONE_HOUR_BEFORE));
    if notify {
        let (status, body) = put(&first_hour_before, first, &pair.student, 10).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    log.push((
        "my list before cancel",
        without_lateness(pair.my_list(&first_hour_before).await),
    ));
    log.push(("cancel 1", pair.cancel(&first_hour_before, first).await));
    log.push((
        "my list after cancel",
        without_lateness(pair.my_list(&first_hour_before).await),
    ));

    // 2 枠目の開始の 1 時間前: 知らせる（2 枠目）→ 一覧（コーチ・生徒）
    let second_hour_before = router_at(pool, hours(SECOND_ONE_HOUR_BEFORE));
    if notify {
        let (status, body) = put(&second_hour_before, second, &pair.student, 5).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    log.push((
        "coach list",
        without_lateness(pair.coach_list(&second_hour_before).await),
    ));

    // 開始時刻: コーチが入室（セッションを始める）。生徒の一覧も同じ
    let started = router_at(pool, hours(SECOND_STARTS));
    let (status, session) = call(
        &started,
        Method::POST,
        "/live-lesson-sessions",
        Some(&pair.coach),
        Some(json!({ "booking_id": second }).to_string()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{session}");
    log.push(("session", session));
    log.push((
        "my list at start",
        without_lateness(pair.my_list(&started).await),
    ));
    log
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn a_notified_booking_behaves_like_an_unnotified_one(pool: PgPool) {
    let notified = transcript(&pool, "notified", true).await;
    let plain = transcript(&pool, "plain", false).await;

    assert_eq!(notified.len(), plain.len());
    for ((label, with), (_, without)) in notified.iter().zip(&plain) {
        let (with, without) = (normalize(with), normalize(without));
        // セッションの room_token は発行ごとに違ってよい。それ以外（状態・入室の時刻など）は同じ
        let (with, without) = if *label == "session" {
            let strip = |mut value: Value| {
                value.as_object_mut().unwrap().remove("room_token");
                value
            };
            (strip(with), strip(without))
        } else {
            (with, without)
        };
        assert_eq!(
            with, without,
            "{label}: 知らせの有無で応答が変わってはいけない"
        );
    }
    // 取りこぼし防止: 比べた応答に、キャンセルの結果と体験の判定が入っている
    let cancel = &notified.iter().find(|(l, _)| *l == "cancel 1").unwrap().1;
    assert_eq!(cancel["status"], "cancelled", "{cancel}");
    let list = &notified
        .iter()
        .find(|(l, _)| *l == "my list before cancel")
        .unwrap()
        .1;
    assert!(list["trial_available"].is_boolean(), "{list}");
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn a_lateness_never_shows_outside_the_student_and_the_coach_of_the_booking(pool: PgPool) {
    let owner = pair(&pool, "owner").await;
    let other = pair(&pool, "other").await;
    let headquarters = register(&pool, "hq@example.com", "ほんぶ", Role::Headquarters).await;
    let [first, second] = &owner.bookings;
    owner.confirm(&pool, first).await;
    owner.confirm(&pool, second).await;
    other.confirm(&pool, &other.bookings[0]).await;

    let sink = RecordingAnalyticsSink::default();
    let router = router_with(&pool, hours(FIRST_ONE_HOUR_BEFORE), sink.clone());
    let coach_notifications = |router: Router| {
        let token = owner.coach.clone();
        async move { get(&router, "/notifications/me", &token).await }
    };
    let before_notifications = coach_notifications(router.clone()).await;
    let before_events = sink.events().len();

    // 知らせる・置き換える・取り消す・もう一度知らせる。どれも行動イベントとコーチのお知らせを増やさない
    for minutes in [10, 20] {
        let (status, body) = put(&router, first, &owner.student, minutes).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let (status, body) = delete(&router, first, &owner.student).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (status, body) = put(&router, first, &owner.student, 30).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        sink.events().len(),
        before_events,
        "知らせる・取り消すで行動イベントを出さない"
    );
    assert_eq!(
        coach_notifications(router.clone()).await,
        before_notifications,
        "取り消しもコーチには知らせない。コーチのお知らせは変わらない"
    );

    // 2 枠目（2 時間前の外）はまだ知らせない。1 枠目だけ知らせた状態で、ほかの人の目に入る応答を読む
    let (status, own) = get(&router, "/coaches/me/bookings", &owner.coach).await;
    assert_eq!(status, StatusCode::OK, "{own}");
    assert_eq!(item(&own, first)["lateness"]["minutes"], 30, "{own}");

    // 本部: 一覧・詳細（知らせた予約も知らせていない予約も）・確定とキャンセルの応答に知らせが出ない
    let (status, list) = get(
        &router,
        "/bookings?from=2026-10-26&to=2026-11-02",
        &headquarters,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert!(
        list.to_string().contains(first.as_str()),
        "一覧に予約は出る: {list}"
    );
    assert!(!list.to_string().contains("lateness"), "{list}");
    for booking in [first, second] {
        let (status, detail) = get(&router, &format!("/bookings/{booking}"), &headquarters).await;
        assert_eq!(status, StatusCode::OK, "{detail}");
        assert!(!detail.to_string().contains("lateness"), "{detail}");
    }
    let cancelled = owner.cancel(&router, first).await;
    assert!(!cancelled.to_string().contains("lateness"), "{cancelled}");
    let (status, detail) = get(&router, &format!("/bookings/{first}"), &headquarters).await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert!(!detail.to_string().contains("lateness"), "{detail}");

    // ほかのコーチの一覧・ほかの生徒の一覧: 予約そのものも知らせも出ない
    for (label, (status, body)) in [
        (
            "ほかのコーチ",
            get(&router, "/coaches/me/bookings", &other.coach).await,
        ),
        (
            "ほかの生徒",
            get(&router, "/bookings/me", &other.student).await,
        ),
    ] {
        assert_eq!(status, StatusCode::OK, "{label}: {body}");
        assert!(
            !body.to_string().contains("\"lateness\":{"),
            "{label}: {body}"
        );
        assert!(
            !body.to_string().contains(first.as_str()),
            "{label}: {body}"
        );
        assert!(
            !body.to_string().contains(second.as_str()),
            "{label}: {body}"
        );
    }

    // ほかの生徒は、知らせた人の予約に知らせも取り消しもできず（404）、知らせはそのまま
    let (status, body) = put(&router, second, &other.student, 5).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (status, body) = delete(&router, second, &other.student).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
}
