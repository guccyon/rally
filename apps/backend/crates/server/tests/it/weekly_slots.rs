//! 毎週のまとめ公開（admin-web の `previewWeeklySlots`・`publishWeeklySlots`）を、保存先を Postgres にした組み立て
//! （`server::router_with_postgres`）で通す。確かめること:
//! - プレビューと公開の `outcome` が同じで、`publishable` が `published` に変わるだけ（`overlaps` は `overlapping_slot_id` つき）
//! - 過去・遠すぎ・重なり・外した週の回は公開されない。公開した枠だけが `listMyCoachSlots` で読める
//! - 外した週を除いて残りが全部重なる依頼は 200・`published_count` 0。外した週の数が `weeks` と同じとき、並びにない時刻を
//!   外したときは 422 `validation_failed`（何も公開しない）
//! - 生徒・本部は 403、トークンなしは 401
//! - 行動イベント `slot.published` の数（`RecordingAnalyticsSink` の複製を渡して、依頼ごとの前後の差で数える）:
//!   (1) 外した週と重なる回を含む公開では `published_count` と同じ数で、`slot_id` の集まりが応答と一致する
//!   (2) 200・`published_count` 0 では 0 件 (3) 422 とプレビューでは 0 件
//!
//! 「保存の失敗で 1 件も残らない」は application の c2 の試験で確かめる。応答の形の細かい検査は interface の
//! `tests/weekly_slots.rs`。
//!
//! Postgres が要るので既定では走らない（`#[ignore]`）。`DATABASE_URL` を設定して
//! `cargo test -p server --test it weekly_slots:: -- --include-ignored` で走らせる。

use std::{
    collections::BTreeSet,
    time::{Duration, SystemTime},
};

use application::{
    analytics::AnalyticsEvent,
    clock::SystemClock,
    identity::{RegisterAccount, RegisterAccountCommand, TokenClaims, TokenIssuer},
    in_memory::{FixedClock, RecordingAnalyticsSink},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use domain::{catalog::Sport, identity::Role};
use infra::{MockTokenService, PgAccountRepository};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

/// 2026-10-26T00:00:00Z（時計の固定の時刻）
const NOW: Duration = Duration::from_secs(1_792_972_800);

/// 第 k 回（0 始まり）の開始。第 1 回は 2026-11-02T10:00:00Z で、毎週 +7 日・2 時間（〜12:00）
fn start(k: u64) -> String {
    let day = 2 + 7 * k;
    // 11 月は 30 日まで。12 月にまたがる分は 12 月の日付にする
    if day <= 30 {
        format!("2026-11-{day:02}T10:00:00Z")
    } else {
        format!("2026-12-{:02}T10:00:00Z", day - 30)
    }
}

fn end(k: u64) -> String {
    start(k).replace("T10:", "T12:")
}

/// 4 週（2026-11-02・11-09・11-16・11-23）の条件
fn conditions() -> Value {
    json!({ "sport": "tennis", "first_starts_at": start(0), "first_ends_at": end(0), "weeks": 4 })
}

fn with(mut body: Value, key: &str, value: Value) -> Value {
    body[key] = value;
    body
}

async fn send(router: &Router, request: Request<Body>) -> (StatusCode, Value) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

fn post_json(path: &str, token: Option<&str>, body: &Value) -> Request<Body> {
    let mut request = Request::post(path).header(header::CONTENT_TYPE, "application/json");
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    request.body(Body::from(body.to_string())).unwrap()
}

fn get(path: &str, token: &str) -> Request<Body> {
    Request::get(path)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap()
}

/// コーチを登録してトークンを返す。契約にコーチの登録の操作がないので、ユースケースを直に呼ぶ。
async fn register_coach(pool: &PgPool, email: &str) -> String {
    let account = RegisterAccount::new(
        PgAccountRepository::new(pool.clone()),
        RecordingAnalyticsSink::default(),
        SystemClock,
    )
    .execute(RegisterAccountCommand {
        email: email.to_string(),
        display_name: email.split('@').next().unwrap().to_string(),
        role: Role::Coach,
        sports: vec![Sport::Tennis],
    })
    .await
    .unwrap();
    MockTokenService
        .issue(TokenClaims {
            account_id: account.id(),
            role: Role::Coach,
        })
        .into_string()
}

struct App {
    router: Router,
    analytics: RecordingAnalyticsSink,
    coach: String,
}

async fn app(pool: PgPool) -> App {
    let coach = register_coach(&pool, "tanaka@example.com").await;
    let analytics = RecordingAnalyticsSink::default();
    let router = server::router_with_postgres(
        pool,
        FixedClock(SystemTime::UNIX_EPOCH + NOW),
        analytics.clone(),
    );
    App {
        router,
        analytics,
        coach,
    }
}

impl App {
    /// 単発の公開（`publishSlot`）で既存の枠を置き、`slot_id` を返す
    async fn publish_single(&self, starts_at: &str, ends_at: &str) -> String {
        let body = json!({ "sport": "tennis", "starts_at": starts_at, "ends_at": ends_at });
        let (status, slot) =
            send(&self.router, post_json("/slots", Some(&self.coach), &body)).await;
        assert_eq!(status, StatusCode::CREATED, "{slot}");
        slot["slot_id"].as_str().unwrap().to_string()
    }

    async fn call(&self, path: &str, body: &Value) -> (StatusCode, Value) {
        send(&self.router, post_json(path, Some(&self.coach), body)).await
    }

    /// 自分の枠の一覧（`listMyCoachSlots`）の `slot_id` の集まり
    async fn listed_slot_ids(&self) -> BTreeSet<String> {
        let (status, body) = send(&self.router, get("/coaches/me/slots", &self.coach)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["slots"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["slot"]["slot_id"].as_str().unwrap().to_string())
            .collect()
    }

    /// これまでに発火した `slot.published` の `slot_id`（発火した順）。呼ぶ前後の差で依頼ごとに数える
    fn published_events(&self) -> Vec<String> {
        self.analytics
            .events()
            .into_iter()
            .filter_map(|event| match event {
                AnalyticsEvent::SlotPublished { slot_id, .. } => {
                    Some(application::scheduling::slot_id_uuid::format(slot_id))
                }
                _ => None,
            })
            .collect()
    }
}

fn outcomes(body: &Value) -> Vec<&str> {
    body["occurrences"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["outcome"].as_str().unwrap())
        .collect()
}

fn published_ids(body: &Value) -> BTreeSet<String> {
    body["occurrences"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["outcome"] == "published")
        .map(|o| o["slot_id"].as_str().unwrap().to_string())
        .collect()
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn preview_and_publish_agree_and_only_published_slots_are_listed(pool: PgPool) {
    let app = app(pool).await;
    // 第 2 回（11-09 10:00〜12:00）と重なる既存の枠
    let existing = app
        .publish_single("2026-11-09T11:00:00Z", "2026-11-09T13:00:00Z")
        .await;
    let before = app.listed_slot_ids().await;
    assert_eq!(before, BTreeSet::from([existing.clone()]));
    let events_before = app.published_events().len();

    let (status, preview) = app.call("/slots/weekly-preview", &conditions()).await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(
        outcomes(&preview),
        ["publishable", "overlaps", "publishable", "publishable"]
    );
    assert_eq!(preview["publishable_count"], 3);
    assert_eq!(preview["occurrences"][1]["overlapping_slot_id"], existing);
    // 公開の本文の項目を付けても、プレビューの結果は変わらない
    let (status, with_excluded) = app
        .call(
            "/slots/weekly-preview",
            &with(
                conditions(),
                "excluded_starts_at",
                json!([start(0), start(2)]),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{with_excluded}");
    assert_eq!(with_excluded, preview);
    // プレビューは何も保存せず、行動イベントも発火しない（(3)）
    assert_eq!(app.listed_slot_ids().await, before);
    assert_eq!(app.published_events().len(), events_before);

    let (status, published) = app.call("/slots/weekly", &conditions()).await;
    assert_eq!(status, StatusCode::OK, "{published}");
    // outcome は publishable が published に変わるだけ。それ以外の項目（時刻・overlapping_slot_id）も同じ
    assert_eq!(published["published_count"], 3);
    let mut expected = preview["occurrences"].clone();
    for (occurrence, actual) in expected
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .zip(published["occurrences"].as_array().unwrap())
    {
        if occurrence["outcome"] == "publishable" {
            occurrence["outcome"] = json!("published");
            occurrence["slot_id"] = actual["slot_id"].clone();
        }
    }
    assert_eq!(published["occurrences"], expected);

    // 公開した枠だけが読める（重なった回は枠にならない）
    let mut after = before;
    after.extend(published_ids(&published));
    assert_eq!(after.len(), 4);
    assert_eq!(app.listed_slot_ids().await, after);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn past_too_far_and_excluded_occurrences_are_not_published(pool: PgPool) {
    let app = app(pool).await;

    // 第 1 回は 2026-10-19（過去）、第 2 回（10-26 10:00）と第 4 回は公開、第 3 回（11-02）は外す
    let request = with(
        with(
            conditions(),
            "first_starts_at",
            json!("2026-10-19T10:00:00Z"),
        ),
        "first_ends_at",
        json!("2026-10-19T12:00:00Z"),
    );
    let request = with(
        request,
        "excluded_starts_at",
        json!(["2026-11-02T10:00:00Z"]),
    );
    let (status, body) = app.call("/slots/weekly", &request).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        outcomes(&body),
        ["starts_in_the_past", "published", "excluded", "published"]
    );
    assert_eq!(body["published_count"], 2);
    assert_eq!(app.listed_slot_ids().await, published_ids(&body));

    // 第 1 回は 2027-10-20（359 日後）で公開、第 2 回以降は 366 日より先
    let far = with(
        with(
            conditions(),
            "first_starts_at",
            json!("2027-10-20T10:00:00Z"),
        ),
        "first_ends_at",
        json!("2027-10-20T12:00:00Z"),
    );
    let far = with(far, "weeks", json!(3));
    let (status, far_body) = app.call("/slots/weekly", &far).await;
    assert_eq!(status, StatusCode::OK, "{far_body}");
    assert_eq!(
        outcomes(&far_body),
        ["published", "starts_too_far_ahead", "starts_too_far_ahead"]
    );
    let mut all = published_ids(&body);
    all.extend(published_ids(&far_body));
    assert_eq!(all.len(), 3);
    assert_eq!(app.listed_slot_ids().await, all);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn slot_published_matches_published_count_and_slot_ids_when_an_excluded_week_overlaps(
    pool: PgPool,
) {
    let app = app(pool).await;
    // 5 週の並び。第 2 回（11-09）と重なる既存の枠を置き、第 4 回（11-23）を外す。公開されるのは第 1・3・5 回
    let existing = app
        .publish_single("2026-11-09T09:00:00Z", "2026-11-09T11:00:00Z")
        .await;
    let request = with(
        with(conditions(), "weeks", json!(5)),
        "excluded_starts_at",
        json!([start(3)]),
    );
    let events_before = app.published_events();

    let (status, body) = app.call("/slots/weekly", &request).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        outcomes(&body),
        [
            "published",
            "overlaps",
            "published",
            "excluded",
            "published"
        ]
    );
    assert_eq!(body["occurrences"][1]["overlapping_slot_id"], existing);
    assert_eq!(body["published_count"], 3);
    let events = app.published_events();
    let new_events = &events[events_before.len()..];
    assert_eq!(new_events.len(), 3, "published_count と同じ数");
    assert_eq!(
        new_events.iter().cloned().collect::<BTreeSet<_>>(),
        published_ids(&body),
        "slot_id の集まりが応答と一致する"
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn nothing_left_by_judgement_is_200_with_zero_and_fires_no_event(pool: PgPool) {
    let app = app(pool).await;
    // 第 1・2 回と重なる既存の枠を置き、第 3 回を外す（3 週）。判定の結果で 0 件になるだけなので 200
    let first = app
        .publish_single("2026-11-02T09:00:00Z", "2026-11-02T11:00:00Z")
        .await;
    let second = app
        .publish_single("2026-11-09T11:00:00Z", "2026-11-09T13:00:00Z")
        .await;
    let before = app.listed_slot_ids().await;
    let events_before = app.published_events().len();
    let request = with(
        with(conditions(), "weeks", json!(3)),
        "excluded_starts_at",
        json!([start(2)]),
    );

    let (status, body) = app.call("/slots/weekly", &request).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(outcomes(&body), ["overlaps", "overlaps", "excluded"]);
    assert_eq!(body["occurrences"][0]["overlapping_slot_id"], first);
    assert_eq!(body["occurrences"][1]["overlapping_slot_id"], second);
    assert_eq!(body["published_count"], 0);
    assert_eq!(app.listed_slot_ids().await, before);
    assert_eq!(app.published_events().len(), events_before, "(2) 0 件");
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn excluding_every_week_or_a_time_outside_the_series_is_422_and_publishes_nothing(
    pool: PgPool,
) {
    let app = app(pool).await;
    let existing = app
        .publish_single("2026-11-09T11:00:00Z", "2026-11-09T13:00:00Z")
        .await;
    let before = app.listed_slot_ids().await;
    assert_eq!(before, BTreeSet::from([existing]));
    let events_before = app.published_events().len();

    let all = [start(0), start(1), start(2), start(3)];
    for (name, request) in [
        (
            "外した週の数が weeks と同じ",
            with(conditions(), "excluded_starts_at", json!(all)),
        ),
        (
            "重複を 1 つにまとめた後の外した週の数が weeks と同じ",
            with(
                with(conditions(), "weeks", json!(2)),
                "excluded_starts_at",
                json!([all[0], all[1], all[1], all[0]]),
            ),
        ),
        (
            "並びにない時刻（1 時間ずれ）",
            with(
                conditions(),
                "excluded_starts_at",
                json!(["2026-11-02T11:00:00Z"]),
            ),
        ),
        (
            "並びにない時刻（第 5 回）",
            with(
                conditions(),
                "excluded_starts_at",
                json!([all[0], start(4)]),
            ),
        ),
        ("weeks が 1", with(conditions(), "weeks", json!(1))),
    ] {
        let (status, body) = app.call("/slots/weekly", &request).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{name}: {body}");
        assert_eq!(body["code"], "validation_failed", "{name}");
    }

    assert_eq!(app.listed_slot_ids().await, before, "何も公開しない");
    assert_eq!(app.published_events().len(), events_before, "(3) 0 件");
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn only_coaches_can_call_and_a_missing_token_is_401(pool: PgPool) {
    let app = app(pool).await;
    let (status, body) = send(
        &app.router,
        post_json(
            "/accounts",
            None,
            &json!({ "email": "taro@example.com", "display_name": "たろう", "sport": "tennis" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let student = body["access_token"].as_str().unwrap().to_string();
    let headquarters = MockTokenService
        .issue(TokenClaims {
            account_id: domain::identity::AccountId::from_u128(5),
            role: Role::Headquarters,
        })
        .into_string();

    for path in ["/slots/weekly-preview", "/slots/weekly"] {
        for token in [&student, &headquarters] {
            let (status, body) =
                send(&app.router, post_json(path, Some(token), &conditions())).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{path}: {body}");
            assert_eq!(body["code"], "forbidden", "{path}");
        }
        let (status, body) = send(&app.router, post_json(path, None, &conditions())).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}: {body}");
    }
    assert!(app.listed_slot_ids().await.is_empty(), "何も公開しない");
    assert!(app.published_events().is_empty());
}
