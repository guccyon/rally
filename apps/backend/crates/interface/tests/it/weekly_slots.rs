//! `/slots/weekly-preview`・`/slots/weekly` の統合テスト。admin-web の `previewWeeklySlots`・`publishWeeklySlots` の
//! 応答の形を OpenAPI のスキーマで検査し、回ごとの結果（`outcome`）の分け方、プレビューが何も保存せず行動イベントも
//! 発火しないこと、プレビューでは本文の `excluded_starts_at` が結果に効かないこと、公開が公開できる回だけを保存して
//! `slot.published` を 1 回ずつ発火すること、依頼の全体の誤りは 422 `validation_failed` で何も保存しないこと、
//! 保存先の障害は理由を出さない 500、コーチ以外（生徒・本部）は 403・トークンなしは 401 になることを確かめる。
//! Postgres を通した確かめは server の `tests/it/weekly_slots.rs`。
//!
//! `weekly_slots_router(PreviewWeeklySlots, PublishWeeklySlots, tokens)` の形を前提にする（`slot_withdrawal_router` と同じ
//! 並び: ユースケースを使う順に渡し、最後にトークンの検証）。

use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, SystemTime},
};

use application::{
    Unavailable,
    analytics::AnalyticsEvent,
    catalog::CatalogLessonMenuLookup,
    identity::{AccessToken, InvalidToken, TokenClaims, TokenIssuer, TokenVerifier},
    in_memory::{
        FixedClock, InMemoryLessonMenuRepository, InMemorySlotRepository, RecordingAnalyticsSink,
    },
    scheduling::{LessonMenuLookup, PreviewWeeklySlots, PublishWeeklySlots, slot_id_uuid},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use domain::{
    catalog::{LessonMenu, LessonMenuId, Sport},
    identity::{AccountId, Role},
    scheduling::{Slot, SlotCapacity, SlotId, SlotSeats, SlotStatus},
};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::support;

/// 2026-10-26T00:00:00Z（現在時刻）
const NOW: Duration = Duration::from_secs(1_792_972_800);

/// `<役割>:<ID の数値>` の形のトークンを通す偽物（interface は infra のモックに依存できない）。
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

const COACH: &str = "coach:9";
const OTHER_COACH: &str = "coach:8";
const STUDENT: &str = "student:1";
const HEADQUARTERS: &str = "headquarters:5";

/// 内部の理由（接続先・資格情報を含む想定）。500 の応答に出てはならない。
const REASON: &str = "connection to postgres://rally:secret@db.internal:5432 refused";

/// 保存先の障害を返すレッスンメニューの引き先（`lesson_menu_id` を付けた依頼で `Unavailable` になる）。
struct BrokenMenus;

impl LessonMenuLookup for BrokenMenus {
    async fn find_lesson_menus(
        &self,
        _ids: &BTreeSet<LessonMenuId>,
    ) -> Result<BTreeMap<LessonMenuId, LessonMenu>, Unavailable> {
        Err(Unavailable::new(REASON))
    }
}

fn account_id(token: &str) -> AccountId {
    AccountId::from_u128(token.split_once(':').unwrap().1.parse().unwrap())
}

fn clock() -> FixedClock {
    FixedClock(SystemTime::UNIX_EPOCH + NOW)
}

/// 2026-10-26T00:00:00Z から `hours` 時間後
fn at(hours: i64) -> SystemTime {
    let base = SystemTime::UNIX_EPOCH + NOW;
    let shift = Duration::from_secs(hours.unsigned_abs() * 3600);
    if hours >= 0 {
        base + shift
    } else {
        base - shift
    }
}

fn existing(id: u128, coach: &str, from_hour: i64, to_hour: i64) -> Slot {
    Slot::restore(
        SlotId::from_u128(id),
        account_id(coach),
        Sport::Tennis,
        at(from_hour),
        at(to_hour),
        SlotStatus::Open,
        SlotSeats::restore(SlotCapacity::new(1).unwrap(), 0, 0).unwrap(),
    )
    .unwrap()
}

/// 第 1 回（2026-11-02T10:00Z）から数えた第 k 回（0 始まり）の開始（`at` の時間）。2026-11-02 は今の 7 日後
fn week_start(k: i64) -> i64 {
    7 * 24 + 10 + k * 7 * 24
}

fn ts(hours: i64) -> String {
    time::OffsetDateTime::from(at(hours))
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap()
        .replace("+00:00", "Z")
}

/// 既存の枠: 第 2 回（11-09）の 10:30〜11:30（COACH）と、別のコーチの第 1 回と同じ時間の枠（重ならない）
const OVERLAP_ID: u128 = 100;
const OTHERS_ID: u128 = 101;

struct App {
    router: Router,
    slots: InMemorySlotRepository,
    analytics: RecordingAnalyticsSink,
}

fn slots_with_fixture(extra: Vec<Slot>) -> InMemorySlotRepository {
    InMemorySlotRepository::with_slots(
        [
            existing(OVERLAP_ID, COACH, week_start(1) + 1, week_start(1) + 3),
            existing(OTHERS_ID, OTHER_COACH, week_start(0), week_start(0) + 1),
        ]
        .into_iter()
        .chain(extra),
    )
}

fn app() -> App {
    app_with(vec![])
}

/// 固定の既存の枠に `extra` を足した保存先のアプリ
fn app_with(extra: Vec<Slot>) -> App {
    let slots = slots_with_fixture(extra);
    let analytics = RecordingAnalyticsSink::default();
    let menus = InMemoryLessonMenuRepository::default();
    let router = interface::weekly_slots_router(
        PreviewWeeklySlots::new(
            slots.clone(),
            CatalogLessonMenuLookup::new(menus.clone()),
            clock(),
        ),
        PublishWeeklySlots::new(
            slots.clone(),
            CatalogLessonMenuLookup::new(menus),
            analytics.clone(),
            clock(),
        ),
        FakeTokens,
    );
    App {
        router,
        slots,
        analytics,
    }
}

/// 保存先の障害（メニューの引き先）で `Unavailable` になるルーター
fn broken_app() -> Router {
    interface::weekly_slots_router(
        PreviewWeeklySlots::new(slots_with_fixture(vec![]), BrokenMenus, clock()),
        PublishWeeklySlots::new(
            slots_with_fixture(vec![]),
            BrokenMenus,
            RecordingAnalyticsSink::default(),
            clock(),
        ),
        FakeTokens,
    )
}

const PREVIEW: &str = "/slots/weekly-preview";
const PUBLISH: &str = "/slots/weekly";

async fn call(
    router: &Router,
    path: &str,
    token: Option<&str>,
    body: &Value,
) -> (StatusCode, Value) {
    let mut request = Request::post(path).header(header::CONTENT_TYPE, "application/json");
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let response = router
        .clone()
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

/// 契約の形を検査して返す（500 は契約に載せない）
async fn call_checked(
    router: &Router,
    path: &str,
    token: Option<&str>,
    body: &Value,
) -> (StatusCode, Value) {
    let (status, response) = call(router, path, token, body).await;
    support::Contract::load("admin-web").assert_response("post", path, status, &response);
    (status, response)
}

/// 第 1 回が 2026-11-02T10:00Z（今の 7 日後）から 1 時間、4 週の条件
fn conditions() -> Value {
    json!({
        "sport": "tennis",
        "first_starts_at": ts(week_start(0)),
        "first_ends_at": ts(week_start(0) + 2),
        "weeks": 4,
    })
}

fn with(mut body: Value, key: &str, value: Value) -> Value {
    body[key] = value;
    body
}

fn outcomes(body: &Value) -> Vec<&str> {
    body["occurrences"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["outcome"].as_str().unwrap())
        .collect()
}

fn stored_ids(app: &App) -> BTreeSet<SlotId> {
    app.slots.all().into_iter().map(|s| s.id()).collect()
}

fn published_events(app: &App) -> Vec<(SlotId, SystemTime)> {
    app.analytics
        .events()
        .into_iter()
        .map(|event| match event {
            AnalyticsEvent::SlotPublished {
                slot_id, starts_at, ..
            } => (slot_id, starts_at),
            other => panic!("slot.published 以外は発火しない: {other:?}"),
        })
        .collect()
}

#[tokio::test]
async fn preview_marks_each_occurrence_and_matches_the_schema() {
    let app = app();

    let (status, body) = call_checked(&app.router, PREVIEW, Some(COACH), &conditions()).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    // 第 2 回だけが自分の既存の枠と重なる（別のコーチの同じ時間の枠は関係しない）
    assert_eq!(
        body,
        json!({
            "occurrences": [
                { "starts_at": ts(week_start(0)), "ends_at": ts(week_start(0) + 2), "outcome": "publishable" },
                {
                    "starts_at": ts(week_start(1)), "ends_at": ts(week_start(1) + 2), "outcome": "overlaps",
                    "overlapping_slot_id": slot_id_uuid::format(SlotId::from_u128(OVERLAP_ID)),
                },
                { "starts_at": ts(week_start(2)), "ends_at": ts(week_start(2) + 2), "outcome": "publishable" },
                { "starts_at": ts(week_start(3)), "ends_at": ts(week_start(3) + 2), "outcome": "publishable" },
            ],
            "publishable_count": 3,
        })
    );
    // 照会だけ: 何も保存せず、行動イベントも発火しない
    assert_eq!(app.slots.all().len(), 2);
    assert_eq!(app.analytics.events(), vec![]);
}

#[tokio::test]
async fn preview_reports_past_and_too_far_occurrences_by_outcome_not_by_422() {
    let app = app();

    // 第 1 回が 1 週前（過去）、第 2 回は今日の 10:00（公開できる）
    let past = with(conditions(), "first_starts_at", json!(ts(10 - 7 * 24)));
    let past = with(past, "first_ends_at", json!(ts(12 - 7 * 24)));
    let (status, body) = call_checked(&app.router, PREVIEW, Some(COACH), &past).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        outcomes(&body),
        [
            "starts_in_the_past",
            "publishable",
            "publishable",
            "overlaps"
        ]
    );
    assert_eq!(body["publishable_count"], 2);

    // 第 1 回は 359 日後（公開できる）、第 2 回以降は 366 日より先
    let far = with(conditions(), "first_starts_at", json!(ts(359 * 24 + 10)));
    let far = with(far, "first_ends_at", json!(ts(359 * 24 + 12)));
    let far = with(far, "weeks", json!(3));
    let (status, body) = call_checked(&app.router, PREVIEW, Some(COACH), &far).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        outcomes(&body),
        [
            "publishable",
            "starts_too_far_ahead",
            "starts_too_far_ahead"
        ]
    );
}

#[tokio::test]
async fn preview_ignores_excluded_starts_at_in_the_body() {
    let app = app();
    let (_, plain) = call_checked(&app.router, PREVIEW, Some(COACH), &conditions()).await;

    // 公開の本文の項目を付けても、422 にも `excluded` の行にもせず、結果は同じ（並びにない時刻や全部の外しでも同じ）
    for excluded in [
        json!([ts(week_start(0))]),
        json!([ts(week_start(0)), ts(week_start(2)), ts(week_start(2))]),
        json!([
            ts(week_start(0)),
            ts(week_start(1)),
            ts(week_start(2)),
            ts(week_start(3))
        ]),
        json!([ts(week_start(0) + 5)]),
    ] {
        let request = with(conditions(), "excluded_starts_at", excluded.clone());
        let (status, body) = call_checked(&app.router, PREVIEW, Some(COACH), &request).await;
        assert_eq!(status, StatusCode::OK, "{excluded}: {body}");
        assert_eq!(body, plain, "{excluded}");
        assert!(!outcomes(&body).contains(&"excluded"), "{excluded}");
    }
}

#[tokio::test]
async fn publish_saves_only_publishable_occurrences_and_fires_slot_published_for_each() {
    let app = app();

    let (status, body) = call_checked(&app.router, PUBLISH, Some(COACH), &conditions()).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    // プレビューと同じ並びで、publishable が published に変わるだけ
    assert_eq!(
        outcomes(&body),
        ["published", "overlaps", "published", "published"]
    );
    assert_eq!(body["published_count"], 3);
    let occurrences = body["occurrences"].as_array().unwrap();
    assert_eq!(
        occurrences[1]["overlapping_slot_id"],
        slot_id_uuid::format(SlotId::from_u128(OVERLAP_ID))
    );
    assert!(occurrences[1].get("slot_id").is_none());
    let published: Vec<&str> = occurrences
        .iter()
        .filter(|o| o["outcome"] == "published")
        .map(|o| o["slot_id"].as_str().unwrap())
        .collect();
    assert_eq!(published.len(), 3);
    // 保存したのは公開した 3 つと既存の 2 つ。重なった回は保存しない
    assert_eq!(app.slots.all().len(), 5);
    let stored: BTreeSet<String> = stored_ids(&app)
        .into_iter()
        .map(slot_id_uuid::format)
        .collect();
    for id in &published {
        assert!(stored.contains(*id), "{id}");
    }
    // slot.published は公開した回ごとに 1 回（応答の slot_id と一致）
    let fired: BTreeSet<String> = published_events(&app)
        .into_iter()
        .map(|(id, _)| slot_id_uuid::format(id))
        .collect();
    assert_eq!(published_events(&app).len(), 3);
    assert_eq!(fired, published.iter().map(|s| s.to_string()).collect());
}

#[tokio::test]
async fn publish_marks_excluded_occurrences_and_does_not_publish_them() {
    let app = app();
    let request = with(
        conditions(),
        "excluded_starts_at",
        json!([ts(week_start(2)), ts(week_start(2))]),
    );

    let (status, body) = call_checked(&app.router, PUBLISH, Some(COACH), &request).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        outcomes(&body),
        ["published", "overlaps", "excluded", "published"]
    );
    assert_eq!(body["published_count"], 2);
    assert!(body["occurrences"][2].get("slot_id").is_none());
    assert_eq!(app.slots.all().len(), 4);
    assert_eq!(published_events(&app).len(), 2);
}

#[tokio::test]
async fn publish_reports_past_and_too_far_occurrences_without_saving_them() {
    let app = app();

    let past = with(conditions(), "first_starts_at", json!(ts(10 - 7 * 24)));
    let past = with(past, "first_ends_at", json!(ts(12 - 7 * 24)));
    let (status, body) = call_checked(&app.router, PUBLISH, Some(COACH), &past).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        outcomes(&body),
        ["starts_in_the_past", "published", "published", "overlaps"]
    );

    let far = with(conditions(), "first_starts_at", json!(ts(359 * 24 + 10)));
    let far = with(far, "first_ends_at", json!(ts(359 * 24 + 12)));
    let far = with(far, "weeks", json!(3));
    let (status, body) = call_checked(&app.router, PUBLISH, Some(COACH), &far).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        outcomes(&body),
        ["published", "starts_too_far_ahead", "starts_too_far_ahead"]
    );
    // 2 + 2（過去の依頼）+ 1（遠い依頼）
    assert_eq!(app.slots.all().len(), 5);
    assert_eq!(published_events(&app).len(), 3);
}

#[tokio::test]
async fn nothing_left_to_publish_by_judgement_is_200_with_zero_not_422() {
    // 第 1 回を既存の枠（第 2 回は固定の既存の枠）で塞ぎ、第 3 回を外す: 判定の結果で 0 件になるので 200（published_count 0）
    let app = app_with(vec![existing(102, COACH, week_start(0), week_start(0) + 2)]);
    let request = with(
        with(conditions(), "weeks", json!(3)),
        "excluded_starts_at",
        json!([ts(week_start(2))]),
    );

    let (status, body) = call_checked(&app.router, PUBLISH, Some(COACH), &request).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(outcomes(&body), ["overlaps", "overlaps", "excluded"]);
    assert_eq!(body["published_count"], 0);
    assert_eq!(app.slots.all().len(), 3);
    assert_eq!(app.analytics.events(), vec![]);
}

#[tokio::test]
async fn excluding_every_week_or_a_time_outside_the_series_is_422_and_saves_nothing() {
    let app = app();
    let all = [
        ts(week_start(0)),
        ts(week_start(1)),
        ts(week_start(2)),
        ts(week_start(3)),
    ];
    let cases = [
        // 外した週の数が weeks と同じ（同じ時刻の重複は 1 つにまとめる）
        (
            "全部の週を外した",
            with(conditions(), "excluded_starts_at", json!(all)),
        ),
        (
            "重複を 1 つにまとめた後に全部の週を外した",
            with(
                with(conditions(), "weeks", json!(2)),
                "excluded_starts_at",
                json!([all[0], all[1], all[0], all[1]]),
            ),
        ),
        // 並びにない時刻（5 分ずれ・並びの外の週・1 つだけでも）
        (
            "並びにない時刻（回の開始から 1 時間ずれ）",
            with(
                conditions(),
                "excluded_starts_at",
                json!([ts(week_start(0) + 1)]),
            ),
        ),
        (
            "並びにない時刻（第 5 回）",
            with(
                conditions(),
                "excluded_starts_at",
                json!([all[0], ts(week_start(4))]),
            ),
        ),
    ];
    for (name, request) in cases {
        let (status, body) = call_checked(&app.router, PUBLISH, Some(COACH), &request).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{name}: {body}");
        assert_eq!(body["code"], "validation_failed", "{name}");
        assert!(!body["message"].as_str().unwrap().is_empty(), "{name}");
    }
    assert_eq!(app.slots.all().len(), 2, "何も公開しない");
    assert_eq!(app.analytics.events(), vec![], "422 では発火しない");
}

#[tokio::test]
async fn duplicate_excluded_times_count_once_so_it_is_not_422_when_a_week_is_left() {
    let app = app();
    let request = with(
        with(conditions(), "weeks", json!(2)),
        "excluded_starts_at",
        json!([ts(week_start(0)), ts(week_start(0))]),
    );

    let (status, body) = call_checked(&app.router, PUBLISH, Some(COACH), &request).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(outcomes(&body), ["excluded", "overlaps"]);
    assert_eq!(body["published_count"], 0);
}

#[tokio::test]
async fn invalid_conditions_and_unknown_lesson_menu_are_422_validation_failed_for_both_operations()
{
    let app = app();
    let cases = [
        ("weeks が 1", with(conditions(), "weeks", json!(1))),
        ("weeks が 13", with(conditions(), "weeks", json!(13))),
        ("capacity が 0", with(conditions(), "capacity", json!(0))),
        ("capacity が 7", with(conditions(), "capacity", json!(7))),
        (
            "終了が開始と同じ",
            with(conditions(), "first_ends_at", json!(ts(week_start(0)))),
        ),
        (
            "長さが 7 日",
            with(
                conditions(),
                "first_ends_at",
                json!(ts(week_start(0) + 7 * 24)),
            ),
        ),
        (
            "ないレッスンメニュー",
            with(
                conditions(),
                "lesson_menu_id",
                json!("00000000-0000-0000-0000-000000000063"),
            ),
        ),
    ];
    for path in [PREVIEW, PUBLISH] {
        for (name, request) in &cases {
            let (status, body) = call_checked(&app.router, path, Some(COACH), request).await;
            assert_eq!(
                status,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{path} {name}: {body}"
            );
            assert_eq!(body["code"], "validation_failed", "{path} {name}");
        }
    }
    assert_eq!(app.slots.all().len(), 2);
    assert_eq!(app.analytics.events(), vec![]);
}

#[tokio::test]
async fn storage_failure_is_500_internal_without_the_reason() {
    let router = broken_app();
    let request = with(
        conditions(),
        "lesson_menu_id",
        json!("00000000-0000-0000-0000-000000000063"),
    );
    for path in [PREVIEW, PUBLISH] {
        let (status, body) = call(&router, path, Some(COACH), &request).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{path}: {body}");
        assert_eq!(body["code"], "internal", "{path}");
        assert!(!body.to_string().contains("postgres"), "{path}: {body}");
        assert!(!body.to_string().contains("secret"), "{path}: {body}");
    }
}

#[tokio::test]
async fn only_coaches_can_call_and_a_missing_token_is_401() {
    let app = app();
    for path in [PREVIEW, PUBLISH] {
        for token in [STUDENT, HEADQUARTERS] {
            let (status, body) = call_checked(&app.router, path, Some(token), &conditions()).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{path} {token}: {body}");
            assert_eq!(body["code"], "forbidden");
        }
        let (status, body) = call_checked(&app.router, path, None, &conditions()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}: {body}");
    }
    assert_eq!(app.slots.all().len(), 2);
    assert_eq!(app.analytics.events(), vec![]);
}
