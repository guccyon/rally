//! コーチの定型文（`GET`/`POST /coaches/me/reply-phrases`・`PUT`/`DELETE /coaches/me/reply-phrases/{phrase_id}`）を、
//! 保存先を Postgres にした組み立て（`server::router_with_postgres`）で通す。受け入れの試験（作り手より先に書いた）。
//!
//! 作り手が満たす形: `server` が `interface::coach_reply_phrases_router(..)` を `PgCoachReplyPhraseRepository` で組み立てて
//! 合流させる（`crates/server/src/features/coach_reply_phrases.rs`）。interface は infra に依存しない。
//!
//! 条件と試験の対応:
//! - 作る 201（版 1）・一覧の並びと `max_phrases`=30・直す 200（版 +1）・消す 200（消したあとの一覧）
//!   → `the_coach_creates_lists_updates_and_deletes_in_postgres`
//! - 本部・生徒のトークンは 4 操作とも 403、トークンなしは 401 → `roles_and_missing_tokens_are_refused_in_postgres`
//! - ほかのコーチの定型文: 直す 404・消す 200 で消えない・一覧に出ない。UUID でない phrase_id: 直す 404・消す 200
//!   → `another_coachs_phrase_and_a_bad_id_in_postgres`
//! - 題・本文の誤りは 422 で件数・版より先、`expected_revision` の欠け・整数でないは 422、30 件で 409
//!   `reply_phrase_limit_reached`、古い版で 409 `reply_phrase_revision_conflict`（変わらない）
//!   → `errors_are_422_before_409_and_stale_revisions_change_nothing_in_postgres`
//! - 29 件で同時に 2 件作ると 1 件だけ 201（もう 1 件は 409）、30 件を超えない
//!   → `two_creates_at_the_same_time_from_29_make_exactly_one`
//! - 同じ版で同時に直すと 1 つだけ 200（もう 1 つは 409）→ `two_updates_with_the_same_revision_end_200_and_409`
//!
//! 契約の形の細かい検査は interface の `tests/it/coach_reply_phrases.rs`。
//! 試験の入力は、この中に書いた固定のデータと、試験ごとの空の DB に作るものだけ（リポジトリの外の設定に頼らない）。
//!
//! Postgres が要るので既定では走らない（`#[ignore]`）。`DATABASE_URL` を設定して
//! `cargo test -p server --test it coach_reply_phrases:: -- --include-ignored` で走らせる。

use application::{
    clock::SystemClock,
    identity::{RegisterAccount, RegisterAccountCommand, TokenClaims, TokenIssuer},
    in_memory::RecordingAnalyticsSink,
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
use tower::ServiceExt;

const LIST_PATH: &str = "/coaches/me/reply-phrases";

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
    // ルートが無いときの 404 は本文が空。パースで落とさず、各 assert の status の検査で落とす
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn list(router: &Router, token: &str) -> (StatusCode, Value) {
    call(router, Method::GET, LIST_PATH, Some(token), None).await
}

async fn create(router: &Router, token: &str, title: &str, body: &str) -> (StatusCode, Value) {
    call(
        router,
        Method::POST,
        LIST_PATH,
        Some(token),
        Some(json!({ "title": title, "body": body })),
    )
    .await
}

async fn update_at(router: &Router, path: &str, token: &str, body: Value) -> (StatusCode, Value) {
    call(router, Method::PUT, path, Some(token), Some(body)).await
}

async fn update(
    router: &Router,
    id: &str,
    token: &str,
    title: &str,
    body: &str,
    expected: u32,
) -> (StatusCode, Value) {
    update_at(
        router,
        &format!("{LIST_PATH}/{id}"),
        token,
        json!({ "title": title, "body": body, "expected_revision": expected }),
    )
    .await
}

async fn delete_at(router: &Router, path: &str, token: Option<&str>) -> (StatusCode, Value) {
    call(router, Method::DELETE, path, token, None).await
}

async fn delete(router: &Router, id: &str, token: &str, expected: u32) -> (StatusCode, Value) {
    delete_at(
        router,
        &format!("{LIST_PATH}/{id}?expected_revision={expected}"),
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

/// アカウントを登録して ID とトークンを返す。
async fn register(pool: &PgPool, email: &str, role: Role) -> (AccountId, String) {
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
    let token = MockTokenService
        .issue(TokenClaims {
            account_id: account.id(),
            role,
        })
        .into_string();
    (account.id(), token)
}

fn router(pool: PgPool) -> Router {
    server::router_with_postgres(pool, SystemClock, RecordingAnalyticsSink::default())
}

/// 題 `題{i}` の定型文を `n` 件作る（作れること自体も確かめる）。
async fn fill(router: &Router, token: &str, n: usize) -> Vec<String> {
    let mut made = Vec::new();
    for i in 0..n {
        let (status, body) = create(router, token, &format!("題{i}"), &format!("本文{i}")).await;
        assert_eq!(status, StatusCode::CREATED, "{i}: {body}");
        made.push(body["phrase_id"].as_str().unwrap().to_owned());
    }
    made
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn the_coach_creates_lists_updates_and_deletes_in_postgres(pool: PgPool) {
    let (_, token) = register(&pool, "coach@example.com", Role::Coach).await;
    let router = router(pool);

    // 最初は空。上限は応答に載る
    let (status, body) = list(&router, &token).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!({ "phrases": [], "max_phrases": 30 }));

    // 作る: 201・版 1・書いたとおり
    let (status, first) = create(&router, &token, " 持ち物\n", "ラケットと\nタオル ").await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    assert_eq!(first["revision"], 1);
    assert_eq!(first["title"], " 持ち物\n");
    assert_eq!(first["body"], "ラケットと\nタオル ");
    let first_id = first["phrase_id"].as_str().unwrap().to_owned();
    // 一覧は created_at の新しい順。後に作ったほうが先に出る
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    let (status, second) = create(&router, &token, "遅刻", "遅れるときは連絡をください").await;
    assert_eq!(status, StatusCode::CREATED, "{second}");
    let second_id = second["phrase_id"].as_str().unwrap().to_owned();
    let (status, body) = list(&router, &token).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(ids(&body), [second_id.clone(), first_id.clone()]);
    assert_eq!(body["max_phrases"], 30);
    assert_eq!(
        body["phrases"][1]["body"], "ラケットと\nタオル ",
        "本文は全文"
    );

    // 直す: 200・版 +1・created_at はそのまま。読み直した値と比べる（保存は Postgres の精度）
    let (_, listed) = list(&router, &token).await;
    let created_at = listed["phrases"][1]["created_at"].clone();
    let (status, updated) = update(&router, &first_id, &token, "持ち物（改）", "ラケット", 1).await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["phrase_id"], first_id);
    assert_eq!(updated["revision"], 2);
    assert_eq!(updated["title"], "持ち物（改）");
    assert_eq!(updated["created_at"], created_at);
    // 内容が同じでも版は上がる。並びは変わらない
    let (status, same) = update(&router, &first_id, &token, "持ち物（改）", "ラケット", 2).await;
    assert_eq!(status, StatusCode::OK, "{same}");
    assert_eq!(same["revision"], 3);
    let (_, listed) = list(&router, &token).await;
    assert_eq!(ids(&listed), [second_id.clone(), first_id.clone()]);
    assert_eq!(listed["phrases"][1]["revision"], 3);

    // 消す: 200・消したあとの一覧。何度消しても 200（版が合わなくても）
    let (status, left) = delete(&router, &first_id, &token, 3).await;
    assert_eq!(status, StatusCode::OK, "{left}");
    assert_eq!(ids(&left), std::slice::from_ref(&second_id));
    assert_eq!(left["max_phrases"], 30);
    let (status, again) = delete(&router, &first_id, &token, 3).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again, left);
    // 消したものを直そうとすると 404
    let (status, body) = update(&router, &first_id, &token, "題", "本文", 3).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["code"], "not_found");
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn roles_and_missing_tokens_are_refused_in_postgres(pool: PgPool) {
    let (_, coach) = register(&pool, "coach@example.com", Role::Coach).await;
    let (_, student) = register(&pool, "student@example.com", Role::Student).await;
    let (_, hq) = register(&pool, "hq@example.com", Role::Headquarters).await;
    let router = router(pool);
    let id = fill(&router, &coach, 1).await.remove(0);

    for token in [&student, &hq] {
        let (status, _) = list(&router, token).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "list");
        let (status, _) = create(&router, token, "題", "本文").await;
        assert_eq!(status, StatusCode::FORBIDDEN, "create");
        let (status, _) = update(&router, &id, token, "上書き", "上書き", 1).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "update");
        let (status, _) = delete(&router, &id, token, 1).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "delete");
    }

    let (status, _) = call(&router, Method::GET, LIST_PATH, None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "list");
    let body = Some(json!({ "title": "題", "body": "本文", "expected_revision": 1 }));
    let (status, _) = call(&router, Method::POST, LIST_PATH, None, body.clone()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "create");
    let (status, _) = call(
        &router,
        Method::PUT,
        &format!("{LIST_PATH}/{id}"),
        None,
        body,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "update");
    let (status, _) = delete_at(
        &router,
        &format!("{LIST_PATH}/{id}?expected_revision=1"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "delete");

    // 何も変わっていない
    let (_, body) = list(&router, &coach).await;
    assert_eq!(ids(&body), std::slice::from_ref(&id));
    assert_eq!(body["phrases"][0]["title"], "題0");
    assert_eq!(body["phrases"][0]["revision"], 1);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn another_coachs_phrase_and_a_bad_id_in_postgres(pool: PgPool) {
    let (_, mine) = register(&pool, "coach@example.com", Role::Coach).await;
    let (_, other) = register(&pool, "other@example.com", Role::Coach).await;
    let router = router(pool);
    let my_ids = fill(&router, &mine, 2).await;
    let their_id = fill(&router, &other, 1).await.remove(0);

    // ほかのコーチの定型文: 直すは 404（無いものと同じ応答）
    let (status, theirs) = update(&router, &their_id, &mine, "乗っ取り", "乗っ取り", 1).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{theirs}");
    assert_eq!(theirs["code"], "not_found");
    let missing_id = "00000000-0000-4000-8000-000000000001";
    let (_, missing) = update(&router, missing_id, &mine, "乗っ取り", "乗っ取り", 1).await;
    assert_eq!(theirs, missing);
    // 消すは 200 で、自分の一覧が返る。相手のものは消えない
    for expected in [1, 9] {
        let (status, left) = delete(&router, &their_id, &mine, expected).await;
        assert_eq!(status, StatusCode::OK, "{left}");
        assert_eq!(left["phrases"].as_array().unwrap().len(), 2);
        assert!(!ids(&left).contains(&their_id), "一覧に出ない");
    }
    let (_, body) = list(&router, &other).await;
    assert_eq!(ids(&body), std::slice::from_ref(&their_id));
    assert_eq!(body["phrases"][0]["title"], "題0");
    assert_eq!(body["phrases"][0]["revision"], 1);
    let (_, body) = list(&router, &mine).await;
    assert_eq!(body["phrases"].as_array().unwrap().len(), 2);

    // UUID でない phrase_id: 直すは 404・消すは 200
    for bad in ["not-a-uuid", "123"] {
        let (status, body) = update_at(
            &router,
            &format!("{LIST_PATH}/{bad}"),
            &mine,
            json!({ "title": "題", "body": "本文", "expected_revision": 1 }),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{bad}: {body}");
        assert_eq!(body["code"], "not_found");
        let (status, left) = delete(&router, bad, &mine, 1).await;
        assert_eq!(status, StatusCode::OK, "{bad}: {left}");
        assert_eq!(left["phrases"].as_array().unwrap().len(), 2);
    }
    let _ = my_ids;
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn errors_are_422_before_409_and_stale_revisions_change_nothing_in_postgres(pool: PgPool) {
    let (_, token) = register(&pool, "coach@example.com", Role::Coach).await;
    let router = router(pool);
    let made = fill(&router, &token, 30).await;
    let target = made[0].clone();

    // 30 件のとき: 作れず 409。ただし誤った入力は 422（件数より先）
    let (status, body) = create(&router, &token, "31 件目", "本文").await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "reply_phrase_limit_reached");
    for (title, text) in [
        ("", "本文"),
        (" \n\u{3000}", "本文"),
        (&"あ".repeat(51), "本文"),
        ("題", ""),
        ("題", "\n \u{3000}"),
        ("題", &"い".repeat(201)),
    ] {
        let (status, body) = create(&router, &token, title, text).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{title:?}/{text:?}: {body}"
        );
        assert_eq!(body["code"], "validation_failed");
        // 版が古くても（版は 1。99 を送る）直すは 422（版より先）
        let (status, body) = update(&router, &target, &token, title, text, 99).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{title:?}/{text:?}: {body}"
        );
    }
    // 上限ちょうどの文字数は通る（直す）
    let (status, body) = update(
        &router,
        &target,
        &token,
        &"あ".repeat(50),
        &"い".repeat(200),
        1,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // expected_revision の欠け・整数でない（直す）、欠け・整数でない・0（消す）は 422
    for raw in [
        json!({ "title": "題", "body": "本文" }),
        json!({ "title": "題", "body": "本文", "expected_revision": null }),
        json!({ "title": "題", "body": "本文", "expected_revision": "2" }),
        json!({ "title": "題", "body": "本文", "expected_revision": 1.5 }),
    ] {
        let (status, body) = update_at(
            &router,
            &format!("{LIST_PATH}/{target}"),
            &token,
            raw.clone(),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{raw}: {body}");
        assert_eq!(body["code"], "validation_failed");
    }
    for query in [
        "",
        "?expected_revision=abc",
        "?expected_revision=1.5",
        "?expected_revision=0",
    ] {
        let (status, body) = delete_at(
            &router,
            &format!("{LIST_PATH}/{target}{query}"),
            Some(&token),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{query}: {body}");
        assert_eq!(body["code"], "validation_failed");
    }

    // 古い版: 直す・消すとも 409 で変わらない（今の版は 2）
    for expected in [1, 3] {
        let (status, body) = update(&router, &target, &token, "上書き", "上書き", expected).await;
        assert_eq!(status, StatusCode::CONFLICT, "{expected}: {body}");
        assert_eq!(body["code"], "reply_phrase_revision_conflict");
        let (status, body) = delete(&router, &target, &token, expected).await;
        assert_eq!(status, StatusCode::CONFLICT, "{expected}: {body}");
        assert_eq!(body["code"], "reply_phrase_revision_conflict");
    }
    let (_, body) = list(&router, &token).await;
    assert_eq!(body["phrases"].as_array().unwrap().len(), 30);
    let kept = body["phrases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["phrase_id"] == target.as_str())
        .unwrap();
    assert_eq!(kept["revision"], 2);
    assert_eq!(kept["title"], "あ".repeat(50));

    // 1 件消せば、また作れる（30 件の上限は今の持ち数で決まる）
    let (status, _) = delete(&router, &target, &token, 2).await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = create(&router, &token, "30 件目", "本文").await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn two_creates_at_the_same_time_from_29_make_exactly_one(pool: PgPool) {
    let (_, token) = register(&pool, "coach@example.com", Role::Coach).await;
    let router = router(pool);
    fill(&router, &token, 29).await;

    let (a, b) = tokio::join!(
        create(&router, &token, "同時 A", "本文 A"),
        create(&router, &token, "同時 B", "本文 B"),
    );
    let mut statuses = [a.0, b.0];
    statuses.sort();
    assert_eq!(
        statuses,
        [StatusCode::CREATED, StatusCode::CONFLICT],
        "{a:?} {b:?}"
    );
    let (winner, loser) = if a.0 == StatusCode::CREATED {
        (a, b)
    } else {
        (b, a)
    };
    assert_eq!(loser.1["code"], "reply_phrase_limit_reached");

    // 30 件を超えない。残るのは勝った側
    let (_, body) = list(&router, &token).await;
    assert_eq!(body["phrases"].as_array().unwrap().len(), 30, "{body}");
    assert!(ids(&body).contains(&winner.1["phrase_id"].as_str().unwrap().to_owned()));
    let titles: Vec<&str> = body["phrases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles.iter().filter(|t| t.starts_with("同時")).count(), 1);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn two_updates_with_the_same_revision_end_200_and_409(pool: PgPool) {
    let (_, token) = register(&pool, "coach@example.com", Role::Coach).await;
    let router = router(pool);
    let id = fill(&router, &token, 1).await.remove(0);

    let (a, b) = tokio::join!(
        update(&router, &id, &token, "画面 A", "本文", 1),
        update(&router, &id, &token, "画面 B", "本文", 1),
    );
    let mut statuses = [a.0, b.0];
    statuses.sort();
    assert_eq!(
        statuses,
        [StatusCode::OK, StatusCode::CONFLICT],
        "{a:?} {b:?}"
    );
    let (winner, loser) = if a.0 == StatusCode::OK {
        (a, b)
    } else {
        (b, a)
    };
    assert_eq!(loser.1["code"], "reply_phrase_revision_conflict");
    assert_eq!(winner.1["revision"], 2);
    // 版は 1 つしか進まず、残るのは勝った側
    let (_, body) = list(&router, &token).await;
    assert_eq!(body["phrases"][0]["revision"], 2, "{body}");
    assert_eq!(body["phrases"][0]["title"], winner.1["title"]);
}
