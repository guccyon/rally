//! 休みの予告の 5 操作（コーチの `GET`/`POST /coaches/me/time-off-notices`・`PUT`/`DELETE /coaches/me/time-off-notices/{notice_id}`、
//! 生徒の `GET /coaches/{coach_id}/time-off-notices`）を、実際のルーター（`server::router_at`・保存先を Postgres にした
//! `server::router_with_postgres`）で通す。受け入れの試験（作り手より先に書いた）。
//!
//! 作り手が満たす形: `server` が `interface::coach_time_off_notices_router(..)` と
//! `interface::student_coach_time_off_notices_router(..)` を組み立てて合流させる
//! （`crates/server/src/features/coach_time_off_notices.rs`。保存先は `PgCoachTimeOffNoticeRepository`・インメモリ）。
//! interface は infra に依存しない。試験の「今」は 2027-01-10 の昼（日本時間）に止めた時計。
//!
//! 条件と試験の対応:
//! - 5 つのパスに届き、役割違いは 403・トークンなしは 401（DB なし）→ `the_five_paths_are_routed_and_guarded`
//! - 作る 201・一覧（早い順・日本時間の日付・`returns_on`・上限の値）・直す 200・取り消す 204、生徒が同じ予告を読む
//!   → `the_coach_announces_and_the_student_reads_in_postgres`
//! - 409 の 3 つの code（重なり・お休み中に始まりの日を変えた・終わった）と、422、PUT の判定の順
//!   → `conflicts_and_the_order_of_checks_in_postgres`
//! - DELETE の冪等（無い・ほかのコーチの・UUID でない は何も消さず 204、2 回取り消しても 204、終わったのは 409）
//!   → `withdraw_is_idempotent_in_postgres`
//! - 生徒の 404（コーチでない・無い・UUID でない・ゴルフだけ）と、予告なしの 200
//!   → `the_student_gets_404_like_get_coach_profile_in_postgres`
//! - 重なる 2 件を同時に残すと、1 件だけ 201（もう 1 件は 409）→ `two_overlapping_creates_at_the_same_time_keep_one`
//!
//! 契約の形の細かい検査は interface の `tests/it/coach_time_off_notices.rs`。
//! 試験の入力は、この中に書いた固定のデータと、試験ごとの空の DB に作るものだけ（リポジトリの外の設定に頼らない）。
//!
//! Postgres が要る試験は既定では走らない（`#[ignore]`）。`DATABASE_URL` を設定して
//! `cargo test -p server --test it coach_time_off_notices:: -- --include-ignored` で走らせる。

use std::time::Duration;

use application::{
    clock::SystemClock,
    identity::{RegisterAccount, RegisterAccountCommand, TokenClaims, TokenIssuer},
    in_memory::{FixedClock, RecordingAnalyticsSink},
    scheduling::calendar_day,
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use domain::{
    catalog::Sport,
    identity::{AccountId, Role},
};
use infra::{MockTokenService, PgAccountRepository};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::{Date, Month};
use tower::ServiceExt;

const LIST_PATH: &str = "/coaches/me/time-off-notices";

fn jan(day: u8) -> Date {
    Date::from_calendar_date(2027, Month::January, day).unwrap()
}

fn j(day: u8) -> String {
    format!("2027-01-{day:02}")
}

/// 日本時間 `date` の昼の 12 時
fn noon(date: Date) -> FixedClock {
    FixedClock(calendar_day::start(date) + Duration::from_secs(12 * 3600))
}

/// 試験の「今」: 2027-01-10
fn today() -> FixedClock {
    noon(jan(10))
}

async fn call(
    router: &Router,
    method: Method,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(path);
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let body = match body {
        Some(body) => {
            request = request.header(header::CONTENT_TYPE, "application/json");
            Body::from(body.to_string())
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

async fn list(router: &Router, token: &str) -> (StatusCode, Value) {
    call(router, Method::GET, LIST_PATH, Some(token), None).await
}

fn period(from: u8, to: u8, message: Option<&str>) -> Value {
    json!({ "starts_on": j(from), "ends_on": j(to), "message": message })
}

async fn create(
    router: &Router,
    token: &str,
    from: u8,
    to: u8,
    message: Option<&str>,
) -> (StatusCode, Value) {
    call(
        router,
        Method::POST,
        LIST_PATH,
        Some(token),
        Some(period(from, to, message)),
    )
    .await
}

async fn update(
    router: &Router,
    token: &str,
    id: &str,
    from: u8,
    to: u8,
    message: Option<&str>,
) -> (StatusCode, Value) {
    call(
        router,
        Method::PUT,
        &format!("{LIST_PATH}/{id}"),
        Some(token),
        Some(period(from, to, message)),
    )
    .await
}

async fn withdraw(router: &Router, token: &str, id: &str) -> (StatusCode, Value) {
    call(
        router,
        Method::DELETE,
        &format!("{LIST_PATH}/{id}"),
        Some(token),
        None,
    )
    .await
}

async fn student_list(router: &Router, token: &str, coach_id: &str) -> (StatusCode, Value) {
    call(
        router,
        Method::GET,
        &format!("/coaches/{coach_id}/time-off-notices"),
        Some(token),
        None,
    )
    .await
}

fn ids(list: &Value) -> Vec<String> {
    list["notices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["notice_id"].as_str().unwrap().to_owned())
        .collect()
}

fn token(id: u128, role: Role) -> String {
    MockTokenService
        .issue(TokenClaims {
            account_id: AccountId::from_u128(id),
            role,
        })
        .into_string()
}

/// アカウントを登録して ID（UUID の文字列）とトークンを返す。
async fn register(pool: &PgPool, email: &str, role: Role, sports: Vec<Sport>) -> (String, String) {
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
    (
        application::identity::account_id_uuid::format(account.id()),
        token,
    )
}

fn router(pool: PgPool, clock: FixedClock) -> Router {
    server::router_with_postgres(pool, clock, RecordingAnalyticsSink::default())
}

/// DB なし。実際のルーターが 5 つのパスに届き、役割と認証で断ることを確かめる（ルートが無ければ 404 になって落ちる）。
#[tokio::test]
async fn the_five_paths_are_routed_and_guarded() {
    let router = server::router_at(today());
    let coach = token(42, Role::Coach);
    let student = token(11, Role::Student);
    let hq = token(1, Role::Headquarters);
    let id = "00000000-0000-4000-8000-000000000001";
    let body = Some(period(20, 21, None));

    // コーチは 200（空）・204（無い予告）で、ルートに届く
    let (status, listed) = list(&router, &coach).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed["notices"], json!([]));
    assert_eq!(listed["max_days"], 31);
    assert_eq!(listed["max_message_length"], 100);
    assert_eq!(
        withdraw(&router, &coach, id).await.0,
        StatusCode::NO_CONTENT
    );
    let (status, put) = update(&router, &coach, id, 20, 21, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{put}");
    assert_eq!(put["code"], "not_found");
    let (status, created) = create(&router, &coach, 20, 21, None).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");

    // 本部・生徒は 403、トークンなしは 401（4 操作とも）
    for t in [&hq, &student] {
        assert_eq!(list(&router, t).await.0, StatusCode::FORBIDDEN);
        assert_eq!(
            create(&router, t, 25, 26, None).await.0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            update(&router, t, id, 25, 26, None).await.0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(withdraw(&router, t, id).await.0, StatusCode::FORBIDDEN);
    }
    let item = format!("{LIST_PATH}/{id}");
    for (method, path, body) in [
        (Method::GET, LIST_PATH, None),
        (Method::POST, LIST_PATH, body.clone()),
        (Method::PUT, item.as_str(), body),
        (Method::DELETE, item.as_str(), None),
    ] {
        assert_eq!(
            call(&router, method, path, None, body).await.0,
            StatusCode::UNAUTHORIZED,
            "{path}"
        );
    }
    // 生徒の 1 操作: 生徒以外は 403、トークンなしは 401、コーチの ID が無ければ 404
    let coach_id = "00000000-0000-4000-8000-00000000002a";
    for t in [&coach, &hq] {
        assert_eq!(
            student_list(&router, t, coach_id).await.0,
            StatusCode::FORBIDDEN
        );
    }
    let (status, _) = call(
        &router,
        Method::GET,
        &format!("/coaches/{coach_id}/time-off-notices"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        student_list(&router, &student, coach_id).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        student_list(&router, &student, "not-a-uuid").await.0,
        StatusCode::NOT_FOUND
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn the_coach_announces_and_the_student_reads_in_postgres(pool: PgPool) {
    let (coach_id, coach) =
        register(&pool, "coach@example.com", Role::Coach, vec![Sport::Tennis]).await;
    let (_, student) = register(
        &pool,
        "taro@example.com",
        Role::Student,
        vec![Sport::Tennis],
    )
    .await;
    let router = router(pool, today());

    // 最初は空。入力の境目は応答に載る（日本時間の今日・365 日先）
    let (status, body) = list(&router, &coach).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["notices"], json!([]));
    assert_eq!(body["earliest_starts_on"], j(10));
    assert_eq!(body["latest_starts_on"], "2028-01-10");
    assert_eq!(body["max_days"], 31);
    assert_eq!(body["max_message_length"], 100);

    // 後の予告を先に残しても、一覧は始まりの早い順
    let (status, later) = create(&router, &coach, 20, 25, Some(" 旅行です ")).await;
    assert_eq!(status, StatusCode::CREATED, "{later}");
    assert_eq!(later["message"], " 旅行です ");
    assert_eq!(later["returns_on"], j(26));
    assert_eq!(later["starts_at"], "2027-01-19T15:00:00Z");
    assert_eq!(later["ends_at"], "2027-01-25T15:00:00Z");
    let (status, sooner) = create(&router, &coach, 12, 14, None).await;
    assert_eq!(status, StatusCode::CREATED, "{sooner}");
    assert_eq!(sooner["message"], Value::Null);
    let later_id = later["notice_id"].as_str().unwrap().to_owned();
    let sooner_id = sooner["notice_id"].as_str().unwrap().to_owned();
    let (_, body) = list(&router, &coach).await;
    assert_eq!(ids(&body), [sooner_id.clone(), later_id.clone()]);

    // 生徒は同じ予告を読める（作成日時は載らない）
    let (status, seen) = student_list(&router, &student, &coach_id).await;
    assert_eq!(status, StatusCode::OK, "{seen}");
    assert_eq!(ids(&seen), [sooner_id.clone(), later_id.clone()]);
    assert_eq!(seen["notices"][1]["message"], " 旅行です ");
    assert!(seen["notices"][0].get("created_at").is_none());

    // 直す: 全部置き換え（同じ ID・作った時刻はそのまま）
    let (status, updated) = update(&router, &coach, &later_id, 22, 27, Some("延期")).await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["notice_id"], later_id);
    assert_eq!(updated["starts_on"], j(22));
    assert_eq!(updated["message"], "延期");
    assert_eq!(updated["created_at"], later["created_at"]);
    let (_, seen) = student_list(&router, &student, &coach_id).await;
    assert_eq!(seen["notices"][1]["ends_on"], j(27));

    // 取り消す: 204。生徒の一覧からも消える
    let (status, body) = withdraw(&router, &coach, &sooner_id).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (_, seen) = student_list(&router, &student, &coach_id).await;
    assert_eq!(ids(&seen), [later_id]);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn conflicts_and_the_order_of_checks_in_postgres(pool: PgPool) {
    let (_, coach) = register(&pool, "coach@example.com", Role::Coach, vec![Sport::Tennis]).await;
    let (_, other) = register(&pool, "other@example.com", Role::Coach, vec![Sport::Tennis]).await;

    // 1/1 の時計で、あとで「終わった」予告になる 1/3–1/5 と、お休み中になる 1/8–1/12 を残す
    let early = router(pool.clone(), noon(jan(1)));
    let (status, ended) = create(&early, &coach, 3, 5, None).await;
    assert_eq!(status, StatusCode::CREATED, "{ended}");
    let (status, started) = create(&early, &coach, 8, 12, Some("旅行です")).await;
    assert_eq!(status, StatusCode::CREATED, "{started}");
    let ended_id = ended["notice_id"].as_str().unwrap().to_owned();
    let started_id = started["notice_id"].as_str().unwrap().to_owned();

    // 今は 1/10
    let router = router(pool, today());
    let (status, upcoming) = create(&router, &coach, 20, 25, None).await;
    assert_eq!(status, StatusCode::CREATED, "{upcoming}");
    let upcoming_id = upcoming["notice_id"].as_str().unwrap().to_owned();
    let (status, theirs) = create(&router, &other, 20, 25, None).await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "別のコーチの同じ期間は重ならない: {theirs}"
    );
    let their_id = theirs["notice_id"].as_str().unwrap().to_owned();
    let (_, listed) = list(&router, &coach).await;
    assert_eq!(
        ids(&listed),
        [started_id.clone(), upcoming_id.clone()],
        "終わった予告は出ない"
    );

    // POST: 重なりは 409。日付の理由は 422
    let (status, body) = create(&router, &coach, 25, 27, None).await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::CONFLICT, Some("time_off_notice_overlaps")),
        "{body}"
    );
    for (from, to) in [(28, 27), (9, 9)] {
        let (status, body) = create(&router, &coach, from, to, None).await;
        assert_eq!(
            (status, body["code"].as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed")),
            "{body}"
        );
    }

    // PUT: 終わった予告は 409 ended
    let (status, body) = update(&router, &coach, &ended_id, 26, 27, None).await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::CONFLICT, Some("time_off_notice_ended")),
        "{body}"
    );
    // お休み中に始まりの日を変えたら 409 started。終わりの日を延ばすのはよい
    let (status, body) = update(&router, &coach, &started_id, 9, 12, None).await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::CONFLICT, Some("time_off_notice_started")),
        "{body}"
    );
    let (status, body) = update(&router, &coach, &started_id, 8, 14, Some("延びました")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // 重なり（自分自身は除く）は 409 overlaps
    let (status, body) = update(&router, &coach, &started_id, 8, 20, None).await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::CONFLICT, Some("time_off_notice_overlaps")),
        "{body}"
    );
    let (status, body) = update(
        &router,
        &coach,
        &upcoming_id,
        20,
        25,
        Some("同じ期間のまま"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "自分自身とは重ならない: {body}");

    // 判定の順: UUID でない → 404（本文が壊れていても）。形の誤り → 422（無い・ほかのコーチの予告でも）。無い・ほかの → 404
    let bad = call(
        &router,
        Method::PUT,
        &format!("{LIST_PATH}/not-a-uuid"),
        Some(&coach),
        Some(json!("壊れた")),
    )
    .await;
    assert_eq!(bad.0, StatusCode::NOT_FOUND, "{}", bad.1);
    let shape = call(
        &router,
        Method::PUT,
        &format!("{LIST_PATH}/{their_id}"),
        Some(&coach),
        Some(json!({ "starts_on": "2027-13-01" })),
    )
    .await;
    assert_eq!(
        (shape.0, shape.1["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed")),
        "{}",
        shape.1
    );
    let long = "あ".repeat(101);
    let (status, body) = update(&router, &coach, &upcoming_id, 20, 25, Some(&long)).await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed")),
        "{body}"
    );
    let (status, body) = update(&router, &coach, &their_id, 26, 27, None).await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::NOT_FOUND, Some("not_found")),
        "{body}"
    );

    // ほかのコーチの予告は変わっていない
    let (_, theirs) = list(&router, &other).await;
    assert_eq!(ids(&theirs), [their_id]);
    assert_eq!(theirs["notices"][0]["starts_on"], j(20));
    assert_eq!(theirs["notices"][0]["message"], Value::Null);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn withdraw_is_idempotent_in_postgres(pool: PgPool) {
    let (_, coach) = register(&pool, "coach@example.com", Role::Coach, vec![Sport::Tennis]).await;
    let (_, other) = register(&pool, "other@example.com", Role::Coach, vec![Sport::Tennis]).await;
    let early = router(pool.clone(), noon(jan(1)));
    let (_, ended) = create(&early, &coach, 3, 5, None).await;
    let ended_id = ended["notice_id"].as_str().unwrap().to_owned();
    let router = router(pool, today());
    let (_, mine) = create(&router, &coach, 20, 25, None).await;
    let mine_id = mine["notice_id"].as_str().unwrap().to_owned();
    let (_, theirs) = create(&router, &other, 20, 25, None).await;
    let their_id = theirs["notice_id"].as_str().unwrap().to_owned();

    // 無い・ほかのコーチの・UUID でない ID は、何も消さずに 204
    for id in [
        "00000000-0000-4000-8000-000000000001",
        their_id.as_str(),
        "not-a-uuid",
        "123",
    ] {
        let (status, body) = withdraw(&router, &coach, id).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{id}: {body}");
    }
    let (_, body) = list(&router, &other).await;
    assert_eq!(ids(&body), [their_id], "ほかのコーチの予告は消えない");
    let (_, body) = list(&router, &coach).await;
    assert_eq!(ids(&body), std::slice::from_ref(&mine_id));

    // 終わった予告は 409 で消さない
    let (status, body) = withdraw(&router, &coach, &ended_id).await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::CONFLICT, Some("time_off_notice_ended")),
        "{body}"
    );

    // 2 回取り消しても 2 回とも 204
    for round in 1..=2 {
        let (status, body) = withdraw(&router, &coach, &mine_id).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{round} 回目: {body}");
    }
    let (_, body) = list(&router, &coach).await;
    assert_eq!(body["notices"], json!([]));
    // 取り消した期間は、新しい予告として入れ直せる（別の ID）
    let (status, again) = create(&router, &coach, 20, 25, None).await;
    assert_eq!(status, StatusCode::CREATED, "{again}");
    assert_ne!(again["notice_id"], json!(mine_id));
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn the_student_gets_404_like_get_coach_profile_in_postgres(pool: PgPool) {
    let (coach_id, coach) =
        register(&pool, "coach@example.com", Role::Coach, vec![Sport::Tennis]).await;
    let (golf_id, golf) = register(&pool, "golf@example.com", Role::Coach, vec![Sport::Golf]).await;
    let (student_id, student) = register(
        &pool,
        "taro@example.com",
        Role::Student,
        vec![Sport::Tennis],
    )
    .await;
    let (hq_id, _) = register(&pool, "hq@example.com", Role::Headquarters, vec![]).await;
    let router = router(pool, today());

    // 予告なしは 200 と空の notices
    let (status, body) = student_list(&router, &student, &coach_id).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["notices"], json!([]));

    // ゴルフだけのコーチは予告があっても 404（golf-app の範囲）
    let (status, body) = create(&router, &golf, 20, 25, None).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    for id in [
        student_id,
        hq_id,
        golf_id,
        "00000000-0000-4000-8000-000000000001".to_string(),
        "not-a-uuid".to_string(),
    ] {
        let (status, body) = student_list(&router, &student, &id).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{id}: {body}");
        assert_eq!(body["code"], "not_found");
    }
    // コーチ・本部は 403
    assert_eq!(
        student_list(&router, &coach, &coach_id).await.0,
        StatusCode::FORBIDDEN
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn two_overlapping_creates_at_the_same_time_keep_one(pool: PgPool) {
    let (_, coach) = register(&pool, "coach@example.com", Role::Coach, vec![Sport::Tennis]).await;
    let router = router(pool, today());
    for round in 0..5u8 {
        let base = 1 + round * 40;
        let (from_a, from_b) = (20 + base, 22 + base);
        let day = |n: u8| {
            let date = jan(10) + time::Duration::days(i64::from(n));
            format!(
                "{:04}-{:02}-{:02}",
                date.year(),
                u8::from(date.month()),
                date.day()
            )
        };
        let make = |from: u8, to: u8| {
            let router = router.clone();
            let coach = coach.clone();
            let body = json!({ "starts_on": day(from), "ends_on": day(to) });
            tokio::spawn(async move {
                call(&router, Method::POST, LIST_PATH, Some(&coach), Some(body)).await
            })
        };
        let (a, b) = tokio::join!(make(from_a, from_a + 5), make(from_b, from_b + 5));
        let statuses = [a.unwrap().0, b.unwrap().0];
        assert_eq!(
            statuses
                .iter()
                .filter(|s| **s == StatusCode::CREATED)
                .count(),
            1,
            "{statuses:?}"
        );
        assert_eq!(
            statuses
                .iter()
                .filter(|s| **s == StatusCode::CONFLICT)
                .count(),
            1,
            "{statuses:?}"
        );
    }
    let (_, body) = list(&router, &coach).await;
    assert_eq!(
        body["notices"].as_array().unwrap().len(),
        5,
        "重なる 2 件は 1 件だけ残る"
    );
}
