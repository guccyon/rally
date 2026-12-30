//! コーチの定型文の 4 操作（admin-web の `listMyReplyPhrases`・`createMyReplyPhrase`・`updateMyReplyPhrase`・
//! `deleteMyReplyPhrase`）の統合テスト。application の in_memory の偽物で組み、応答を admin-web の契約で検査する。
//!
//! 受け入れの試験（作り手より先に書いた）。作り手が満たす形:
//! `interface::coach_reply_phrases_router(list, create, update, delete, tokens) -> Router`
//! （引数は `ListMyReplyPhrases`・`CreateMyReplyPhrase`・`UpdateMyReplyPhrase`・`DeleteMyReplyPhrase` と検証器。コーチだけ）。
//! 道筋: `GET`/`POST /coaches/me/reply-phrases`、`PUT`/`DELETE /coaches/me/reply-phrases/{phrase_id}`
//! （削除の `expected_revision` はクエリ）。
//! 誤りの対応: 題・本文の誤りと `expected_revision` の形の誤り→422 `validation_failed`、直すで定型文が無い・ほかのコーチの・
//! UUID でない→404 `not_found`、版の食い違い→409 `reply_phrase_revision_conflict`、30 件→409 `reply_phrase_limit_reached`、
//! 消すで定型文が無い・ほかのコーチの・UUID でない→何もせず 200。
//!
//! 条件と試験の対応:
//! - 一覧の並び（`created_at` の新しい順、同じなら `phrase_id` 順）・`max_phrases`=30・0 件・ほかのコーチのは出ない → `list_*`
//! - 作る 201（版 1・書いたとおり）→ `create_returns_201_with_revision_1_as_written`
//! - 直す 200（版 +1・同じ内容でも上げる）→ `update_bumps_the_revision_even_when_nothing_changed`
//! - 消す 200（消したあとの一覧・何度でも同じ）→ `delete_returns_the_remaining_list_and_is_idempotent`
//! - 生徒・本部は 4 操作とも 403、トークンなしは 401 → `students_and_headquarters_are_403_*`・`no_token_is_401_*`
//! - ほかのコーチの定型文: 直す 404・消す 200 で消えない・一覧に出ない → `another_coachs_phrase_*`
//! - UUID でない phrase_id: 直す 404・消す 200 → `a_phrase_id_that_is_not_a_uuid_*`
//! - 題・本文の誤りは 422 で、件数・版より先 → `input_errors_are_422_before_the_limit_and_the_revision`
//! - 30 件で 409 `reply_phrase_limit_reached`（29 件なら作れる）→ `the_30th_can_be_made_and_the_31st_is_409`
//! - 古い版は 409 `reply_phrase_revision_conflict` で変わらない → `stale_revisions_are_409_and_change_nothing`
//! - `expected_revision` の欠け・整数でない・0・負は 422 → `expected_revision_must_be_a_positive_integer`
//! - 題 50・本文 200 文字（コードポイント）は通り、1 つ超えると 422 → `text_limits_are_50_and_200_code_points`
//! - 誤りの応答に本文を載せない → `error_responses_do_not_echo_the_text`
//!
//! 29 件から同時に 2 件作る試験は Postgres が要るので server の `tests/it/coach_reply_phrases.rs`。

use std::time::{Duration, SystemTime};

use application::{
    identity::{AccessToken, InvalidToken, TokenClaims, TokenIssuer, TokenVerifier},
    in_memory::{FixedClock, InMemoryCoachReplyPhraseRepository},
    messaging::{
        CoachReplyPhraseRepository, CreateMyReplyPhrase, DeleteMyReplyPhrase, ListMyReplyPhrases,
        UpdateMyReplyPhrase, coach_reply_phrase_id_uuid,
    },
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use domain::{
    identity::{AccountId, Role},
    messaging::{
        CoachReplyPhrase, CoachReplyPhraseBody, CoachReplyPhraseId, CoachReplyPhraseRevision,
        CoachReplyPhraseTitle,
    },
};
use serde_json::{Value, json};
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
const STUDENT_TOKEN: &str = "student:11";
const HEADQUARTERS: &str = "headquarters:1";
const COACH_ID: AccountId = AccountId::from_u128(42);
const OTHER_COACH_ID: AccountId = AccountId::from_u128(43);

const LIST_PATH: &str = "/coaches/me/reply-phrases";
const ITEM_TEMPLATE: &str = "/coaches/me/reply-phrases/{phrase_id}";

/// 2026-10-26T00:00:00Z
fn now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_792_972_800)
}

fn at(secs_before_now: u64) -> SystemTime {
    now() - Duration::from_secs(secs_before_now)
}

fn pid(n: u128) -> CoachReplyPhraseId {
    CoachReplyPhraseId::from_u128(n)
}

fn uuid(n: u128) -> String {
    coach_reply_phrase_id_uuid::to_uuid(pid(n))
        .hyphenated()
        .to_string()
}

fn item_path(n: u128) -> String {
    format!("{LIST_PATH}/{}", uuid(n))
}

/// 定型文 `id`。`created` は今から何秒前に作ったか。
fn phrase(
    id: u128,
    coach: AccountId,
    title: &str,
    body: &str,
    revision: u32,
    created: u64,
) -> CoachReplyPhrase {
    CoachReplyPhrase::restore(
        pid(id),
        coach,
        CoachReplyPhraseTitle::parse(title).unwrap(),
        CoachReplyPhraseBody::parse(body).unwrap(),
        CoachReplyPhraseRevision::new(revision).unwrap(),
        at(created),
        at(created),
    )
}

/// コーチ 42 の定型文 `n` 件（ID は 1000 から）。
fn many(n: u128) -> Vec<CoachReplyPhrase> {
    (0..n)
        .map(|i| {
            phrase(
                1000 + i,
                COACH_ID,
                &format!("題{i}"),
                &format!("本文{i}"),
                1,
                10_000 - i as u64,
            )
        })
        .collect()
}

/// 試験の世界。コーチ 42: 1（版 2・一番古い）・2 と 3（同じ時刻に作った）。コーチ 43: 9。
fn world() -> InMemoryCoachReplyPhraseRepository {
    InMemoryCoachReplyPhraseRepository::with_phrases([
        phrase(
            1,
            COACH_ID,
            "持ち物",
            "ラケットとタオルを持ってきてください",
            2,
            3_000,
        ),
        phrase(
            3,
            COACH_ID,
            "遅刻",
            "遅れるときは早めに連絡をください",
            1,
            1_000,
        ),
        phrase(
            2,
            COACH_ID,
            "お礼",
            "ご受講ありがとうございました",
            1,
            1_000,
        ),
        phrase(
            9,
            OTHER_COACH_ID,
            "ほかのコーチの文",
            "ほかのコーチの本文",
            1,
            500,
        ),
    ])
}

fn router(repo: &InMemoryCoachReplyPhraseRepository) -> Router {
    interface::coach_reply_phrases_router(
        ListMyReplyPhrases::new(repo.clone()),
        CreateMyReplyPhrase::new(repo.clone(), FixedClock(now())),
        UpdateMyReplyPhrase::new(repo.clone(), FixedClock(now())),
        DeleteMyReplyPhrase::new(repo.clone()),
        FakeTokens,
    )
}

/// 1 回の呼び出し。500 以外の応答を admin-web の契約で検査する（`template` は契約の path）。
async fn call(
    router: &Router,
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
    // ルートが無いときの 404 は本文が空。落とさず、各 assert の status の検査で落とす
    let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    if status != StatusCode::INTERNAL_SERVER_ERROR && !bytes.is_empty() {
        support::Contract::load("admin-web").assert_response(
            &method.as_str().to_lowercase(),
            template,
            status,
            &body,
        );
    }
    (status, body)
}

async fn list(router: &Router, token: &str) -> (StatusCode, Value) {
    call(router, Method::GET, LIST_PATH, LIST_PATH, Some(token), None).await
}

async fn create_raw(router: &Router, token: Option<&str>, body: &str) -> (StatusCode, Value) {
    call(
        router,
        Method::POST,
        LIST_PATH,
        LIST_PATH,
        token,
        Some(body),
    )
    .await
}

async fn create(router: &Router, token: &str, title: &str, body: &str) -> (StatusCode, Value) {
    let request = json!({ "title": title, "body": body }).to_string();
    create_raw(router, Some(token), &request).await
}

async fn update_at(
    router: &Router,
    path: &str,
    token: Option<&str>,
    body: &str,
) -> (StatusCode, Value) {
    call(router, Method::PUT, ITEM_TEMPLATE, path, token, Some(body)).await
}

async fn update(
    router: &Router,
    id: u128,
    token: &str,
    title: &str,
    body: &str,
    expected: u32,
) -> (StatusCode, Value) {
    let request =
        json!({ "title": title, "body": body, "expected_revision": expected }).to_string();
    update_at(router, &item_path(id), Some(token), &request).await
}

async fn delete_at(router: &Router, path: &str, token: Option<&str>) -> (StatusCode, Value) {
    call(router, Method::DELETE, ITEM_TEMPLATE, path, token, None).await
}

async fn delete(router: &Router, id: u128, token: &str, expected: u32) -> (StatusCode, Value) {
    delete_at(
        router,
        &format!("{}?expected_revision={expected}", item_path(id)),
        Some(token),
    )
    .await
}

fn ids(list: &Value) -> Vec<String> {
    list["phrases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["phrase_id"].as_str().unwrap().to_owned())
        .collect()
}

fn uuids(ns: &[u128]) -> Vec<String> {
    ns.iter().map(|n| uuid(*n)).collect()
}

async fn stored(
    repo: &InMemoryCoachReplyPhraseRepository,
    coach: AccountId,
) -> Vec<CoachReplyPhrase> {
    repo.list_by_coach(coach).await.unwrap()
}

// ---- 一覧 -----------------------------------------------------------------------------------------------------

#[tokio::test]
async fn list_is_newest_first_with_full_bodies_and_max_phrases() {
    let repo = world();
    let (status, body) = list(&router(&repo), COACH).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // created_at の新しい順。同じなら phrase_id の順（2 → 3）。ほかのコーチの 9 は出ない
    assert_eq!(ids(&body), uuids(&[2, 3, 1]));
    assert_eq!(body["max_phrases"], 30);
    let first = &body["phrases"][0];
    assert_eq!(first["title"], "お礼");
    assert_eq!(first["body"], "ご受講ありがとうございました", "本文は全文");
    assert_eq!(first["revision"], 1);
    assert_eq!(body["phrases"][2]["revision"], 2);
}

#[tokio::test]
async fn list_is_an_empty_array_with_max_phrases_for_a_coach_with_none() {
    let repo = InMemoryCoachReplyPhraseRepository::default();
    let (status, body) = list(&router(&repo), COACH).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!({ "phrases": [], "max_phrases": 30 }));
}

// ---- 作る -----------------------------------------------------------------------------------------------------

#[tokio::test]
async fn create_returns_201_with_revision_1_as_written() {
    let repo = world();
    let router = router(&repo);
    let (status, body) = create(&router, COACH, " 見学\n", "初めての方は\n10 分前にどうぞ ").await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(
        body["title"], " 見学\n",
        "書いたとおり（前後の空白も改行も切らない）"
    );
    assert_eq!(body["body"], "初めての方は\n10 分前にどうぞ ");
    assert_eq!(body["revision"], 1);
    assert_eq!(body["created_at"], body["updated_at"]);
    let id = body["phrase_id"].as_str().unwrap().to_owned();

    // 一覧の先頭（いちばん新しい）に出る。ほかのコーチの一覧は変わらない
    let (_, listed) = list(&router, COACH).await;
    assert_eq!(listed["phrases"].as_array().unwrap().len(), 4);
    assert_eq!(listed["phrases"][0]["phrase_id"], id);
    assert_eq!(stored(&repo, OTHER_COACH_ID).await.len(), 1);

    // 同じ内容でも別の定型文になる
    let (status, again) = create(&router, COACH, " 見学\n", "初めての方は\n10 分前にどうぞ ").await;
    assert_eq!(status, StatusCode::CREATED, "{again}");
    assert_ne!(again["phrase_id"], id);
}

#[tokio::test]
async fn the_30th_can_be_made_and_the_31st_is_409() {
    let repo = InMemoryCoachReplyPhraseRepository::with_phrases(many(29));
    let router = router(&repo);
    let (status, body) = create(&router, COACH, "30 件目", "本文").await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, body) = create(&router, COACH, "31 件目", "本文").await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "reply_phrase_limit_reached");
    assert_eq!(stored(&repo, COACH_ID).await.len(), 30, "作らない");
    // 上限は人ごと。ほかのコーチは作れる
    let (status, body) = create(&router, "coach:43", "別のコーチ", "本文").await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

// ---- 直す -----------------------------------------------------------------------------------------------------

#[tokio::test]
async fn update_bumps_the_revision_even_when_nothing_changed() {
    let repo = world();
    let router = router(&repo);
    let (status, body) = update(&router, 1, COACH, " 持ち物 ", "ラケット\nとタオル", 2).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["phrase_id"], uuid(1));
    assert_eq!(body["title"], " 持ち物 ");
    assert_eq!(body["body"], "ラケット\nとタオル");
    assert_eq!(body["revision"], 3);
    assert_ne!(
        body["updated_at"], body["created_at"],
        "updated_at は今になる"
    );

    // 内容が同じでも版は上がる
    let (status, body) = update(&router, 1, COACH, " 持ち物 ", "ラケット\nとタオル", 3).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["revision"], 4);

    // 一覧の並びは変わらない（created_at の順）。ほかの定型文は変わらない
    let (_, listed) = list(&router, COACH).await;
    assert_eq!(ids(&listed), uuids(&[2, 3, 1]));
    assert_eq!(listed["phrases"][0]["revision"], 1);
}

#[tokio::test]
async fn stale_revisions_are_409_and_change_nothing() {
    let repo = world();
    let router = router(&repo);
    let before = stored(&repo, COACH_ID).await;
    for expected in [1, 3, 99] {
        let (status, body) = update(&router, 1, COACH, "上書き", "上書き", expected).await;
        assert_eq!(status, StatusCode::CONFLICT, "{expected}: {body}");
        assert_eq!(body["code"], "reply_phrase_revision_conflict");
        let (status, body) = delete(&router, 1, COACH, expected).await;
        assert_eq!(status, StatusCode::CONFLICT, "{expected}: {body}");
        assert_eq!(body["code"], "reply_phrase_revision_conflict");
    }
    assert_eq!(stored(&repo, COACH_ID).await, before);
}

// ---- 消す -----------------------------------------------------------------------------------------------------

#[tokio::test]
async fn delete_returns_the_remaining_list_and_is_idempotent() {
    let repo = world();
    let router = router(&repo);
    let (status, body) = delete(&router, 1, COACH, 2).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(ids(&body), uuids(&[2, 3]));
    assert_eq!(body["max_phrases"], 30);

    // 何度消しても同じ 200（もう無いので版が合わなくても 200）
    for expected in [2, 7] {
        let (status, again) = delete(&router, 1, COACH, expected).await;
        assert_eq!(status, StatusCode::OK, "{again}");
        assert_eq!(again, body);
    }
    // ほかのコーチの定型文は残る
    assert_eq!(stored(&repo, OTHER_COACH_ID).await.len(), 1);

    // 最後の 1 件まで消すと空の一覧
    delete(&router, 2, COACH, 1).await;
    let (status, last) = delete(&router, 3, COACH, 1).await;
    assert_eq!(status, StatusCode::OK, "{last}");
    assert_eq!(last, json!({ "phrases": [], "max_phrases": 30 }));
}

// ---- 権限 -----------------------------------------------------------------------------------------------------

#[tokio::test]
async fn students_and_headquarters_are_403_on_all_four_operations() {
    let repo = world();
    let router = router(&repo);
    let before = stored(&repo, COACH_ID).await;
    for token in [STUDENT_TOKEN, HEADQUARTERS] {
        let (status, _) = list(&router, token).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{token} list");
        let (status, _) = create(&router, token, "題", "本文").await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{token} create");
        let (status, _) = update(&router, 1, token, "題", "本文", 2).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{token} update");
        let (status, _) = delete(&router, 1, token, 2).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{token} delete");
    }
    assert_eq!(stored(&repo, COACH_ID).await, before);
}

#[tokio::test]
async fn no_token_is_401_on_all_four_operations() {
    let repo = world();
    let router = router(&repo);
    let request = json!({ "title": "題", "body": "本文", "expected_revision": 2 }).to_string();
    let (status, _) = call(&router, Method::GET, LIST_PATH, LIST_PATH, None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "list");
    let (status, _) = create_raw(&router, None, &request).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "create");
    let (status, _) = update_at(&router, &item_path(1), None, &request).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "update");
    let (status, _) = delete_at(
        &router,
        &format!("{}?expected_revision=2", item_path(1)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "delete");
    // 読めないトークンも 401
    let (status, _) = list(&router, "garbage").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "invalid token");
    assert_eq!(stored(&repo, COACH_ID).await.len(), 3);
}

// ---- 持ち主・UUID ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn another_coachs_phrase_is_404_to_update_and_is_left_alone_by_delete() {
    let repo = world();
    let router = router(&repo);
    let theirs = stored(&repo, OTHER_COACH_ID).await;

    for expected in [1, 7] {
        let (status, body) = update(&router, 9, COACH, "乗っ取り", "乗っ取り", expected).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{expected}: {body}");
        assert_eq!(body["code"], "not_found");
        // 無い定型文と区別がつかない（同じ応答）
        let (_, missing) = update(&router, 404, COACH, "乗っ取り", "乗っ取り", expected).await;
        assert_eq!(body, missing);

        // 消すは 200 で、自分の一覧が返り、相手の定型文は消えない
        let (status, body) = delete(&router, 9, COACH, expected).await;
        assert_eq!(status, StatusCode::OK, "{expected}: {body}");
        assert_eq!(
            ids(&body),
            uuids(&[2, 3, 1]),
            "ほかのコーチの定型文は一覧に出ない"
        );
    }
    assert_eq!(stored(&repo, OTHER_COACH_ID).await, theirs);
}

#[tokio::test]
async fn a_phrase_id_that_is_not_a_uuid_is_404_to_update_and_200_to_delete() {
    let repo = world();
    let router = router(&repo);
    for bad in ["not-a-uuid", "123", "00000000-0000-0000-0000-00000000000g"] {
        let path = format!("{LIST_PATH}/{bad}");
        let request = json!({ "title": "題", "body": "本文", "expected_revision": 1 }).to_string();
        let (status, body) = update_at(&router, &path, Some(COACH), &request).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{bad}: {body}");
        assert_eq!(body["code"], "not_found");

        let (status, body) =
            delete_at(&router, &format!("{path}?expected_revision=1"), Some(COACH)).await;
        assert_eq!(status, StatusCode::OK, "{bad}: {body}");
        assert_eq!(ids(&body), uuids(&[2, 3, 1]));
    }
    assert_eq!(stored(&repo, COACH_ID).await.len(), 3);
}

// ---- 入力の誤り -----------------------------------------------------------------------------------------------

#[tokio::test]
async fn input_errors_are_422_before_the_limit_and_the_revision() {
    // 30 件持っていても、誤った入力は 409 でなく 422
    let repo = InMemoryCoachReplyPhraseRepository::with_phrases(many(30));
    let router = router(&repo);
    let too_long_title = "あ".repeat(51);
    let too_long_body = "い".repeat(201);
    let cases = [
        ("", "本文"),
        (" \n\u{3000}", "本文"),
        (too_long_title.as_str(), "本文"),
        ("題", ""),
        ("題", "\n \u{3000}"),
        ("題", too_long_body.as_str()),
    ];
    for (title, body) in cases {
        let (status, response) = create(&router, COACH, title, body).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{title:?}/{body:?}: {response}"
        );
        assert_eq!(response["code"], "validation_failed");
        // 版が古くても（1000 の版は 1）、直す・は 409 でなく 422
        let (status, response) = update(&router, 1000, COACH, title, body, 99).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{title:?}/{body:?}: {response}"
        );
        assert_eq!(response["code"], "validation_failed");
    }
    // 題・本文の欠けや型違い・壊れた JSON も 422
    for raw in [
        r#"{"body":"本文"}"#,
        r#"{"title":"題"}"#,
        r#"{"title":1,"body":"本文"}"#,
        "{",
        "[]",
    ] {
        let (status, response) = create_raw(&router, Some(COACH), raw).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{raw}: {response}"
        );
    }
    assert_eq!(stored(&repo, COACH_ID).await.len(), 30);
}

#[tokio::test]
async fn expected_revision_must_be_a_positive_integer() {
    let repo = world();
    let router = router(&repo);
    let before = stored(&repo, COACH_ID).await;
    // 直す: 欠け・null・文字列・小数・0・負は 422（定型文があっても版の比べより先）
    for raw in [
        r#"{"title":"題","body":"本文"}"#,
        r#"{"title":"題","body":"本文","expected_revision":null}"#,
        r#"{"title":"題","body":"本文","expected_revision":"2"}"#,
        r#"{"title":"題","body":"本文","expected_revision":1.5}"#,
        r#"{"title":"題","body":"本文","expected_revision":-1}"#,
    ] {
        let (status, body) = update_at(&router, &item_path(1), Some(COACH), raw).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{raw}: {body}");
        assert_eq!(body["code"], "validation_failed");
    }
    // 消す: クエリの欠け・整数でない・0・負は 422
    for query in [
        "",
        "?expected_revision=",
        "?expected_revision=abc",
        "?expected_revision=1.5",
        "?expected_revision=-1",
    ] {
        let (status, body) =
            delete_at(&router, &format!("{}{query}", item_path(1)), Some(COACH)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{query}: {body}");
        assert_eq!(body["code"], "validation_failed");
    }
    assert_eq!(stored(&repo, COACH_ID).await, before);
}

#[tokio::test]
async fn text_limits_are_50_and_200_code_points() {
    let repo = InMemoryCoachReplyPhraseRepository::default();
    let router = router(&repo);
    // 数えるのはコードポイント（バイトでも UTF-16 でもない）
    let (status, body) = create(&router, COACH, &"あ".repeat(50), &"😀".repeat(200)).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let id = body["phrase_id"].as_str().unwrap().to_owned();
    let (status, _) = create(&router, COACH, &"あ".repeat(51), "本文").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = create(&router, COACH, "題", &"😀".repeat(201)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(stored(&repo, COACH_ID).await.len(), 1);

    let path = format!("{LIST_PATH}/{id}");
    let ok = json!({ "title": "あ".repeat(50), "body": "😀".repeat(200), "expected_revision": 1 });
    let (status, body) = update_at(&router, &path, Some(COACH), &ok.to_string()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _) = update(&router, uuid_to_n(&id), COACH, "題", &"😀".repeat(201), 2).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

fn uuid_to_n(id: &str) -> u128 {
    coach_reply_phrase_id_uuid::from_uuid(id.parse().unwrap()).as_u128()
}

#[tokio::test]
async fn error_responses_do_not_echo_the_text() {
    let repo = InMemoryCoachReplyPhraseRepository::with_phrases(many(30));
    let router = router(&repo);
    let secret = "ひみつの本文".repeat(40); // 200 文字を超える
    let (status, body) = create(&router, COACH, "題", &secret).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(!body.to_string().contains("ひみつ"), "{body}");
    let (status, body) = create(&router, COACH, "題", "ひみつ").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(!body.to_string().contains("ひみつ"), "{body}");
}
