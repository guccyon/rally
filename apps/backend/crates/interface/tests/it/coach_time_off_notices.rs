//! 休みの予告の 5 操作の統合テスト。admin-web の `listMyCoachTimeOffNotices`・`createMyCoachTimeOffNotice`・
//! `updateMyCoachTimeOffNotice`・`withdrawMyCoachTimeOffNotice` と、student-app の `listCoachTimeOffNotices`。
//! application の in_memory の偽物で組み、応答を契約（openapi）で検査する。断る順は各操作の description の番号のとおり。
//!
//! 受け入れの試験（作り手より先に書いた）。作り手が満たす形:
//! - `interface::coach_time_off_notices_router(list, create, update, withdraw, tokens) -> Router`
//!   （引数は `ListMyCoachTimeOffNotices`・`CreateMyCoachTimeOffNotice`・`UpdateMyCoachTimeOffNotice`・
//!   `WithdrawMyCoachTimeOffNotice` と検証器。コーチだけ）。道筋は `GET`/`POST /coaches/me/time-off-notices`、
//!   `PUT`/`DELETE /coaches/me/time-off-notices/{notice_id}`（`notice_id` は文字列で受け、UUID でなければ自前で 404／204）
//! - `interface::student_coach_time_off_notices_router(list, tokens) -> Router`
//!   （引数は `ListCoachTimeOffNoticesForStudent` と検証器。生徒だけ）。道筋は `GET /coaches/{coach_id}/time-off-notices`
//! - 日付は日本時間の `YYYY-MM-DD`。試験の「今」は 2027-01-10 の昼（日本時間）に止めた時計
//! - 409 の code は `time_off_notice_overlaps`・`time_off_notice_started`・`time_off_notice_ended`。422 は `validation_failed`
//!
//! 条件と試験の対応:
//! - 5 操作とも、役割が違うトークンは 403・トークンなしは 401 → `wrong_roles_are_403_and_no_token_is_401_*`
//! - 一覧の応答（`earliest_starts_on`・`latest_starts_on`・`max_days`=31・`max_message_length`=100・日付・`returns_on`・
//!   終わった予告と、ほかのコーチのは出ない・早い順）→ `the_list_*`
//! - POST の 201・重なり 409・隣り合う日付はよい → `create_*`
//! - POST の 422（形・ひとこと 100 字超え・日付の 4 つの理由）と境目 → `create_rejects_*`・`create_accepts_*`
//! - PUT の判定の順（UUID でない 404 → 形 422 → 無い・ほかの 404 → 終わった 409 → お休み中の 409 → 日付の 422 → 重なり 409）→ `update_*`
//! - DELETE の冪等（無い・ほかの・UUID でない は 204 で何も消さない。2 回取り消しても 204。終わったのは 409）→ `withdraw_*`
//! - 生徒の一覧（404 の規則が `getCoachProfile` と同じ・0 件は 200・早い順・お休み中も出る）→ `student_*`
//! - ひとことを応答の誤りに載せない → `error_responses_do_not_echo_the_message`
//!
//! 保存先を Postgres にした組み立ては server の `tests/it/coach_time_off_notices.rs`。

use std::time::{Duration, SystemTime};

use application::{
    identity::{
        AccessToken, AccountRepository, InvalidToken, TokenClaims, TokenIssuer, TokenVerifier,
        account_id_uuid,
    },
    in_memory::{FixedClock, InMemoryAccountRepository, InMemoryCoachTimeOffNoticeRepository},
    scheduling::{
        CoachTimeOffNoticeRepository, CreateMyCoachTimeOffNotice,
        ListCoachTimeOffNoticesForStudent, ListMyCoachTimeOffNotices, TimeOffChange,
        UpdateMyCoachTimeOffNotice, WithdrawMyCoachTimeOffNotice, calendar_day,
        coach_time_off_notice_id_uuid,
    },
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use domain::{
    catalog::Sport,
    identity::{Account, AccountId, Email, Role},
    profile::DisplayName,
    scheduling::{CoachTimeOffMessage, CoachTimeOffNotice, CoachTimeOffNoticeId},
};
use serde_json::{Value, json};
use time::{Date, Month};
use tower::ServiceExt;

use crate::support;

struct FakeTokens;

impl TokenIssuer for FakeTokens {
    fn issue(&self, _claims: TokenClaims) -> AccessToken {
        unreachable!("このテストでは発行しない")
    }
}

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

const COACH: &str = "coach:42";
const OTHER_COACH: &str = "coach:43";
const GOLF_COACH: &str = "coach:44";
const STUDENT: &str = "student:11";
const HEADQUARTERS: &str = "headquarters:1";

const LIST_PATH: &str = "/coaches/me/time-off-notices";
const ITEM_TEMPLATE: &str = "/coaches/me/time-off-notices/{notice_id}";
const STUDENT_TEMPLATE: &str = "/coaches/{coach_id}/time-off-notices";

fn account_id(token: &str) -> AccountId {
    AccountId::from_u128(token.split_once(':').unwrap().1.parse().unwrap())
}

/// 2027 年 1 月 `day` 日。
fn jan(day: u8) -> Date {
    Date::from_calendar_date(2027, Month::January, day).unwrap()
}

/// 日付の文字列（`YYYY-MM-DD`）
fn ds(date: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

fn j(day: u8) -> String {
    ds(jan(day))
}

/// 試験の「今」: 2027-01-10 の昼（日本時間）
fn now() -> SystemTime {
    calendar_day::start(jan(10)) + Duration::from_secs(12 * 3600)
}

fn nid(n: u128) -> CoachTimeOffNoticeId {
    CoachTimeOffNoticeId::from_u128(n)
}

fn uuid(n: u128) -> String {
    coach_time_off_notice_id_uuid::format(nid(n))
}

fn item_path(n: u128) -> String {
    format!("{LIST_PATH}/{}", uuid(n))
}

/// 予告を直に保存先へ入れる（規則を通さない。終わったものも入れられる）。
async fn seed(
    repo: &InMemoryCoachTimeOffNoticeRepository,
    coach: &str,
    id: u128,
    from: Date,
    to: Date,
    message: Option<&str>,
) {
    let coach = account_id(coach);
    let created = calendar_day::start(jan(1));
    let notice = CoachTimeOffNotice::restore(
        nid(id),
        coach,
        calendar_day::days(from, to).unwrap(),
        CoachTimeOffMessage::parse(message.map(str::to_owned)).unwrap(),
        created,
        created,
    );
    repo.change(coach, |_| Ok(TimeOffChange::Save(notice.clone())))
        .await
        .unwrap();
}

/// 試験の世界（今日は 1/10）。コーチ 42: 1=終わった（1/3–1/5）・2=お休み中（1/8–1/12）・3=これから（1/20–1/25）・
/// 4=これから（1/15–1/16。2 より後に入れ、一覧では 3 より前）。コーチ 43: 9（1/20–1/25）。
async fn world() -> InMemoryCoachTimeOffNoticeRepository {
    let repo = InMemoryCoachTimeOffNoticeRepository::default();
    seed(&repo, COACH, 1, jan(3), jan(5), Some("終わった")).await;
    seed(&repo, COACH, 3, jan(20), jan(25), None).await;
    seed(&repo, COACH, 2, jan(8), jan(12), Some("旅行です")).await;
    seed(&repo, COACH, 4, jan(15), jan(16), Some("法事")).await;
    seed(
        &repo,
        OTHER_COACH,
        9,
        jan(20),
        jan(25),
        Some("ほかのコーチ"),
    )
    .await;
    repo
}

fn coach_router(repo: &InMemoryCoachTimeOffNoticeRepository) -> Router {
    let clock = FixedClock(now());
    interface::coach_time_off_notices_router(
        ListMyCoachTimeOffNotices::new(repo.clone(), clock),
        CreateMyCoachTimeOffNotice::new(repo.clone(), clock),
        UpdateMyCoachTimeOffNotice::new(repo.clone(), clock),
        WithdrawMyCoachTimeOffNotice::new(repo.clone(), clock),
        FakeTokens,
    )
}

fn account(token: &str, role: Role, sports: &[Sport]) -> Account {
    let id = account_id(token);
    Account::new(
        id,
        Email::new(format!("user{}@example.com", id.as_u128())).unwrap(),
        DisplayName::new("テスト").unwrap(),
        role,
        sports.iter().copied(),
        SystemTime::UNIX_EPOCH,
    )
    .unwrap()
}

async fn student_router(repo: &InMemoryCoachTimeOffNoticeRepository) -> Router {
    let accounts = InMemoryAccountRepository::default();
    for account in [
        account(STUDENT, Role::Student, &[Sport::Tennis]),
        account(COACH, Role::Coach, &[Sport::Tennis]),
        account(OTHER_COACH, Role::Coach, &[Sport::Soccer]),
        account(GOLF_COACH, Role::Coach, &[Sport::Golf]),
        account(HEADQUARTERS, Role::Headquarters, &[]),
    ] {
        accounts.insert(account).await.unwrap();
    }
    interface::student_coach_time_off_notices_router(
        ListCoachTimeOffNoticesForStudent::new(repo.clone(), accounts, FixedClock(now())),
        FakeTokens,
    )
}

/// 1 回の呼び出し。500 以外で本文がある応答を契約で検査する（`app` は契約の置き場、`template` は契約の path）。
async fn call(
    router: &Router,
    app: &str,
    method: Method,
    template: &str,
    path: &str,
    token: Option<&str>,
    body: Option<&str>,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method.clone()).uri(path);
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
    // ルートが無いときの 404・204 は本文が空。落とさず、各 assert の status の検査で落とす
    let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    if status != StatusCode::INTERNAL_SERVER_ERROR && !bytes.is_empty() {
        support::Contract::load(app).assert_response(
            &method.as_str().to_lowercase(),
            template,
            status,
            &body,
        );
    }
    (status, body)
}

async fn list(router: &Router, token: Option<&str>) -> (StatusCode, Value) {
    call(
        router,
        "admin-web",
        Method::GET,
        LIST_PATH,
        LIST_PATH,
        token,
        None,
    )
    .await
}

async fn create_raw(router: &Router, token: Option<&str>, body: &str) -> (StatusCode, Value) {
    call(
        router,
        "admin-web",
        Method::POST,
        LIST_PATH,
        LIST_PATH,
        token,
        Some(body),
    )
    .await
}

async fn create(
    router: &Router,
    from: String,
    to: String,
    message: Option<&str>,
) -> (StatusCode, Value) {
    let body = json!({ "starts_on": from, "ends_on": to, "message": message }).to_string();
    create_raw(router, Some(COACH), &body).await
}

async fn update_at(
    router: &Router,
    path: &str,
    token: Option<&str>,
    body: &str,
) -> (StatusCode, Value) {
    call(
        router,
        "admin-web",
        Method::PUT,
        ITEM_TEMPLATE,
        path,
        token,
        Some(body),
    )
    .await
}

async fn update(
    router: &Router,
    id: u128,
    from: String,
    to: String,
    message: Option<&str>,
) -> (StatusCode, Value) {
    let body = json!({ "starts_on": from, "ends_on": to, "message": message }).to_string();
    update_at(router, &item_path(id), Some(COACH), &body).await
}

async fn withdraw_at(router: &Router, path: &str, token: Option<&str>) -> (StatusCode, Value) {
    call(
        router,
        "admin-web",
        Method::DELETE,
        ITEM_TEMPLATE,
        path,
        token,
        None,
    )
    .await
}

async fn student_list(router: &Router, coach_id: &str, token: Option<&str>) -> (StatusCode, Value) {
    call(
        router,
        "student-app",
        Method::GET,
        STUDENT_TEMPLATE,
        &format!("/coaches/{coach_id}/time-off-notices"),
        token,
        None,
    )
    .await
}

fn notice_ids(list: &Value) -> Vec<String> {
    list["notices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["notice_id"].as_str().unwrap().to_owned())
        .collect()
}

fn coach_uuid(token: &str) -> String {
    account_id_uuid::format(account_id(token))
}

fn assert_code(status: StatusCode, body: &Value, expected: StatusCode, code: &str) {
    assert_eq!(status, expected, "{body}");
    assert_eq!(body["code"], code, "{body}");
}

// ---- 権限 ----

#[tokio::test]
async fn wrong_roles_are_403_and_no_token_is_401_for_the_coach_operations() {
    let repo = world().await;
    let router = coach_router(&repo);
    let body = json!({ "starts_on": j(30), "ends_on": j(31) }).to_string();
    for token in [HEADQUARTERS, STUDENT] {
        let (s, b) = list(&router, Some(token)).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "list {token}: {b}");
        let (s, b) = create_raw(&router, Some(token), &body).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "create {token}: {b}");
        let (s, b) = update_at(&router, &item_path(3), Some(token), &body).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "update {token}: {b}");
        let (s, b) = withdraw_at(&router, &item_path(3), Some(token)).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "withdraw {token}: {b}");
    }
    let (s, b) = list(&router, None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "{b}");
    let (s, b) = create_raw(&router, None, &body).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "{b}");
    let (s, b) = update_at(&router, &item_path(3), None, &body).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "{b}");
    let (s, b) = withdraw_at(&router, &item_path(3), None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "{b}");

    // 断られた呼び出しは何も変えない
    let (_, after) = list(&router, Some(COACH)).await;
    assert_eq!(notice_ids(&after), vec![uuid(2), uuid(4), uuid(3)]);
    assert_eq!(after["notices"][2]["message"], Value::Null);
}

#[tokio::test]
async fn wrong_roles_are_403_and_no_token_is_401_for_the_student_operation() {
    let repo = world().await;
    let router = student_router(&repo).await;
    for token in [HEADQUARTERS, COACH, OTHER_COACH] {
        let (s, b) = student_list(&router, &coach_uuid(COACH), Some(token)).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "{token}: {b}");
    }
    let (s, b) = student_list(&router, &coach_uuid(COACH), None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "{b}");
}

// ---- 一覧（コーチ） ----

#[tokio::test]
async fn the_list_has_unfinished_notices_in_starts_at_order_and_the_input_bounds() {
    let router = coach_router(&world().await);
    let (status, body) = list(&router, Some(COACH)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // 終わった 1 と、ほかのコーチの 9 は出ない。お休み中の 2 が先頭、早い順
    assert_eq!(notice_ids(&body), vec![uuid(2), uuid(4), uuid(3)]);
    assert_eq!(body["earliest_starts_on"], j(10), "今日（日本時間）");
    assert_eq!(
        body["latest_starts_on"],
        ds(jan(10) + time::Duration::days(365))
    );
    assert_eq!(body["max_days"], 31);
    assert_eq!(body["max_message_length"], 100);

    let first = &body["notices"][0];
    assert_eq!(first["starts_on"], j(8));
    assert_eq!(first["ends_on"], j(12));
    assert_eq!(first["returns_on"], j(13), "戻る日は終わりの日の翌日");
    assert_eq!(first["message"], "旅行です");
    // 日付は日本時間の 0 時。日本時間の 1/8 0:00 = UTC の 1/7 15:00
    assert_eq!(first["starts_at"], "2027-01-07T15:00:00Z");
    assert_eq!(first["ends_at"], "2027-01-12T15:00:00Z");
    assert_eq!(body["notices"][2]["message"], Value::Null);
}

#[tokio::test]
async fn the_list_is_empty_with_bounds_for_a_coach_without_notices() {
    let router = coach_router(&InMemoryCoachTimeOffNoticeRepository::default());
    let (status, body) = list(&router, Some(COACH)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["notices"], json!([]));
    assert_eq!(body["earliest_starts_on"], j(10));
    assert_eq!(body["max_days"], 31);
    assert_eq!(body["max_message_length"], 100);
}

#[tokio::test]
async fn the_list_switches_the_day_at_japan_midnight_not_utc_midnight() {
    // UTC ではまだ 1/9 の 16:00（日本時間 1/10 の 1:00）。今日は 1/10
    let repo = InMemoryCoachTimeOffNoticeRepository::default();
    let clock = FixedClock(calendar_day::start(jan(10)) + Duration::from_secs(3600));
    let router = interface::coach_time_off_notices_router(
        ListMyCoachTimeOffNotices::new(repo.clone(), clock),
        CreateMyCoachTimeOffNotice::new(repo.clone(), clock),
        UpdateMyCoachTimeOffNotice::new(repo.clone(), clock),
        WithdrawMyCoachTimeOffNotice::new(repo.clone(), clock),
        FakeTokens,
    );
    let (status, body) = list(&router, Some(COACH)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["earliest_starts_on"], j(10));
    // 今日（1/10）から始まる 1 日の予告は、日本時間の今日なので残せる
    let (status, body) = create(&router, j(10), j(10), None).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

// ---- 残す ----

#[tokio::test]
async fn create_returns_201_as_written_and_the_list_shows_it() {
    let repo = world().await;
    let router = coach_router(&repo);
    let (status, body) = create(&router, j(26), j(28), Some("  旅行です  ")).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["starts_on"], j(26));
    assert_eq!(body["ends_on"], j(28));
    assert_eq!(body["returns_on"], j(29));
    assert_eq!(
        body["message"], "  旅行です  ",
        "空かの判定だけ前後の空白を除き、中身は書いたとおりに持つ"
    );
    assert_eq!(body["starts_at"], "2027-01-25T15:00:00Z");
    assert_eq!(body["ends_at"], "2027-01-28T15:00:00Z");
    assert_eq!(body["created_at"], body["updated_at"]);
    let id = body["notice_id"].as_str().unwrap().to_owned();
    let (_, listed) = list(&router, Some(COACH)).await;
    assert_eq!(notice_ids(&listed), vec![uuid(2), uuid(4), uuid(3), id]);

    // ひとこと無し・空白だけ・null は「なし」（null）
    for message in [json!(null), json!(" \u{3000} ")] {
        let body = json!({ "starts_on": j(30), "ends_on": j(30), "message": message }).to_string();
        let (status, created) = create_raw(&router, Some(COACH), &body).await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        assert_eq!(created["message"], Value::Null);
        // 次の試験のために消す
        let path = format!("{LIST_PATH}/{}", created["notice_id"].as_str().unwrap());
        assert_eq!(
            withdraw_at(&router, &path, Some(COACH)).await.0,
            StatusCode::NO_CONTENT
        );
    }
    let omitted = json!({ "starts_on": j(30), "ends_on": j(30) }).to_string();
    let (status, created) = create_raw(&router, Some(COACH), &omitted).await;
    assert_eq!(status, StatusCode::CREATED, "ひとこと省略も可: {created}");
    assert_eq!(created["message"], Value::Null);
}

#[tokio::test]
async fn create_409_overlaps_with_an_unfinished_notice_but_not_adjacent_or_finished_or_others() {
    let repo = world().await;
    let router = coach_router(&repo);
    // 3 は 1/20–1/25。1 日でも重なれば 409
    for (from, to) in [(25, 27), (18, 20), (21, 22), (17, 30)] {
        let (status, body) = create(&router, j(from), j(to), None).await;
        assert_code(
            status,
            &body,
            StatusCode::CONFLICT,
            "time_off_notice_overlaps",
        );
    }
    // お休み中の 2（1/8–1/12）とも重なれない（始まりが今日の 1/10 で重なる）
    let (status, body) = create(&router, j(10), j(11), None).await;
    assert_code(
        status,
        &body,
        StatusCode::CONFLICT,
        "time_off_notice_overlaps",
    );
    // 隣り合う日付・終わった予告の日付（1/3–1/5 は過去なので日付の 422 になる別の規則）・ほかのコーチの同じ期間はよい
    let (status, body) = create(&router, j(26), j(27), None).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, body) = create(&router, j(13), j(14), None).await;
    assert_eq!(status, StatusCode::CREATED, "2 の翌日から: {body}");
    let body = json!({ "starts_on": j(20), "ends_on": j(25) }).to_string();
    let other = call(
        &router,
        "admin-web",
        Method::POST,
        LIST_PATH,
        LIST_PATH,
        Some("coach:50"),
        Some(&body),
    )
    .await;
    assert_eq!(other.0, StatusCode::CREATED, "{}", other.1);
    // 断られたものは残っていない
    let (_, listed) = list(&router, Some(COACH)).await;
    assert_eq!(listed["notices"].as_array().unwrap().len(), 5);
}

#[tokio::test]
async fn create_rejects_the_date_rules_with_422_and_a_reason() {
    let router = coach_router(&world().await);
    let cases = [
        ("終わりが始まりより前", j(28), j(27)),
        (
            "31 日を超える（32 日）",
            j(26),
            ds(jan(26) + time::Duration::days(31)),
        ),
        ("始まりが今日より前", j(9), j(9)),
        (
            "始まりが 365 日より先",
            ds(jan(10) + time::Duration::days(366)),
            ds(jan(10) + time::Duration::days(366)),
        ),
    ];
    let mut messages = Vec::new();
    for (name, from, to) in cases {
        let (status, body) = create(&router, from, to, None).await;
        assert_code(
            status,
            &body,
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        );
        let message = body["message"].as_str().unwrap_or_default().to_owned();
        assert!(!message.is_empty(), "{name}: 理由が message に入る");
        messages.push(message);
    }
    messages.sort();
    messages.dedup();
    assert_eq!(
        messages.len(),
        4,
        "4 つの理由は利用者に別の言葉で伝わる: {messages:?}"
    );
    let (_, listed) = list(&router, Some(COACH)).await;
    assert_eq!(
        listed["notices"].as_array().unwrap().len(),
        3,
        "何も残らない"
    );
}

#[tokio::test]
async fn create_accepts_the_boundaries() {
    let router = coach_router(&InMemoryCoachTimeOffNoticeRepository::default());
    // 今日から 31 日（始まりと終わりを含めて 31 日）
    let (status, body) = create(&router, j(10), ds(jan(10) + time::Duration::days(30)), None).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    // 365 日先の始まりの日（最後の日）
    let last = ds(jan(10) + time::Duration::days(365));
    let (status, body) = create(&router, last.clone(), last, None).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    // ひとこと 100 文字ちょうど（コードポイントの数）
    let far_day = ds(jan(10) + time::Duration::days(41));
    let (status, body) = create(&router, far_day.clone(), far_day, Some(&"あ".repeat(100))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["message"].as_str().unwrap().chars().count(), 100);
}

#[tokio::test]
async fn create_rejects_bad_shapes_and_a_long_message_with_422_before_the_dates() {
    let router = coach_router(&world().await);
    let long = "あ".repeat(101);
    let ok100 = "あ".repeat(100);
    let (status, body) = create(&router, j(26), j(27), Some(&ok100)).await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "100 文字ちょうどは通る: {body}"
    );
    let bodies = [
        "{}".to_string(),
        "not json".to_string(),
        json!({ "starts_on": j(30) }).to_string(),
        json!({ "starts_on": "2027-13-01", "ends_on": "2027-13-02" }).to_string(),
        json!({ "starts_on": "2027/01/30", "ends_on": j(31) }).to_string(),
        json!({ "starts_on": 20270130, "ends_on": j(31) }).to_string(),
        json!({ "starts_on": j(30), "ends_on": j(31), "message": 5 }).to_string(),
        // ひとことが 101 文字。日付も重なっている（409 より 422 が先）
        json!({ "starts_on": j(21), "ends_on": j(22), "message": long }).to_string(),
        // ひとことが 101 文字。日付は過去（日付の理由より形の 422 が先。どちらも 422 で、code は同じ）
        json!({ "starts_on": j(1), "ends_on": j(2), "message": long }).to_string(),
    ];
    for body in bodies {
        let (status, response) = create_raw(&router, Some(COACH), &body).await;
        assert_code(
            status,
            &response,
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        );
    }
}

// ---- 直す ----

#[tokio::test]
async fn update_replaces_an_upcoming_notice_in_full_and_it_may_not_overlap_itself() {
    let repo = world().await;
    let router = coach_router(&repo);
    // 自分自身とは重ならない（同じ期間のまま、ひとことだけ変える）
    let (status, body) = update(&router, 3, j(20), j(25), Some("変えた")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["notice_id"], uuid(3));
    assert_eq!(body["message"], "変えた");
    assert_eq!(
        body["created_at"], "2026-12-31T15:00:00Z",
        "作った時刻は変わらない（日本時間の 1/1 0 時に入れた）"
    );
    assert_ne!(body["updated_at"], body["created_at"], "直した時刻は進む");
}

#[tokio::test]
async fn update_input_errors_come_in_the_documented_order() {
    let repo = world().await;
    let router = coach_router(&repo);
    let broken = "{ broken";
    let good = json!({ "starts_on": j(26), "ends_on": j(27) }).to_string();

    // 2. UUID でない notice_id は、本文が壊れていても 404
    for path in [
        format!("{LIST_PATH}/not-a-uuid"),
        format!("{LIST_PATH}/12345"),
    ] {
        for body in [broken, good.as_str()] {
            let (status, response) = update_at(&router, &path, Some(COACH), body).await;
            assert_code(status, &response, StatusCode::NOT_FOUND, "not_found");
        }
    }
    // 3. 本文の誤りは、無い・ほかのコーチの予告でも 422（404 より先）
    for id in [99u128, 9] {
        let (status, response) = update_at(&router, &item_path(id), Some(COACH), broken).await;
        assert_code(
            status,
            &response,
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        );
    }
    // 終わった予告でも、本文の誤りは 422（409 より先）
    let (status, response) = update_at(&router, &item_path(1), Some(COACH), broken).await;
    assert_code(
        status,
        &response,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    // ひとこと 101 文字も 422
    let long =
        json!({ "starts_on": j(26), "ends_on": j(27), "message": "あ".repeat(101) }).to_string();
    let (status, response) = update_at(&router, &item_path(3), Some(COACH), &long).await;
    assert_code(
        status,
        &response,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert!(
        !response.to_string().contains("ああああ"),
        "ひとこと自体は載せない"
    );
    // 4. 無い・ほかのコーチの予告は 404（あることを明かさない。応答は同じ形）
    let (s1, b1) = update_at(&router, &item_path(99), Some(COACH), &good).await;
    let (s2, b2) = update_at(&router, &item_path(9), Some(COACH), &good).await;
    assert_code(s1, &b1, StatusCode::NOT_FOUND, "not_found");
    assert_code(s2, &b2, StatusCode::NOT_FOUND, "not_found");
    assert_eq!(b1, b2, "無いのとほかのコーチのが見分けられない");
    // ほかのコーチの予告は何も変わらない
    let other = InMemoryCoachTimeOffNoticeRepository::clone(&repo);
    let kept = other
        .list_active(account_id(OTHER_COACH), now())
        .await
        .unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].period().starts_at(), calendar_day::start(jan(20)));
}

#[tokio::test]
async fn update_409_ended_then_started_then_422_dates_then_overlaps() {
    let repo = world().await;
    let router = coach_router(&repo);
    // 5. 終わった予告（1）は直せない。日付が過去でも 422 でなく 409
    let (status, body) = update(&router, 1, j(26), j(27), None).await;
    assert_code(status, &body, StatusCode::CONFLICT, "time_off_notice_ended");
    let (status, body) = update(&router, 1, j(3), j(5), None).await;
    assert_code(status, &body, StatusCode::CONFLICT, "time_off_notice_ended");

    // 6. お休み中（2: 1/8–1/12）に始まりの日を変える → 409 started（日付の規則の 422・重なりより先）
    let (status, body) = update(&router, 2, j(9), j(12), Some("旅行です")).await;
    assert_code(
        status,
        &body,
        StatusCode::CONFLICT,
        "time_off_notice_started",
    );
    let (status, body) = update(&router, 2, j(15), j(18), Some("旅行です")).await;
    assert_code(
        status,
        &body,
        StatusCode::CONFLICT,
        "time_off_notice_started",
    );
    // 始まりの日が同じなら、終わりの日もひとことも変えられる（延ばす。4 は 1/15 なので 1/14 まで）
    let (status, body) = update(&router, 2, j(8), j(14), Some("延びました")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["starts_on"], j(8));
    assert_eq!(body["ends_on"], j(14));
    assert_eq!(body["returns_on"], j(15));
    assert_eq!(body["message"], "延びました");
    // 早く戻る（終わりの日を今日にする）
    let (status, body) = update(&router, 2, j(8), j(10), Some("延びました")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["ends_on"], j(10));

    // 7. 422: お休み中に終わりの日が今日より前（やめたいときは取り消す）
    let (status, body) = update(&router, 2, j(8), j(9), None).await;
    assert_code(
        status,
        &body,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert!(body["message"].as_str().is_some_and(|m| !m.is_empty()));
    // 7. 422: お休み中の期間は元の始まりの日から数える（1/8 + 31 日 = 32 日目）
    let (status, body) = update(
        &router,
        2,
        j(8),
        ds(jan(8) + time::Duration::days(31)),
        None,
    )
    .await;
    assert_code(
        status,
        &body,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    // 7. 422: これからの予告（3）の始まりが今日より前・終わりが始まりより前・365 日より先・31 日超え
    let far = ds(jan(10) + time::Duration::days(366));
    for (from, to) in [
        (j(9), j(26)),
        (j(27), j(26)),
        (far.clone(), far),
        (j(26), ds(jan(26) + time::Duration::days(31))),
    ] {
        let (status, body) = update(&router, 3, from, to, None).await;
        assert_code(
            status,
            &body,
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        );
    }

    // 8. 重なり（自分自身は除く）: 3（1/20–1/25）を 4（1/15–1/16）と重ねる
    let (status, body) = update(&router, 3, j(16), j(22), None).await;
    assert_code(
        status,
        &body,
        StatusCode::CONFLICT,
        "time_off_notice_overlaps",
    );
    // 自分の期間の中で縮める・隣り合う日付はよい
    let (status, body) = update(&router, 3, j(17), j(25), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // お休み中の 2 を延ばして、これからの 4 に重ねると 409
    let (status, body) = update(&router, 2, j(8), j(15), None).await;
    assert_code(
        status,
        &body,
        StatusCode::CONFLICT,
        "time_off_notice_overlaps",
    );
    // 断られたものは変わっていない
    let (_, listed) = list(&router, Some(COACH)).await;
    assert_eq!(listed["notices"][0]["ends_on"], j(10));
    assert_eq!(listed["notices"][2]["starts_on"], j(17));
}

#[tokio::test]
async fn update_is_last_write_wins_and_keeps_the_created_time() {
    let repo = world().await;
    let router = coach_router(&repo);
    let (_, before) = list(&router, Some(COACH)).await;
    let created_at = before["notices"][2]["created_at"].clone();
    let (s1, first) = update(&router, 3, j(26), j(27), Some("A")).await;
    let (s2, second) = update(&router, 3, j(26), j(27), Some("B")).await;
    assert_eq!((s1, s2), (StatusCode::OK, StatusCode::OK));
    assert_eq!(first["created_at"], created_at);
    assert_eq!(second["created_at"], created_at);
    assert_eq!(second["message"], "B");
    assert_eq!(second["notice_id"], uuid(3));
}

// ---- 取り消す ----

#[tokio::test]
async fn withdraw_is_idempotent_for_missing_others_and_bad_ids_and_deletes_nothing() {
    let repo = world().await;
    let router = coach_router(&repo);
    for path in [
        item_path(99),
        item_path(9),
        format!("{LIST_PATH}/not-a-uuid"),
        format!("{LIST_PATH}/12345"),
    ] {
        let (status, body) = withdraw_at(&router, &path, Some(COACH)).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{path}: {body}");
        assert_eq!(body, Value::Null, "204 は本文なし");
    }
    let (_, listed) = list(&router, Some(COACH)).await;
    assert_eq!(notice_ids(&listed), vec![uuid(2), uuid(4), uuid(3)]);
    // ほかのコーチの 9 は残っている
    let kept = repo
        .list_active(account_id(OTHER_COACH), now())
        .await
        .unwrap();
    assert_eq!(kept.len(), 1, "ほかのコーチの予告は消えない");
}

#[tokio::test]
async fn withdraw_an_upcoming_and_an_in_progress_notice_twice_is_204_both_times() {
    let repo = world().await;
    let router = coach_router(&repo);
    for id in [3u128, 2] {
        for round in 1..=2 {
            let (status, body) = withdraw_at(&router, &item_path(id), Some(COACH)).await;
            assert_eq!(
                status,
                StatusCode::NO_CONTENT,
                "{id} の {round} 回目: {body}"
            );
        }
    }
    let (_, listed) = list(&router, Some(COACH)).await;
    assert_eq!(notice_ids(&listed), vec![uuid(4)]);
    // 取り消した日付は、新しい予告として入れ直せる
    let (status, body) = create(&router, j(20), j(25), None).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

#[tokio::test]
async fn withdraw_409_for_an_ended_notice_which_stays() {
    let repo = world().await;
    let router = coach_router(&repo);
    let (status, body) = withdraw_at(&router, &item_path(1), Some(COACH)).await;
    assert_code(status, &body, StatusCode::CONFLICT, "time_off_notice_ended");
    // 何度でも同じ 409
    let (status, body) = withdraw_at(&router, &item_path(1), Some(COACH)).await;
    assert_code(status, &body, StatusCode::CONFLICT, "time_off_notice_ended");
    let kept = repo
        .list_active(account_id(COACH), calendar_day::start(jan(1)))
        .await
        .unwrap();
    assert!(
        kept.iter().any(|n| n.id() == nid(1)),
        "終わった予告は消さない"
    );
}

// ---- 生徒 ----

#[tokio::test]
async fn student_gets_the_unfinished_notices_of_a_coach_earliest_first() {
    let repo = world().await;
    let router = student_router(&repo).await;
    let (status, body) = student_list(&router, &coach_uuid(COACH), Some(STUDENT)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // お休み中の 2 が先頭。終わった 1・ほかのコーチの 9 は出ない
    assert_eq!(notice_ids(&body), vec![uuid(2), uuid(4), uuid(3)]);
    let first = &body["notices"][0];
    assert_eq!(first["starts_on"], j(8));
    assert_eq!(first["ends_on"], j(12));
    assert_eq!(first["returns_on"], j(13));
    assert_eq!(first["starts_at"], "2027-01-07T15:00:00Z");
    assert_eq!(first["ends_at"], "2027-01-12T15:00:00Z");
    assert_eq!(first["message"], "旅行です");
    assert_eq!(body["notices"][2]["message"], Value::Null);
    assert!(
        first.get("created_at").is_none(),
        "生徒側は created_at を載せない"
    );
    assert!(first.get("updated_at").is_none());
    // ほかのコーチの分はそのコーチのだけ
    let (status, body) = student_list(&router, &coach_uuid(OTHER_COACH), Some(STUDENT)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(notice_ids(&body), vec![uuid(9)]);
}

#[tokio::test]
async fn student_gets_200_and_an_empty_list_for_a_coach_without_notices() {
    let repo = InMemoryCoachTimeOffNoticeRepository::default();
    let router = student_router(&repo).await;
    let (status, body) = student_list(&router, &coach_uuid(COACH), Some(STUDENT)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["notices"], json!([]));
}

#[tokio::test]
async fn student_gets_404_for_non_coach_unknown_malformed_and_golf_only_coaches_like_get_coach_profile()
 {
    // ゴルフだけのコーチに予告があっても出さない
    let repo = world().await;
    seed(&repo, GOLF_COACH, 20, jan(20), jan(21), None).await;
    let router = student_router(&repo).await;
    for id in [
        coach_uuid(STUDENT),
        coach_uuid(HEADQUARTERS),
        coach_uuid(GOLF_COACH),
        account_id_uuid::format(AccountId::from_u128(99)),
        "not-a-uuid".to_string(),
        "12345".to_string(),
    ] {
        let (status, body) = student_list(&router, &id, Some(STUDENT)).await;
        assert_code(status, &body, StatusCode::NOT_FOUND, "not_found");
    }
}

// ---- 誤りの応答 ----

#[tokio::test]
async fn error_responses_do_not_echo_the_message() {
    let router = coach_router(&world().await);
    let secret = "ひみつのひとこと";
    let cases = [
        // 日付の 422
        json!({ "starts_on": j(9), "ends_on": j(9), "message": secret }),
        // 重なり 409
        json!({ "starts_on": j(21), "ends_on": j(22), "message": secret }),
    ];
    for body in cases {
        let (status, response) = create_raw(&router, Some(COACH), &body.to_string()).await;
        assert!(status.is_client_error(), "{response}");
        assert!(!response.to_string().contains(secret), "{response}");
    }
    let body = json!({ "starts_on": j(26), "ends_on": j(27), "message": secret }).to_string();
    let (status, response) = update_at(&router, &item_path(99), Some(COACH), &body).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(!response.to_string().contains(secret));
}
