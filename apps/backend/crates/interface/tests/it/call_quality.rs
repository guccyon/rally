//! `GET /headquarters/call-quality/sessions`（admin-web の `listCallQualitySessions`）と
//! `GET /headquarters/call-quality/coaches`（`listCoachCallQuality`）の統合テスト（Issue #1539・tk-87）。
//! 意味の正本は admin-web の openapi.yaml の 2 操作の説明。ただし「代表の予約＝開始した予約の生徒」「`average_score` は
//! 通話ごとの整数スコアの平均（丸めない）」は #1866 のオーナーの決定の意味で書く。
//!
//! スコアの期待値は kpi.yaml の式を**手で計算した定数**（式は写さない。ADR 0018）。計算の入力の kpi.yaml は repo の中の固定のファイル。
//!
//! 作り手が決める口（この試験が仮定した形。違えば `app` の 1 か所を直す）:
//! - `application::live_lesson::ListCallQualitySessions::new(sessions, coach_names, student_names, catalog, clock)`
//! - `application::live_lesson::ListCoachCallQuality::new(sessions, coach_names, catalog, clock)`
//! - `interface::call_quality_router(list_sessions, list_coaches, tokens)`
//!
//! 手計算のスコア（損失率 %, ジッター ms, 往復 ms, 切断）:
//! (0,0,0,0)=100 / (2.5,50,250,1)=100-20-4-6-10=60 / (20,10,100,0)=100-160→0 / (2.5,30,150,0)=80 /
//! (2.625,30,150,0)=100-21=79 / (6.25,30,150,0)=50 / (0.0625,…)=99.5→100 / (0.1875,…)=98.5→99。

use std::{
    collections::BTreeSet,
    time::{Duration, SystemTime},
};

use application::{
    analytics::kpi::{KpiCatalog, KpiDefinition, KpiId},
    identity::{AccountRepository, InvalidToken, TokenClaims, TokenVerifier},
    in_memory::{FixedClock, InMemoryAccountRepository, InMemoryLiveLessonSessionRepository},
    live_lesson::{ListCallQualitySessions, ListCoachCallQuality},
    profile::{ProfileCoachDisplayNameLookup, ProfileStudentDisplayNameLookup},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use domain::{
    catalog::Sport,
    identity::{Account, AccountId, Email, Role},
    live_lesson::{ConnectionQuality, LiveLessonSession, SessionBooking, SessionId},
    profile::DisplayName,
    scheduling::BookingId,
};
use serde_json::{Value, json};
use serde_yaml::Value as Yaml;
use time::{Date, Month, UtcOffset};
use tower::ServiceExt;

use crate::support;

const MINUTE: Duration = Duration::from_secs(60);
const SESSIONS: &str = "/headquarters/call-quality/sessions";
const COACHES: &str = "/headquarters/call-quality/coaches";
const HEADQUARTERS: &str = "headquarters:1";
const COACH: &str = "coach:42";
const STUDENT: &str = "student:3";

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
        Ok(TokenClaims {
            account_id: AccountId::from_u128(id.parse().map_err(|_| InvalidToken)?),
            role,
        })
    }
}

fn uuid(id: u128) -> String {
    format!("00000000-0000-0000-0000-{id:012x}")
}

/// 日本時間の `y-m-d h:mi:s`。
fn jst(y: i32, m: u8, d: u8, h: u8, mi: u8, s: u8) -> SystemTime {
    let at = Date::from_calendar_date(y, Month::try_from(m).unwrap(), d)
        .unwrap()
        .with_hms(h, mi, s)
        .unwrap()
        .assume_offset(UtcOffset::from_hms(9, 0, 0).unwrap());
    SystemTime::UNIX_EPOCH + Duration::from_secs(at.unix_timestamp() as u64)
}

/// 「今」: 2026-11-30 12:00 JST。省略時の 30 日は 2026-11-01〜2026-11-30。
fn now() -> SystemTime {
    jst(2026, 11, 30, 12, 0, 0)
}

/// kpi.yaml（repo の中の固定のファイル）の定義から作った評価器の写し。
fn catalog() -> KpiCatalog {
    let path = format!(
        "{}/../../../../specs/analytics/kpi.yaml",
        env!("CARGO_MANIFEST_DIR")
    );
    let yaml: Yaml = serde_yaml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let definitions = yaml["kpis"]
        .as_sequence()
        .unwrap()
        .iter()
        .map(|item| {
            let s = |key: &str| item[key].as_str().unwrap().to_owned();
            KpiDefinition {
                id: KpiId::new(s("id")),
                ja: s("ja"),
                north_star: item["north_star"].as_bool().unwrap(),
                formula: s("formula"),
                inputs: item["inputs"]
                    .as_sequence()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_str().unwrap().to_owned())
                    .collect(),
                window: s("window"),
                window_on: s("window_on"),
                direction: s("direction"),
                note: item["note"].as_str().map(str::to_owned),
            }
        })
        .collect();
    KpiCatalog::parse(definitions).unwrap()
}

async fn accounts() -> InMemoryAccountRepository {
    let accounts = InMemoryAccountRepository::default();
    // コーチ 43・44・99 のうち 99・44 と生徒 4 はアカウントがない（表示名は null）
    for (id, name, role) in [
        (1, "本部", Role::Headquarters),
        (3, "あおき", Role::Student),
        (5, "ささき", Role::Student),
        (42, "たなか", Role::Coach),
        (43, "いとう", Role::Coach),
        (50, "なかむら", Role::Coach),
    ] {
        accounts
            .insert(
                Account::new(
                    AccountId::from_u128(id),
                    Email::new(format!("user{id}@example.com")).unwrap(),
                    DisplayName::new(name).unwrap(),
                    role,
                    if role == Role::Headquarters {
                        vec![]
                    } else {
                        vec![Sport::Tennis]
                    },
                    SystemTime::UNIX_EPOCH,
                )
                .unwrap(),
            )
            .await
            .unwrap();
    }
    accounts
}

/// 損失率・ジッター・往復・切断。
type Quality = (f64, u32, u32, u32);

const PERFECT: Quality = (0.0, 0, 0, 0); // 100
const SCORE_60: Quality = (2.5, 50, 250, 1); // 60
const SCORE_0: Quality = (20.0, 10, 100, 0); // 0
const SCORE_80: Quality = (2.5, 30, 150, 0); // 80（しきい値ちょうど。低品質ではない）
const SCORE_79: Quality = (2.625, 30, 150, 0); // 79（低品質）
const SCORE_50: Quality = (6.25, 30, 150, 0); // 50

/// 終了した（指標のある）セッション。開始は終了の 30 分前。予約の ID は `100 + id`、代表の予約の生徒は `student`。
fn ended(
    id: u128,
    student: u128,
    coach: u128,
    ended_at: SystemTime,
    q: Quality,
) -> LiveLessonSession {
    LiveLessonSession::restore(
        SessionId::from_u128(id),
        BookingId::from_u128(100 + id),
        AccountId::from_u128(student),
        AccountId::from_u128(coach),
        vec![],
        ended_at - 30 * MINUTE,
        Some((
            ended_at,
            ConnectionQuality::new(q.0, q.1, q.2, q.3).unwrap(),
        )),
    )
    .unwrap()
}

/// 通話中のセッション。
fn in_progress(id: u128, coach: u128, started_at: SystemTime) -> LiveLessonSession {
    LiveLessonSession::restore(
        SessionId::from_u128(id),
        BookingId::from_u128(100 + id),
        AccountId::from_u128(3),
        AccountId::from_u128(coach),
        vec![],
        started_at,
        None,
    )
    .unwrap()
}

/// 本部が終わらせたセッション（指標がない）。
fn ended_by_headquarters(
    id: u128,
    coach: u128,
    started_at: SystemTime,
    ended_at: SystemTime,
) -> LiveLessonSession {
    let mut session = in_progress(id, coach, started_at);
    session
        .end_by_headquarters(AccountId::from_u128(1), ended_at)
        .unwrap();
    session
}

async fn app(sessions: Vec<LiveLessonSession>) -> Router {
    let accounts = accounts().await;
    let repo = InMemoryLiveLessonSessionRepository::with_sessions(sessions);
    interface::call_quality_router(
        ListCallQualitySessions::new(
            repo.clone(),
            ProfileCoachDisplayNameLookup::new(accounts.clone()),
            ProfileStudentDisplayNameLookup::new(accounts.clone()),
            catalog(),
            FixedClock(now()),
        ),
        ListCoachCallQuality::new(
            repo,
            ProfileCoachDisplayNameLookup::new(accounts),
            catalog(),
            FixedClock(now()),
        ),
        FakeTokens,
    )
}

async fn get_with(app: &Router, uri: &str, token: Option<&str>) -> (StatusCode, Value) {
    let mut request = Request::get(uri);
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

/// 本部のトークンで呼び、契約の形も確かめる。
async fn get_ok(app: &Router, path: &str, query: &str) -> (StatusCode, Value) {
    let uri = if query.is_empty() {
        path.to_string()
    } else {
        format!("{path}?{query}")
    };
    let (status, body) = get_with(app, &uri, Some(HEADQUARTERS)).await;
    support::Contract::load("admin-web").assert_response("get", path, status, &body);
    (status, body)
}

fn session_ids(body: &Value) -> Vec<String> {
    body["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["session_id"].as_str().unwrap().to_string())
        .collect()
}

fn coach_ids(body: &Value) -> Vec<String> {
    body["coaches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["coach_id"].as_str().unwrap().to_string())
        .collect()
}

fn f(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("数でない: {value}"))
}

/// 並べ方・件数・1 行の項目の fixture。window は 2026-11-01〜2026-11-30。
///
/// | id | コーチ | 生徒 | 終了（JST） | スコア | 備考 |
/// |----|--------|------|-------------|--------|------|
/// | 1 | 42 | 3 | 11/05 10:00 | 100 | |
/// | 2 | 43 | 3 | 11/06 10:00 | 60 | |
/// | 3 | 42 | 3 | 11/08 10:00 | 60 | 4 と同じ終了の時刻 |
/// | 4 | 43 | 3 | 11/08 10:00 | 60 | |
/// | 5 | 99 | 4 | 11/07 10:00 | 0 | コーチも生徒もアカウントなし |
/// | 6 | 42 | 3 | 11/10 10:00 | 80 | しきい値ちょうど |
/// | 7 | 43 | 3 | 11/11 10:00 | 79 | |
/// | 10 | 44 | 3 | 11/09 10:00 | 0 | アカウントなしのコーチ |
/// | 11 | 42 | 3（ほか 5） | 11/04 10:00 | 100 | グループ。参加 2 人 |
/// | 8 | 42 | | 開始 11/12 | | 通話中（対象外） |
/// | 9 | 42 | | 11/12 | | 本部が終わらせた（対象外） |
fn ranking_sessions() -> Vec<LiveLessonSession> {
    let d = |day: u8| jst(2026, 11, day, 10, 0, 0);
    let group = LiveLessonSession::restore(
        SessionId::from_u128(11),
        BookingId::from_u128(111),
        AccountId::from_u128(3),
        AccountId::from_u128(42),
        vec![SessionBooking::new(
            BookingId::from_u128(211),
            AccountId::from_u128(5),
        )],
        d(4) - 30 * MINUTE,
        Some((d(4), ConnectionQuality::new(0.0, 0, 0, 0).unwrap())),
    )
    .unwrap();
    vec![
        ended(1, 3, 42, d(5), PERFECT),
        ended(2, 3, 43, d(6), SCORE_60),
        ended(3, 3, 42, d(8), SCORE_60),
        ended(4, 3, 43, d(8), SCORE_60),
        ended(5, 4, 99, d(7), SCORE_0),
        ended(6, 3, 42, d(10), SCORE_80),
        ended(7, 3, 43, d(11), SCORE_79),
        in_progress(8, 42, jst(2026, 11, 12, 9, 0, 0)),
        ended_by_headquarters(
            9,
            42,
            jst(2026, 11, 12, 9, 0, 0),
            jst(2026, 11, 12, 20, 0, 0),
        ),
        ended(10, 3, 44, d(9), SCORE_0),
        group,
    ]
}

#[tokio::test]
async fn sessions_are_ordered_by_score_then_newest_ended_then_session_id() {
    let app = app(ranking_sessions()).await;
    let (status, body) = get_ok(&app, SESSIONS, "from=2026-11-01&to=2026-11-30").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // スコア昇順: 0（10 が新しい）→ 0（5）→ 60（3 と 4 は同じ終了の時刻なので id 順、そのあと 2）→ 79 → 80 → 100（1 が新しい→ 11）
    assert_eq!(
        session_ids(&body),
        [10, 5, 3, 4, 2, 7, 6, 1, 11].map(uuid),
        "{body}"
    );
    // 通話中（8）と本部が終わらせた（9）は一覧にも件数にも入らない。低品質は 80 未満（79 まで）
    assert_eq!(body["total_count"], 9, "{body}");
    assert_eq!(body["low_quality_count"], 6, "{body}");
    assert_eq!(body["low_quality_threshold"], 80);
    assert_eq!(body["limit"], 100);
    assert_eq!(body["from"], "2026-11-01");
    assert_eq!(body["to"], "2026-11-30");
    let flags: Vec<bool> = body["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["is_low_quality"].as_bool().unwrap())
        .collect();
    assert_eq!(
        flags,
        [true, true, true, true, true, true, false, false, false]
    );
}

#[tokio::test]
async fn a_session_row_carries_the_metrics_score_names_and_participants() {
    let app = app(ranking_sessions()).await;
    let (_, body) = get_ok(&app, SESSIONS, "from=2026-11-01&to=2026-11-30").await;
    let rows = body["sessions"].as_array().unwrap();
    let row = |id: u128| {
        rows.iter()
            .find(|r| r["session_id"] == uuid(id))
            .unwrap_or_else(|| panic!("{id} がない: {body}"))
    };

    // アカウントのないコーチ・生徒は null（項目はある）
    let five = row(5);
    assert_eq!(five["booking_id"], uuid(105));
    assert_eq!(five["coach_id"], uuid(99));
    assert_eq!(five["started_at"], "2026-11-07T00:30:00Z");
    assert_eq!(five["ended_at"], "2026-11-07T01:00:00Z");
    assert_eq!(five["duration_sec"], 1800);
    assert_eq!(five.get("coach_display_name"), Some(&Value::Null));
    assert_eq!(five.get("student_display_name"), Some(&Value::Null));
    assert_eq!(five["participant_count"], 1);
    assert_eq!(f(&five["packet_loss_rate"]), 20.0);
    assert_eq!(f(&five["jitter_ms"]), 10.0);
    assert_eq!(f(&five["round_trip_ms"]), 100.0);
    assert_eq!(five["disconnect_count"], 0);
    assert_eq!(five["score"].as_i64(), Some(0), "整数: {five}");
    assert_eq!(five["is_low_quality"], true);

    // 4 つの項が効いた点は 60（損失率 %・ジッター・往復・切断の値もそのまま載る）
    let three = row(3);
    assert_eq!(three["score"].as_i64(), Some(60));
    assert_eq!(f(&three["packet_loss_rate"]), 2.5);
    assert_eq!(f(&three["jitter_ms"]), 50.0);
    assert_eq!(f(&three["round_trip_ms"]), 250.0);
    assert_eq!(three["disconnect_count"], 1);
    assert_eq!(three["coach_display_name"], "たなか");
    assert_eq!(three["student_display_name"], "あおき");

    // しきい値ちょうど（80）は低品質ではない。79 は低品質
    assert_eq!(row(6)["score"].as_i64(), Some(80));
    assert_eq!(row(6)["is_low_quality"], false);
    assert_eq!(row(7)["score"].as_i64(), Some(79));
    assert_eq!(row(7)["is_low_quality"], true);

    // グループ: 代表は開始した予約の生徒（あおき）、参加者は 2 人
    let group = row(11);
    assert_eq!(group["booking_id"], uuid(111));
    assert_eq!(group["student_display_name"], "あおき");
    assert_eq!(group["participant_count"], 2);
    assert_eq!(group["score"].as_i64(), Some(100));
}

#[tokio::test]
async fn coaches_are_ordered_by_rate_then_session_count_then_coach_id() {
    let app = app(ranking_sessions()).await;
    let (status, body) = get_ok(&app, COACHES, "from=2026-11-01&to=2026-11-30").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["low_quality_threshold"], 80);
    assert_eq!(body["from"], "2026-11-01");
    assert_eq!(body["to"], "2026-11-30");
    // 43: 3 件中 3 件が低品質（割合 1・3 件）→ 44 と 99: 割合 1・1 件（coach_id の順）→ 42: 4 件中 1 件（0.25）
    assert_eq!(coach_ids(&body), [43, 44, 99, 42].map(uuid), "{body}");
    let rows = body["coaches"].as_array().unwrap();

    // 43: 60・60・79。平均は (60+60+79)/3
    assert_eq!(rows[0]["coach_display_name"], "いとう");
    assert_eq!(rows[0]["session_count"], 3);
    assert_eq!(rows[0]["low_quality_count"], 3);
    assert_eq!(f(&rows[0]["low_quality_rate"]), 1.0);
    assert!(
        (f(&rows[0]["average_score"]) - 199.0 / 3.0).abs() < 1e-9,
        "丸めない: {body}"
    );

    // 44・99: アカウントなしは null
    assert_eq!(rows[1].get("coach_display_name"), Some(&Value::Null));
    assert_eq!(rows[1]["session_count"], 1);
    assert_eq!(f(&rows[1]["average_score"]), 0.0);
    assert_eq!(rows[2].get("coach_display_name"), Some(&Value::Null));

    // 42: 100・60・80・100（通話中と本部が終わらせたセッションは数えない）。割合は 0〜1
    assert_eq!(rows[3]["coach_display_name"], "たなか");
    assert_eq!(rows[3]["session_count"], 4);
    assert_eq!(rows[3]["low_quality_count"], 1);
    assert_eq!(f(&rows[3]["low_quality_rate"]), 0.25);
    assert_eq!(f(&rows[3]["average_score"]), 85.0);
}

#[tokio::test]
async fn average_score_is_the_mean_of_the_per_call_integer_scores() {
    // 99.5 → 100 と 98.5 → 99。整数の平均は 99.5（生の値の平均なら 99.0）
    let d = |day: u8| jst(2026, 11, day, 10, 0, 0);
    let app = app(vec![
        ended(1, 3, 50, d(5), (0.0625, 30, 150, 0)),
        ended(2, 3, 50, d(6), (0.1875, 30, 150, 0)),
    ])
    .await;
    let (_, body) = get_ok(&app, SESSIONS, "from=2026-11-01&to=2026-11-30").await;
    let scores: Vec<i64> = body["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["score"].as_i64().unwrap())
        .collect();
    assert_eq!(scores, [99, 100], "{body}");
    let (_, body) = get_ok(&app, COACHES, "from=2026-11-01&to=2026-11-30").await;
    assert_eq!(f(&body["coaches"][0]["average_score"]), 99.5, "{body}");
    assert_eq!(f(&body["coaches"][0]["low_quality_rate"]), 0.0);
}

/// 期間の fixture: 全て 100 点。終了の時刻（JST）だけが違う。id 順に下の表。
fn period_sessions() -> Vec<LiveLessonSession> {
    [
        jst(2026, 10, 31, 23, 59, 59),
        jst(2026, 11, 1, 0, 0, 0),
        jst(2026, 11, 3, 23, 59, 59),
        jst(2026, 11, 4, 0, 0, 0),
        // 前日の 23 時 40 分に始まり日付をまたいで 0 時 10 分に終わった（ended_at で数える）
        jst(2026, 11, 1, 0, 10, 0),
        // 11/3 に始まり 11/4 0 時 10 分に終わった（外）
        jst(2026, 11, 4, 0, 10, 0),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, ended_at)| ended(i as u128 + 1, 3, 42, ended_at, PERFECT))
    .collect()
}

#[tokio::test]
async fn the_period_is_the_jst_date_of_ended_at_and_the_next_midnight_is_excluded() {
    let app = app(period_sessions()).await;
    let (status, body) = get_ok(&app, SESSIONS, "from=2026-11-01&to=2026-11-03").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // 同じスコアは終了の新しい順: 3（11/3 23:59:59）→ 5（11/1 0:10）→ 2（11/1 0:00）。
    // 1（10/31 23:59:59）・4（to の翌日 0 時ちょうど）・6 は外
    assert_eq!(session_ids(&body), [3, 5, 2].map(uuid), "{body}");
    assert_eq!(body["total_count"], 3);
    let (_, body) = get_ok(&app, COACHES, "from=2026-11-01&to=2026-11-03").await;
    assert_eq!(body["coaches"][0]["session_count"], 3, "{body}");
    // 1 日だけの期間（from = to）
    let (_, body) = get_ok(&app, SESSIONS, "from=2026-11-04&to=2026-11-04").await;
    assert_eq!(session_ids(&body), [6, 4].map(uuid), "{body}");
}

/// 省略時の期間の fixture: 終了の時刻（JST）。id 順。
fn default_period_sessions() -> Vec<LiveLessonSession> {
    [
        jst(2026, 10, 31, 23, 59, 59), // 1
        jst(2026, 11, 1, 0, 0, 0),     // 2
        jst(2026, 11, 4, 23, 59, 59),  // 3
        jst(2026, 11, 5, 0, 0, 0),     // 4
        jst(2026, 11, 10, 23, 59, 59), // 5
        jst(2026, 11, 11, 0, 0, 0),    // 6
        jst(2026, 11, 30, 23, 59, 59), // 7
        jst(2026, 12, 1, 0, 0, 0),     // 8
        jst(2026, 12, 4, 23, 59, 59),  // 9
        jst(2026, 12, 5, 0, 0, 0),     // 10
        jst(2026, 12, 10, 23, 59, 59), // 11
        jst(2026, 12, 11, 0, 0, 0),    // 12
    ]
    .into_iter()
    .enumerate()
    .map(|(i, ended_at)| ended(i as u128 + 1, 3, 42, ended_at, PERFECT))
    .collect()
}

#[tokio::test]
async fn omitted_dates_default_to_the_30_days_including_today() {
    let app = app(default_period_sessions()).await;
    // 今は 11/30 12:00 JST。from/to を省くと 11/01〜11/30（30 日）。11/30 23:59:59 は含み、10/31 23:59:59 と 12/01 0:00 は外
    for path in [SESSIONS, COACHES] {
        let (status, body) = get_ok(&app, path, "").await;
        assert_eq!(status, StatusCode::OK, "{path}: {body}");
        assert_eq!(body["from"], "2026-11-01", "{path}");
        assert_eq!(body["to"], "2026-11-30", "{path}");
    }
    let (_, body) = get_ok(&app, SESSIONS, "").await;
    assert_eq!(session_ids(&body), [7, 6, 5, 4, 3, 2].map(uuid), "{body}");

    // from だけ: from から 30 日目まで（11/05〜12/04）
    let (_, body) = get_ok(&app, SESSIONS, "from=2026-11-05").await;
    assert_eq!(body["from"], "2026-11-05");
    assert_eq!(body["to"], "2026-12-04");
    assert_eq!(session_ids(&body), [9, 8, 7, 6, 5, 4].map(uuid), "{body}");
    let (_, body) = get_ok(&app, COACHES, "from=2026-11-05").await;
    assert_eq!(body["to"], "2026-12-04");
    assert_eq!(body["coaches"][0]["session_count"], 6, "{body}");

    // to だけ: to の 29 日前から（11/11〜12/10）
    let (_, body) = get_ok(&app, SESSIONS, "to=2026-12-10").await;
    assert_eq!(body["from"], "2026-11-11");
    assert_eq!(body["to"], "2026-12-10");
    assert_eq!(session_ids(&body), [11, 10, 9, 8, 7, 6].map(uuid), "{body}");
    let (_, body) = get_ok(&app, COACHES, "to=2026-12-10").await;
    assert_eq!(body["from"], "2026-11-11");
    assert_eq!(body["coaches"][0]["session_count"], 6, "{body}");
}

#[tokio::test]
async fn a_period_of_31_days_is_ok_and_32_days_is_422() {
    let app = app(vec![]).await;
    for path in [SESSIONS, COACHES] {
        // 10/01〜10/31 は 31 日（両端を含めて数える）。0 件でも 200 で空
        let (status, body) = get_ok(&app, path, "from=2026-10-01&to=2026-10-31").await;
        assert_eq!(status, StatusCode::OK, "{path}: {body}");
        // 10/01〜11/01 は 32 日
        let (status, body) = get_ok(&app, path, "from=2026-10-01&to=2026-11-01").await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{path}: {body}");
        assert_eq!(body["code"], "validation_failed");
        // 1 日（from = to）は通る
        let (status, _) = get_ok(&app, path, "from=2026-10-01&to=2026-10-01").await;
        assert_eq!(status, StatusCode::OK, "{path}");
    }
    let (_, body) = get_ok(&app, SESSIONS, "from=2026-10-01&to=2026-10-31").await;
    assert_eq!(body["sessions"], json!([]));
    assert_eq!(body["total_count"], 0);
    assert_eq!(body["low_quality_count"], 0);
    let (_, body) = get_ok(&app, COACHES, "from=2026-10-01&to=2026-10-31").await;
    assert_eq!(body["coaches"], json!([]));
}

#[tokio::test]
async fn invalid_periods_are_422_validation_failed() {
    let app = app(vec![]).await;
    for path in [SESSIONS, COACHES] {
        for query in [
            // to が from より前
            "from=2026-11-02&to=2026-11-01",
            // 日付でない
            "from=2026-11-1&to=2026-11-02",
            "from=abc",
            "to=2026-02-30",
            "from=2026-11-01&to=2026-13-01",
        ] {
            let (status, body) = get_ok(&app, path, query).await;
            assert_eq!(
                status,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{path}?{query}: {body}"
            );
            assert_eq!(body["code"], "validation_failed", "{path}?{query}");
            assert!(
                body["message"].as_str().is_some_and(|m| !m.is_empty()),
                "message に理由: {body}"
            );
        }
    }
}

#[tokio::test]
async fn only_headquarters_can_call_and_missing_tokens_are_401() {
    let app = app(ranking_sessions()).await;
    let contract = support::Contract::load("admin-web");
    for path in [SESSIONS, COACHES] {
        let uri = format!("{path}?from=2026-11-01&to=2026-11-30");
        for token in [COACH, STUDENT] {
            let (status, body) = get_with(&app, &uri, Some(token)).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{path} {token}: {body}");
            contract.assert_response("get", path, status, &body);
        }
        for token in [None, Some("nope")] {
            let (status, body) = get_with(&app, &uri, token).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{path} {token:?}: {body}");
            contract.assert_response("get", path, status, &body);
        }
        // 権限のない呼び出しは期間の検査より先（不正な期間でも 403）
        let (status, _) = get_with(&app, &format!("{path}?from=x"), Some(COACH)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
    }
}

#[tokio::test]
async fn sessions_are_capped_at_the_limit_but_the_counts_are_not() {
    // 1〜102: 50 点（低品質）、終了は id の分だけ後。103〜110: 100 点
    let base = jst(2026, 11, 10, 0, 0, 0);
    let sessions: Vec<_> = (1..=110u128)
        .map(|id| {
            let quality = if id <= 102 { SCORE_50 } else { PERFECT };
            ended(id, 3, 42, base + MINUTE * id as u32, quality)
        })
        .collect();
    let app = app(sessions).await;
    let (status, body) = get_ok(&app, SESSIONS, "from=2026-11-01&to=2026-11-30").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["limit"], 100);
    // スコアの低い側の先頭 100 件（50 点のうち終了の新しい 102 → 3）。100 点の通話は出ない
    let ids = session_ids(&body);
    assert_eq!(ids.len(), 100);
    assert_eq!(ids.first().unwrap(), &uuid(102));
    assert_eq!(ids.last().unwrap(), &uuid(3));
    let unique: BTreeSet<_> = ids.iter().collect();
    assert_eq!(unique.len(), 100);
    // 件数は上限の前
    assert_eq!(body["total_count"], 110);
    assert_eq!(body["low_quality_count"], 102);
    // コーチ別は上限なしで全件を数える
    let (_, body) = get_ok(&app, COACHES, "from=2026-11-01&to=2026-11-30").await;
    assert_eq!(body["coaches"][0]["session_count"], 110, "{body}");
    assert_eq!(body["coaches"][0]["low_quality_count"], 102);
}
