//! `GET /business-kpis`（admin-web の `getBusinessKpis`。本部が見る事業の KPI の今の期間と前の期間）の統合テスト。
//! 実装より先に書いた受け入れの試験（t-233。ADR 0017 の c5）。ルートがまだ無い間は 404 で落ちる。
//!
//! 確かめること: 本部だけが呼べること（本部 200・コーチ 403・生徒 403・トークン無し 401）、応答の形が admin-web の OpenAPI の
//! スキーマに合い、6 指標が kpi.yaml の順で名前・北極星・良い向き・単位・母集団の名詞が決めどおりであること、
//! 期間（kpi.yaml の window と window_on から決まる 30 日。`first_lesson_retention_1m` だけ 60 日前に終わる）、
//! 値が出るとき（reason は null）、値が出ないとき（value は null で reason の code と空でない message）、
//! 行動イベントが読めないとき（200 で 12 個の値がすべて期間つきの `unavailable`）。
//!
//! 入力は repo の中の固定のものだけ（K-0186）: 定義は `specs/analytics/kpi.yaml`、行動イベントはこの試験で合成した行、
//! 時刻は固定の時計。期待値はどれも kpi.yaml の式から手で数えた定数で、式を試験の中に写して作らない。
//! 式の評価・期間・reason の順は application の `EvaluateKpis` の 1 か所（その細部は application の `kpi_evaluation`）。
//! この試験は、その結果を契約の形に写せていることを確かめる。
//!
//! 確かめられないこと: `below_group_minimum` は、本物の kpi.yaml では評価器の順（ADR 0017 §4 の ③ が先）で返らないので、
//! この API からは起こせない（code の取りうる値としてだけ許す）。

use std::{
    collections::BTreeMap,
    time::{Duration, SystemTime},
};

use application::{
    analytics::kpi::{
        AttributeValue, BehaviorEventLog, BehaviorEventLogError, BehaviorEventRecord,
        EvaluateKpis, KpiCatalog, KpiDefinition, KpiId,
    },
    identity::{InvalidToken, TokenClaims, TokenVerifier},
    in_memory::FixedClock,
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use domain::identity::{AccountId, Role};
use serde_json::Value;
use serde_yaml::Value as Yaml;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use tower::ServiceExt;

use crate::support;

const DAY: u64 = 86_400;
const HOUR: u64 = 3_600;

/// 集計した時刻: 2026-11-14T00:00:00Z
const COMPUTED_AT: u64 = 1_794_614_400;

const PATH: &str = "/business-kpis";
const HEADQUARTERS: &str = "headquarters:1";
const COACH: &str = "coach:42";
const STUDENT: &str = "student:3";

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

/// 決めた行動イベントを返す（読み出しの失敗を起こすときは `None`）偽の読み出し口。
/// 本物の読み出しと同じく、頼まれたイベント名のものだけを返す。
struct FakeLog(Option<Vec<BehaviorEventRecord>>);

impl BehaviorEventLog for FakeLog {
    async fn events(
        &self,
        names: &[String],
        _until: SystemTime,
    ) -> Result<Vec<BehaviorEventRecord>, BehaviorEventLogError> {
        match &self.0 {
            Some(records) => Ok(records
                .iter()
                .filter(|r| names.contains(&r.name))
                .cloned()
                .collect()),
            None => Err(BehaviorEventLogError::new("object store is down")),
        }
    }
}

// ---------------------------------------------------------------------------
// 入力: kpi.yaml（repo の中の固定のファイル）と、合成した行動イベント
// ---------------------------------------------------------------------------

fn definitions() -> Vec<KpiDefinition> {
    let path = format!(
        "{}/../../../../specs/analytics/kpi.yaml",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let file: Yaml = serde_yaml::from_str(&text).unwrap();
    let string = |item: &Yaml, key: &str| item[key].as_str().unwrap().to_owned();
    file["kpis"]
        .as_sequence()
        .unwrap()
        .iter()
        .map(|item| KpiDefinition {
            id: KpiId::new(string(item, "id")),
            ja: string(item, "ja"),
            north_star: item["north_star"].as_bool().unwrap(),
            formula: string(item, "formula"),
            inputs: item["inputs"]
                .as_sequence()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_owned())
                .collect(),
            window: string(item, "window"),
            window_on: string(item, "window_on"),
            direction: string(item, "direction"),
            note: item["note"].as_str().map(str::to_owned),
        })
        .collect()
}

fn at(secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
}

/// 集計した時刻の `days` 日前。
fn ago(days: u64) -> SystemTime {
    at(COMPUTED_AT - days * DAY)
}

fn txt(s: &str) -> AttributeValue {
    AttributeValue::Text(s.to_owned())
}

fn time_of(t: SystemTime) -> AttributeValue {
    AttributeValue::Time(t)
}

fn rec(name: &str, attributes: Vec<(&str, AttributeValue)>) -> BehaviorEventRecord {
    BehaviorEventRecord {
        name: name.to_owned(),
        attributes: attributes
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect::<BTreeMap<_, _>>(),
    }
}

fn slot_published(slot: &str, starts_at: SystemTime) -> BehaviorEventRecord {
    rec(
        "slot.published",
        vec![
            ("coach_id", txt("c-1")),
            ("slot_id", txt(slot)),
            ("starts_at", time_of(starts_at)),
            (
                "occurred_at",
                time_of(starts_at - Duration::from_secs(2 * DAY)),
            ),
        ],
    )
}

fn booking_confirmed(booking: &str, slot: &str, when: SystemTime) -> BehaviorEventRecord {
    rec(
        "booking.confirmed",
        vec![
            ("student_id", txt("s-booker")),
            ("coach_id", txt("c-1")),
            ("booking_id", txt(booking)),
            ("slot_id", txt(slot)),
            ("occurred_at", time_of(when)),
        ],
    )
}

fn booking_created_trial(student: &str, when: SystemTime) -> BehaviorEventRecord {
    rec(
        "booking.created",
        vec![
            ("student_id", txt(student)),
            ("coach_id", txt("c-1")),
            ("booking_id", txt(&format!("bk-{student}"))),
            ("slot_id", txt(&format!("slot-{student}"))),
            ("is_trial", AttributeValue::Bool(true)),
            ("occurred_at", time_of(when)),
        ],
    )
}

fn first_lesson(student: &str, when: SystemTime) -> BehaviorEventRecord {
    rec(
        "lesson.completed",
        vec![
            ("student_id", txt(student)),
            ("coach_id", txt("c-1")),
            ("lesson_id", txt(&format!("l-{student}"))),
            ("lesson_type", txt("live_lesson")),
            ("is_first_lesson", AttributeValue::Bool(true)),
            ("occurred_at", time_of(when)),
        ],
    )
}

/// 接続の品質が基準どおり（ジッター 30ms・往復 150ms・切断 0 回）で、パケット損失率だけが違う通話。
fn call_ended(call: &str, when: SystemTime, packet_loss_rate: f64) -> BehaviorEventRecord {
    rec(
        "call.ended",
        vec![
            ("student_id", txt("s-1")),
            ("coach_id", txt("c-1")),
            ("booking_id", txt("bk-1")),
            ("session_id", txt(call)),
            ("duration_sec", AttributeValue::Number(1_800.0)),
            ("packet_loss_rate", AttributeValue::Number(packet_loss_rate)),
            ("jitter_ms", AttributeValue::Number(30.0)),
            ("round_trip_ms", AttributeValue::Number(150.0)),
            ("disconnect_count", AttributeValue::Number(0.0)),
            ("occurred_at", time_of(when)),
        ],
    )
}

fn video_submitted(video: &str, when: SystemTime) -> BehaviorEventRecord {
    rec(
        "video.submitted",
        vec![
            ("student_id", txt("s-1")),
            ("coach_id", txt("c-1")),
            ("video_id", txt(video)),
            ("sport", txt("golf")),
            ("occurred_at", time_of(when)),
        ],
    )
}

fn video_returned(video: &str, submitted_at: SystemTime, hours: u64) -> BehaviorEventRecord {
    rec(
        "video_review.returned",
        vec![
            ("student_id", txt("s-1")),
            ("coach_id", txt("c-1")),
            ("video_id", txt(video)),
            ("review_id", txt(&format!("r-{video}"))),
            ("submitted_at", time_of(submitted_at)),
            (
                "occurred_at",
                time_of(submitted_at + Duration::from_secs(hours * HOUR)),
            ),
        ],
    )
}

/// 値が出る指標のための行動イベント（集計した時刻 11/14 から数える。手で数えた値は各テストの表）。
///
/// - 今の期間 [10/15, 11/14): 枠 2 つ（開始が 10 日前と 5 日前）のうち 1 つが確定、通話 2 本、動画 2 本、体験予約 2 件
/// - 前の期間 [9/15, 10/15): 枠 4 つ（40・45・50・55 日前）のうち 1 つが確定、通話 1 本、動画 1 本（未返却）、体験予約 1 件
fn records_with_values() -> Vec<BehaviorEventRecord> {
    vec![
        // slot_fill_rate: 今 1/2 = 0.5、前 1/4 = 0.25
        slot_published("p1", ago(10)),
        booking_confirmed("bk1", "p1", ago(13)),
        slot_published("p2", ago(5)),
        slot_published("p3", ago(40)),
        booking_confirmed("bk3", "p3", ago(43)),
        slot_published("p4", ago(45)),
        slot_published("p5", ago(50)),
        slot_published("p6", ago(55)),
        // call_quality_score: 今 (100 + 92) / 2 = 96、前 100 - 8 * 2.5 = 80
        call_ended("call-1", ago(3), 0.0),
        call_ended("call-2", ago(8), 1.0),
        call_ended("call-3", ago(40), 2.5),
        // video_review_lead_time: 今 中央値(10 時間, 20 時間) = 15、前 未返却を集計時刻までの 40 日 = 960 時間
        video_submitted("v1", ago(10)),
        video_returned("v1", ago(10), 10),
        video_submitted("v2", ago(5)),
        video_returned("v2", ago(5), 20),
        video_submitted("v3", ago(40)),
        // days_to_first_lesson: 今 中央値(4 日, 6 日) = 5、前 3 日
        booking_created_trial("s1", ago(10)),
        first_lesson("s1", ago(6)),
        booking_created_trial("s2", ago(9)),
        first_lesson("s2", ago(3)),
        booking_created_trial("s3", ago(40)),
        first_lesson("s3", ago(37)),
    ]
}

// ---------------------------------------------------------------------------
// 組み立てと呼び出し
// ---------------------------------------------------------------------------

/// `log` から読み、集計した時刻が固定のルーター。ルーターの組み立ての口が変わったら、ここだけを直す。
fn app(log: FakeLog) -> Router {
    let catalog = KpiCatalog::parse(definitions()).expect("本物の kpi.yaml は構文解析できる");
    interface::business_kpis_router(
        EvaluateKpis::new(log, catalog, FixedClock(at(COMPUTED_AT))),
        definitions(),
        FakeTokens,
    )
}

async fn get(app: &Router, token: Option<&str>) -> (StatusCode, Value) {
    let mut request = Request::get(PATH);
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

/// 本部で呼び、200 と契約の形を確かめて本文を返す。
async fn headquarters_reads(log: FakeLog) -> Value {
    let admin = support::Contract::load("admin-web");
    let (status, body) = get(&app(log), Some(HEADQUARTERS)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    admin.assert_response("get", PATH, status, &body);
    body
}

fn instant(value: &Value) -> OffsetDateTime {
    OffsetDateTime::parse(value.as_str().unwrap(), &Rfc3339).unwrap()
}

fn kpi<'a>(body: &'a Value, id: &str) -> &'a Value {
    body["kpis"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["id"] == id)
        .unwrap_or_else(|| panic!("{id} がない: {body}"))
}

const IDS: [&str; 6] = [
    "first_lesson_retention_1m",
    "coach_retention_variance",
    "slot_fill_rate",
    "call_quality_score",
    "video_review_lead_time",
    "days_to_first_lesson",
];

/// 期間 `period`（"current" か "previous"）の窓の `[start, end)` が、集計した時刻から `end_days` 日前に終わる 30 日であること。
/// 日数は kpi.yaml の window（30d）と、`first_lesson_retention_1m` だけ式の `days(60)`（60 日目を観測し終えた生徒）から手で決めた定数。
fn assert_window(value: &Value, end_days: u64, what: &str) {
    assert_eq!(
        instant(&value["window_end"]),
        OffsetDateTime::from(ago(end_days)),
        "{what}: window_end（含まない）"
    );
    assert_eq!(
        instant(&value["window_start"]),
        OffsetDateTime::from(ago(end_days + 30)),
        "{what}: window_start（含む）"
    );
}

/// 期間の終わりが集計した時刻の何日前か: (今の期間, 前の期間)
fn end_days(id: &str) -> (u64, u64) {
    if id == "first_lesson_retention_1m" {
        (60, 90)
    } else {
        (0, 30)
    }
}

fn assert_no_value(value: &Value, code: &str, what: &str) {
    assert!(value["value"].is_null(), "{what}: value は null: {value}");
    assert_eq!(value["reason"]["code"], code, "{what}: {value}");
    let message = value["reason"]["message"].as_str().unwrap_or_default();
    assert!(
        !message.trim().is_empty(),
        "{what}: message は画面にそのまま出せる空でない文: {value}"
    );
}

fn assert_value(value: &Value, expected: f64, what: &str) {
    let actual = value["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("{what}: value が数でない: {value}"));
    assert!(
        (actual - expected).abs() < 1e-9,
        "{what}: {actual} != {expected}"
    );
    assert!(
        value["reason"].is_null(),
        "{what}: 値があるときの reason は null: {value}"
    );
}

// ---------------------------------------------------------------------------
// 権限
// ---------------------------------------------------------------------------

#[tokio::test]
async fn headquarters_reads_the_business_kpis() {
    let body = headquarters_reads(FakeLog(Some(Vec::new()))).await;
    assert!(body["computed_at"].is_string(), "{body}");
}

#[tokio::test]
async fn coach_is_forbidden() {
    let admin = support::Contract::load("admin-web");
    let (status, body) = get(&app(FakeLog(Some(records_with_values()))), Some(COACH)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    admin.assert_response("get", PATH, status, &body);
    assert_eq!(body["code"], "forbidden");
    assert!(body.get("kpis").is_none(), "値を見せない: {body}");
}

#[tokio::test]
async fn student_is_forbidden() {
    let admin = support::Contract::load("admin-web");
    let (status, body) = get(&app(FakeLog(Some(records_with_values()))), Some(STUDENT)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    admin.assert_response("get", PATH, status, &body);
    assert_eq!(body["code"], "forbidden");
    assert!(body.get("kpis").is_none(), "値を見せない: {body}");
}

#[tokio::test]
async fn request_without_a_token_is_unauthorized() {
    let admin = support::Contract::load("admin-web");
    let app = app(FakeLog(Some(records_with_values())));
    for token in [None, Some("garbage")] {
        let (status, body) = get(&app, token).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{token:?}: {body}");
        admin.assert_response("get", PATH, status, &body);
        assert_eq!(body["code"], "unauthorized", "{token:?}");
    }
}

// ---------------------------------------------------------------------------
// 応答の形
// ---------------------------------------------------------------------------

#[tokio::test]
async fn six_kpis_follow_kpi_yaml_order_with_their_unit_and_population_label() {
    let body = headquarters_reads(FakeLog(Some(records_with_values()))).await;

    assert_eq!(
        instant(&body["computed_at"]),
        OffsetDateTime::from(at(COMPUTED_AT)),
        "computed_at は集計した時刻（時計）"
    );
    // (id, name=kpi.yaml の ja, north_star, direction, unit, population_label)
    let expected = [
        (
            "first_lesson_retention_1m",
            "初回レッスン後の 1 ヶ月継続率",
            true,
            "up_is_good",
            "ratio",
            "生徒",
        ),
        (
            "coach_retention_variance",
            "コーチ別継続率の分散",
            false,
            "down_is_good",
            "variance",
            "コーチ",
        ),
        (
            "slot_fill_rate",
            "コーチの予約枠充足率",
            false,
            "up_is_good",
            "ratio",
            "枠",
        ),
        (
            "call_quality_score",
            "通話品質スコア",
            false,
            "up_is_good",
            "score",
            "通話",
        ),
        (
            "video_review_lead_time",
            "添削の返却リードタイム",
            false,
            "down_is_good",
            "hours",
            "動画",
        ),
        (
            "days_to_first_lesson",
            "初回レッスンまでの日数",
            false,
            "down_is_good",
            "days",
            "体験予約",
        ),
    ];
    let kpis = body["kpis"].as_array().unwrap();
    assert_eq!(kpis.len(), expected.len(), "{body}");
    for (item, (id, name, north_star, direction, unit, label)) in kpis.iter().zip(expected) {
        assert_eq!(item["id"], id, "kpi.yaml の順: {body}");
        assert_eq!(item["name"], name, "{id}");
        assert_eq!(item["north_star"], north_star, "{id}");
        assert_eq!(item["direction"], direction, "{id}");
        assert_eq!(item["unit"], unit, "{id}");
        assert_eq!(item["population_label"], label, "{id}");
        assert!(item["current"].is_object() && item["previous"].is_object());
    }
    assert_eq!(
        kpis.iter().filter(|k| k["north_star"] == true).count(),
        1,
        "北極星は 1 つだけ"
    );
}

#[tokio::test]
async fn each_value_carries_its_window_from_kpi_yaml() {
    for log in [FakeLog(Some(records_with_values())), FakeLog(Some(Vec::new()))] {
        let body = headquarters_reads(log).await;
        for id in IDS {
            let (current, previous) = end_days(id);
            assert_window(&kpi(&body, id)["current"], current, &format!("{id} current"));
            assert_window(
                &kpi(&body, id)["previous"],
                previous,
                &format!("{id} previous"),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 値あり（reason は null）
// ---------------------------------------------------------------------------

#[tokio::test]
async fn kpis_with_a_population_return_the_hand_counted_value_and_no_reason() {
    let body = headquarters_reads(FakeLog(Some(records_with_values()))).await;

    // (id, 今の期間の値, 前の期間の値)。値は records_with_values の表を kpi.yaml の式で手で数えたもの
    for (id, current, previous) in [
        ("slot_fill_rate", 0.5, 0.25),
        ("call_quality_score", 96.0, 80.0),
        ("video_review_lead_time", 15.0, 960.0),
        ("days_to_first_lesson", 5.0, 3.0),
    ] {
        let item = kpi(&body, id);
        assert_value(&item["current"], current, &format!("{id} current"));
        assert_value(&item["previous"], previous, &format!("{id} previous"));
    }
}

// ---------------------------------------------------------------------------
// 値なし（value は null。reason の code と空でない message）
// ---------------------------------------------------------------------------

#[tokio::test]
async fn without_any_behavior_event_all_twelve_values_have_no_population() {
    let body = headquarters_reads(FakeLog(Some(Vec::new()))).await;

    let kpis = body["kpis"].as_array().unwrap();
    assert_eq!(kpis.len(), 6, "指標は省かない: {body}");
    for item in kpis {
        for period in ["current", "previous"] {
            assert_no_value(
                &item[period],
                "no_population",
                &format!("{} {period}", item["id"]),
            );
        }
    }
}

#[tokio::test]
async fn a_population_still_being_observed_is_not_observable_yet_with_a_message() {
    // 初回レッスンが 10 日前にあるだけ。60 日目まで見終えた生徒（期間 [8/16, 9/15)）はまだいない
    let records = vec![
        first_lesson("s1", ago(10)),
        rec(
            "subscription.started",
            vec![
                ("student_id", txt("s1")),
                ("subscription_id", txt("sub-s1")),
                ("sport", txt("tennis")),
                ("occurred_at", time_of(ago(9))),
            ],
        ),
    ];
    let body = headquarters_reads(FakeLog(Some(records))).await;

    let item = kpi(&body, "first_lesson_retention_1m");
    assert_no_value(&item["current"], "not_observable_yet", "retention current");
    // 値の組どうしは独立。母集団が無い指標は no_population のまま
    assert_no_value(
        &kpi(&body, "call_quality_score")["current"],
        "no_population",
        "call_quality_score current",
    );
}

#[tokio::test]
async fn messages_differ_by_reason_so_the_screen_can_show_why() {
    let observing = headquarters_reads(FakeLog(Some(vec![first_lesson("s1", ago(10))]))).await;
    let empty = headquarters_reads(FakeLog(Some(Vec::new()))).await;

    let not_observable = &kpi(&observing, "first_lesson_retention_1m")["current"]["reason"];
    let no_population = &kpi(&empty, "first_lesson_retention_1m")["current"]["reason"];
    assert_eq!(not_observable["code"], "not_observable_yet");
    assert_eq!(no_population["code"], "no_population");
    assert_ne!(
        not_observable["message"], no_population["message"],
        "理由が違えば文も違う"
    );
}

// ---------------------------------------------------------------------------
// 読み出しの失敗
// ---------------------------------------------------------------------------

#[tokio::test]
async fn when_the_behavior_events_cannot_be_read_all_twelve_values_are_unavailable_with_windows() {
    let body = headquarters_reads(FakeLog(None)).await;

    let kpis = body["kpis"].as_array().unwrap();
    assert_eq!(kpis.len(), 6, "失敗でも指標は省かない: {body}");
    for (item, id) in kpis.iter().zip(IDS) {
        assert_eq!(item["id"], id);
        let (current, previous) = end_days(id);
        for (period, end) in [("current", current), ("previous", previous)] {
            let what = format!("{id} {period}");
            assert_no_value(&item[period], "unavailable", &what);
            assert_window(&item[period], end, &what);
        }
    }
    // 内部の事情（読み出しの失敗の原因）を利用者に見せない
    assert!(
        !body.to_string().contains("object store is down"),
        "原因の文を出さない: {body}"
    );
}
