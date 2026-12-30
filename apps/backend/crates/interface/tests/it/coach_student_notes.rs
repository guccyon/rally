//! コーチの生徒のメモの 4 操作（admin-web の `listMyStudentNotes`・`getMyStudentNote`・`saveMyStudentNote`・
//! `deleteMyStudentNote`）の統合テスト。application の in_memory の偽物で組み、応答を admin-web の契約で検査する。
//!
//! 受け入れの試験（作り手より先に書いた）。作り手が満たす形:
//! `interface::coach_student_notes_router(list, get, save, delete, tokens) -> Router`
//! （引数は `ListMyStudentNotes`・`GetMyStudentNote`・`SaveMyStudentNote`・`DeleteMyStudentNote` と検証器。コーチだけ）。
//!
//! 条件と試験の対応:
//! - 作る・直す・空で消す・何もしない → `save_creates_updates_and_a_blank_body_deletes`
//! - 削除（何度消しても同じ 200） → `delete_removes_the_note_and_is_idempotent`
//! - 一覧の note=with/without・excerpt・並べ方・不正な値 → `list_*`
//! - 詳細の next_lesson/previous_lesson・メモなしは null → `detail_*`
//! - 生徒・本部は 4 操作とも 403、トークンなしは 401 → `students_and_headquarters_are_403_on_all_four_operations`
//! - 他のコーチ・自分の生徒でない・いない生徒・UUID でない → 404 で本文なし → `not_my_student_is_404_without_a_body_*`
//! - 古い expected_revision の保存・削除は 409 で変わらない → `stale_revisions_are_409_and_change_nothing`
//! - 2000 文字は保存・2001 は 422、形の違う入力は 422 → `note_length_*`・`malformed_requests_are_422`

use std::time::{Duration, SystemTime};

use application::{
    identity::{
        AccessToken, AccountRepository, InvalidToken, TokenClaims, TokenIssuer, TokenVerifier,
        account_id_uuid,
    },
    in_memory::{
        FixedClock, InMemoryAccountRepository, InMemoryCoachStudentLookup,
        InMemoryCoachStudentNoteRepository,
    },
    matching::{
        DeleteMyStudentNote, GetMyStudentNote, ListMyStudentNotes, NoteLesson, SaveMyStudentNote,
    },
    scheduling::booking_id_uuid,
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use domain::{
    catalog::Sport,
    identity::{Account, AccountId, Email, Role},
    matching::{CoachStudentNote, CoachStudentNoteBody, CoachStudentNoteRevision},
    profile::DisplayName,
    scheduling::BookingId,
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
const OTHER_COACH: &str = "coach:43";
const STUDENT_TOKEN: &str = "student:11";
const HEADQUARTERS: &str = "headquarters:1";

const COACH_ID: AccountId = AccountId::from_u128(42);
const OTHER_COACH_ID: AccountId = AccountId::from_u128(43);
/// 表示名「さくら」。メモなし
const SAKURA: AccountId = AccountId::from_u128(11);
/// 表示名「たろう」。メモあり（版 3）
const TARO: AccountId = AccountId::from_u128(12);
/// アカウントが引けない生徒（表示名は載らない）。メモなし
const GHOST: AccountId = AccountId::from_u128(13);
/// 42 の生徒ではない（43 の生徒）
const STRANGER: AccountId = AccountId::from_u128(14);
/// いない生徒
const UNKNOWN: AccountId = AccountId::from_u128(99);

const NOTE_TEXT: &str = "前回: トスが低い";

/// 2026-10-26T00:00:00Z
fn now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_792_972_800)
}

fn at(offset_secs: i64) -> SystemTime {
    if offset_secs >= 0 {
        now() + Duration::from_secs(offset_secs as u64)
    } else {
        now() - Duration::from_secs(offset_secs.unsigned_abs())
    }
}

fn uuid(id: AccountId) -> String {
    account_id_uuid::format(id)
}

fn note_path(student: AccountId) -> String {
    format!("/coaches/me/students/{}/note", uuid(student))
}

const NOTE_TEMPLATE: &str = "/coaches/me/students/{student_id}/note";
const LIST_PATH: &str = "/coaches/me/student-notes";

async fn account(accounts: &InMemoryAccountRepository, id: AccountId, name: &str, role: Role) {
    accounts
        .insert(
            Account::new(
                id,
                Email::new(format!("user{}@example.com", id.as_u128())).unwrap(),
                DisplayName::new(name).unwrap(),
                role,
                [Sport::Tennis],
                SystemTime::UNIX_EPOCH,
            )
            .unwrap(),
        )
        .await
        .unwrap();
}

fn existing_note(student: AccountId, body: &str, revision: u32) -> CoachStudentNote {
    CoachStudentNote::restore(
        COACH_ID,
        student,
        CoachStudentNoteBody::parse(body).unwrap().unwrap(),
        CoachStudentNoteRevision::new(revision).unwrap(),
        at(-86_400),
        at(-3_600),
    )
}

fn lesson(booking: u128, from: i64) -> NoteLesson {
    NoteLesson {
        booking_id: BookingId::from_u128(booking),
        starts_at: at(from),
        ends_at: at(from + 3_600),
    }
}

/// 試験の世界。コーチ 42 の生徒はさくら（接点が最も新しい）・たろう・名前の引けない生徒。
struct World {
    notes: InMemoryCoachStudentNoteRepository,
    lookup: InMemoryCoachStudentLookup,
    accounts: InMemoryAccountRepository,
}

async fn world() -> World {
    let accounts = InMemoryAccountRepository::default();
    account(&accounts, COACH_ID, "コーチ", Role::Coach).await;
    account(&accounts, OTHER_COACH_ID, "ほかのコーチ", Role::Coach).await;
    account(&accounts, SAKURA, "さくら", Role::Student).await;
    account(&accounts, TARO, "たろう", Role::Student).await;
    account(&accounts, STRANGER, "よそ", Role::Student).await;
    let lookup = InMemoryCoachStudentLookup::default()
        .with_student(COACH_ID, SAKURA, at(7_200))
        .with_student(COACH_ID, TARO, at(-7_200))
        .with_student(COACH_ID, GHOST, at(-172_800))
        .with_student(OTHER_COACH_ID, STRANGER, at(0))
        // さくら: 前回 2 件のうち遅いほう（2）と次 2 件のうち早いほう（3）が載る
        .with_lesson(COACH_ID, SAKURA, lesson(1, -172_800))
        .with_lesson(COACH_ID, SAKURA, lesson(2, -7_200))
        .with_lesson(COACH_ID, SAKURA, lesson(3, 7_200))
        .with_lesson(COACH_ID, SAKURA, lesson(4, 86_400));
    World {
        notes: InMemoryCoachStudentNoteRepository::with_notes([existing_note(TARO, NOTE_TEXT, 3)]),
        lookup,
        accounts,
    }
}

fn router(world: &World, at: SystemTime) -> Router {
    let (n, l, a) = (&world.notes, &world.lookup, &world.accounts);
    interface::coach_student_notes_router(
        ListMyStudentNotes::new(n.clone(), l.clone(), a.clone()),
        GetMyStudentNote::new(n.clone(), l.clone(), a.clone(), FixedClock(at)),
        SaveMyStudentNote::new(n.clone(), l.clone(), a.clone(), FixedClock(at)),
        DeleteMyStudentNote::new(n.clone(), l.clone(), a.clone(), FixedClock(at)),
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
    let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    let body: Value = serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{e}: {bytes:?}"));
    if status != StatusCode::INTERNAL_SERVER_ERROR {
        support::Contract::load("admin-web").assert_response(
            &method.as_str().to_lowercase(),
            template,
            status,
            &body,
        );
    }
    (status, body)
}

async fn list(router: &Router, query: &str, token: &str) -> (StatusCode, Value) {
    call(
        router,
        Method::GET,
        LIST_PATH,
        &format!("{LIST_PATH}{query}"),
        Some(token),
        None,
    )
    .await
}

async fn get(router: &Router, student: AccountId, token: &str) -> (StatusCode, Value) {
    call(
        router,
        Method::GET,
        NOTE_TEMPLATE,
        &note_path(student),
        Some(token),
        None,
    )
    .await
}

async fn save_raw(router: &Router, path: &str, token: &str, body: &str) -> (StatusCode, Value) {
    call(
        router,
        Method::PUT,
        NOTE_TEMPLATE,
        path,
        Some(token),
        Some(body),
    )
    .await
}

async fn save(
    router: &Router,
    student: AccountId,
    token: &str,
    body: &str,
    expected: Option<u32>,
) -> (StatusCode, Value) {
    let request = json!({ "body": body, "expected_revision": expected }).to_string();
    save_raw(router, &note_path(student), token, &request).await
}

async fn delete_at(router: &Router, path: &str, token: &str) -> (StatusCode, Value) {
    call(
        router,
        Method::DELETE,
        NOTE_TEMPLATE,
        path,
        Some(token),
        None,
    )
    .await
}

async fn delete(
    router: &Router,
    student: AccountId,
    token: &str,
    expected: u32,
) -> (StatusCode, Value) {
    delete_at(
        router,
        &format!("{}?expected_revision={expected}", note_path(student)),
        token,
    )
    .await
}

// ---- 作る・直す・空で消す -------------------------------------------------------------------------------------

#[tokio::test]
async fn save_creates_updates_and_a_blank_body_deletes() {
    let world = world().await;

    // メモなし・版なし・空 → 何もしない（200・note は null）
    let (status, body) = save(&router(&world, now()), SAKURA, COACH, "  \u{3000}\n", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["note"], Value::Null);
    assert_eq!(body["student_id"], uuid(SAKURA));
    assert_eq!(body["student_display_name"], "さくら");
    assert_eq!(world.notes_for(SAKURA).await, None, "何もしない");

    // 作る（版 1）。本文は書いたとおり。次・前回のレッスンも添える
    let (status, body) = save(&router(&world, now()), SAKURA, COACH, "初回: サーブ", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["note"],
        json!({
            "body": "初回: サーブ",
            "revision": 1,
            "created_at": "2026-10-26T00:00:00Z",
            "updated_at": "2026-10-26T00:00:00Z",
        })
    );
    assert_eq!(body["next_lesson"]["booking_id"], booking_uuid(3));
    assert_eq!(body["previous_lesson"]["booking_id"], booking_uuid(2));

    // 直す（版 2。created_at はそのまま、updated_at は今）
    let later = now() + Duration::from_secs(60);
    let (status, body) = save(&router(&world, later), SAKURA, COACH, "直した", Some(1)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["note"],
        json!({
            "body": "直した",
            "revision": 2,
            "created_at": "2026-10-26T00:00:00Z",
            "updated_at": "2026-10-26T00:01:00Z",
        })
    );
    // 読み直しても同じ
    let (_, again) = get(&router(&world, later), SAKURA, COACH).await;
    assert_eq!(again["note"]["revision"], 2);
    assert_eq!(again["note"]["body"], "直した");

    // 空で消す（200・note は null）。メモは無くなる
    let (status, body) = save(&router(&world, later), SAKURA, COACH, " ", Some(2)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["note"], Value::Null);
    assert_eq!(world.notes_for(SAKURA).await, None);
    let (_, again) = get(&router(&world, later), SAKURA, COACH).await;
    assert_eq!(again["note"], Value::Null);
}

#[tokio::test]
async fn delete_removes_the_note_and_is_idempotent() {
    let world = world().await;
    let router = router(&world, now());

    let (status, body) = delete(&router, TARO, COACH, 3).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["note"], Value::Null);
    assert_eq!(body["student_id"], uuid(TARO));
    assert_eq!(world.notes_for(TARO).await, None);

    // 何度消しても同じ 200
    let (status, body) = delete(&router, TARO, COACH, 3).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["note"], Value::Null);
}

// ---- 一覧 ---------------------------------------------------------------------------------------------------------

#[tokio::test]
async fn list_returns_my_students_newest_contact_first_with_excerpts() {
    let world = world().await;
    let router = router(&world, now());

    let (status, body) = list(&router, "", COACH).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // 直近の接点の新しい順（さくら → たろう → 名前の引けない生徒）。ほかのコーチの生徒は出ない
    assert_eq!(
        body,
        json!({ "students": [
            { "student_id": uuid(SAKURA), "student_display_name": "さくら" },
            {
                "student_id": uuid(TARO),
                "student_display_name": "たろう",
                "note": { "excerpt": NOTE_TEXT, "updated_at": "2026-10-25T23:00:00Z" },
            },
            { "student_id": uuid(GHOST) },
        ]})
    );
    // 一覧に本文の全文は載らない
    assert!(body["students"][1]["note"].get("body").is_none(), "{body}");
}

#[tokio::test]
async fn list_filters_with_and_without_notes() {
    let world = world().await;
    let router = router(&world, now());

    let (status, body) = list(&router, "?note=with", COACH).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let ids: Vec<&Value> = body["students"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| &s["student_id"])
        .collect();
    assert_eq!(ids, [&json!(uuid(TARO))]);

    let (status, body) = list(&router, "?note=without", COACH).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let ids: Vec<&Value> = body["students"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| &s["student_id"])
        .collect();
    assert_eq!(ids, [&json!(uuid(SAKURA)), &json!(uuid(GHOST))]);
    assert!(
        body["students"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s.get("note").is_none())
    );

    // ほかの値は 422
    for query in ["?note=all", "?note=", "?note=WITH"] {
        let (status, body) = list(&router, query, COACH).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{query}: {body}");
        assert_eq!(body["code"], "validation_failed");
    }
}

#[tokio::test]
async fn list_excerpt_is_the_first_non_blank_line_trimmed_to_100_code_points() {
    let world = world().await;
    let router = router(&world, now());
    let long_line = "あ".repeat(150);
    let text = format!("\n  \n\u{3000}{long_line}  \n二行目");
    let (status, body) = save(&router, SAKURA, COACH, &text, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (_, body) = list(&router, "?note=with", COACH).await;
    let sakura = body["students"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["student_id"] == uuid(SAKURA))
        .unwrap_or_else(|| panic!("{body}"));
    assert_eq!(sakura["note"]["excerpt"], "あ".repeat(100));
}

#[tokio::test]
async fn list_is_empty_for_a_coach_without_students_and_never_shows_other_coaches_notes() {
    let world = world().await;
    let router = router(&world, now());
    let (status, body) = list(&router, "", OTHER_COACH).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // 43 の生徒はよそだけ。42 のメモ（たろう）は出ない
    assert_eq!(
        body,
        json!({ "students": [{ "student_id": uuid(STRANGER), "student_display_name": "よそ" }] })
    );
    let (_, body) = list(&router_for_empty(), "", COACH).await;
    assert_eq!(body, json!({ "students": [] }));
}

fn router_for_empty() -> Router {
    let accounts = InMemoryAccountRepository::default();
    let (n, l) = (
        InMemoryCoachStudentNoteRepository::default(),
        InMemoryCoachStudentLookup::default(),
    );
    interface::coach_student_notes_router(
        ListMyStudentNotes::new(n.clone(), l.clone(), accounts.clone()),
        GetMyStudentNote::new(n.clone(), l.clone(), accounts.clone(), FixedClock(now())),
        SaveMyStudentNote::new(n.clone(), l.clone(), accounts.clone(), FixedClock(now())),
        DeleteMyStudentNote::new(n, l, accounts, FixedClock(now())),
        FakeTokens,
    )
}

// ---- 詳細 ---------------------------------------------------------------------------------------------------------

#[tokio::test]
async fn detail_has_the_note_and_the_nearest_next_and_previous_lessons() {
    let world = world().await;
    let router = router(&world, now());

    let (status, body) = get(&router, SAKURA, COACH).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["note"], Value::Null, "メモが無ければ null");
    assert_eq!(
        body["next_lesson"],
        json!({
            "booking_id": booking_uuid(3),
            "starts_at": "2026-10-26T02:00:00Z",
            "ends_at": "2026-10-26T03:00:00Z",
        })
    );
    assert_eq!(
        body["previous_lesson"],
        json!({
            "booking_id": booking_uuid(2),
            "starts_at": "2026-10-25T22:00:00Z",
            "ends_at": "2026-10-25T23:00:00Z",
        })
    );

    // レッスンの無い生徒には載せない。メモはあれば返る
    let (status, body) = get(&router, TARO, COACH).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["note"]["body"], NOTE_TEXT);
    assert_eq!(body["note"]["revision"], 3);
    assert!(body.get("next_lesson").is_none() && body.get("previous_lesson").is_none());

    // 名前の引けない生徒でも 200（名前は載らない）
    let (status, body) = get(&router, GHOST, COACH).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.get("student_display_name").is_none(), "{body}");
}

// ---- 権限 ---------------------------------------------------------------------------------------------------------

#[tokio::test]
async fn students_and_headquarters_are_403_on_all_four_operations() {
    let world = world().await;
    let router = router(&world, now());
    for token in [STUDENT_TOKEN, HEADQUARTERS] {
        let (s, b) = list(&router, "", token).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "list {token}: {b}");
        assert_eq!(b["code"], "forbidden");
        let (s, b) = get(&router, TARO, token).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "get {token}: {b}");
        assert_eq!(b["code"], "forbidden");
        let (s, b) = save(&router, TARO, token, "横取り", Some(3)).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "save {token}: {b}");
        assert_eq!(b["code"], "forbidden");
        let (s, b) = delete(&router, TARO, token, 3).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "delete {token}: {b}");
        assert_eq!(b["code"], "forbidden");
        assert!(!b.to_string().contains(NOTE_TEXT));
    }
    assert_eq!(world.notes_for(TARO).await.unwrap().1, 3, "何も変えない");
}

#[tokio::test]
async fn no_token_is_401() {
    let world = world().await;
    let router = router(&world, now());
    let (s, b) = call(&router, Method::GET, LIST_PATH, LIST_PATH, None, None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "{b}");
    assert_eq!(b["code"], "unauthorized");
    let (s, b) = call(
        &router,
        Method::GET,
        NOTE_TEMPLATE,
        &note_path(TARO),
        None,
        None,
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "{b}");
}

// ---- 404（生徒の存在を明かさない・本文なし） --------------------------------------------------------------------

#[tokio::test]
async fn not_my_student_is_404_without_a_body_on_get_save_and_delete() {
    let world = world().await;
    let router = router(&world, now());
    // コーチ 42 から見て: 43 の生徒・どのコーチの生徒でもない者・いない生徒
    for student in [STRANGER, UNKNOWN] {
        let (s, b) = get(&router, student, COACH).await;
        assert_not_found(s, &b, "get");
        let (s, b) = save(&router, student, COACH, "書けない", None).await;
        assert_not_found(s, &b, "save");
        let (s, b) = delete(&router, student, COACH, 1).await;
        assert_not_found(s, &b, "delete");
    }
    // 空の本文の保存でも、自分の生徒かの確かめは先（作らないので同じ 404）
    let (s, b) = save(&router, UNKNOWN, COACH, "", None).await;
    assert_not_found(s, &b, "blank save");
    // 何も作られていない
    assert_eq!(world.notes_for(STRANGER).await, None);
    assert_eq!(world.notes_for(UNKNOWN).await, None);
}

#[tokio::test]
async fn another_coach_cannot_read_or_change_my_note_it_is_404() {
    let world = world().await;
    let router = router(&world, now());
    // たろうはコーチ 42 の生徒でメモも 42 のもの。43 から見れば自分の生徒ではない
    let (s, b) = get(&router, TARO, OTHER_COACH).await;
    assert_not_found(s, &b, "get");
    let (s, b) = save(&router, TARO, OTHER_COACH, "のっとり", Some(3)).await;
    assert_not_found(s, &b, "save");
    let (s, b) = delete(&router, TARO, OTHER_COACH, 3).await;
    assert_not_found(s, &b, "delete");
    let (note, revision) = world.notes_for(TARO).await.unwrap();
    assert_eq!(
        (note.as_str(), revision),
        (NOTE_TEXT, 3),
        "42 のメモは変わらない"
    );
}

#[tokio::test]
async fn a_malformed_student_id_is_404_without_a_body() {
    let world = world().await;
    let router = router(&world, now());
    for id in ["not-a-uuid", "123", "00000000-0000-0000-0000-00000000000z"] {
        let path = format!("/coaches/me/students/{id}/note");
        let (s, b) = call(
            &router,
            Method::GET,
            NOTE_TEMPLATE,
            &path,
            Some(COACH),
            None,
        )
        .await;
        assert_not_found(s, &b, id);
        let body = json!({ "body": "x", "expected_revision": null }).to_string();
        let (s, b) = save_raw(&router, &path, COACH, &body).await;
        assert_not_found(s, &b, id);
        let (s, b) = delete_at(&router, &format!("{path}?expected_revision=1"), COACH).await;
        assert_not_found(s, &b, id);
    }
}

fn assert_not_found(status: StatusCode, body: &Value, what: &str) {
    assert_eq!(status, StatusCode::NOT_FOUND, "{what}: {body}");
    assert_eq!(body["code"], "not_found", "{what}");
    assert!(
        body.get("note").is_none() && !body.to_string().contains(NOTE_TEXT),
        "{what}: 本文なし {body}"
    );
}

// ---- 409 ----------------------------------------------------------------------------------------------------------

#[tokio::test]
async fn stale_revisions_are_409_and_change_nothing() {
    let world = world().await;
    let router = router(&world, now() + Duration::from_secs(60));

    // メモあり（版 3）: 古い版・版なし・先の版の保存と、古い版の削除
    for expected in [Some(2), None, Some(4)] {
        let (s, b) = save(&router, TARO, COACH, "上書き", expected).await;
        assert_eq!(s, StatusCode::CONFLICT, "{expected:?}: {b}");
        assert_eq!(b["code"], "note_revision_conflict");
        // 空で消す保存も同じ（古い版では消せない）
        let (s, b) = save(&router, TARO, COACH, "", expected).await;
        assert_eq!(s, StatusCode::CONFLICT, "blank {expected:?}: {b}");
        assert_eq!(b["code"], "note_revision_conflict");
    }
    let (s, b) = delete(&router, TARO, COACH, 2).await;
    assert_eq!(s, StatusCode::CONFLICT, "{b}");
    assert_eq!(b["code"], "note_revision_conflict");
    assert_eq!(
        world.notes_for(TARO).await,
        Some((NOTE_TEXT.to_string(), 3)),
        "変えない"
    );

    // メモなし（ほかの画面で消された）: 数値の版を付けた保存は 409
    let (s, b) = save(&router, SAKURA, COACH, "新しく", Some(1)).await;
    assert_eq!(s, StatusCode::CONFLICT, "{b}");
    assert_eq!(b["code"], "note_revision_conflict");
    assert_eq!(world.notes_for(SAKURA).await, None);
}

#[tokio::test]
async fn a_second_save_with_the_same_revision_is_409() {
    // 同じ版で 2 回目を送る（別の画面が先に直した）と、黙って上書きせず 409。同時の 2 つは server の試験で並べる
    let world = world().await;
    let router = router(&world, now());
    let (s, b) = save(&router, TARO, COACH, "A が先", Some(3)).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let (s, b) = save(&router, TARO, COACH, "B があと", Some(3)).await;
    assert_eq!(s, StatusCode::CONFLICT, "{b}");
    assert_eq!(b["code"], "note_revision_conflict");
    assert_eq!(world.notes_for(TARO).await, Some(("A が先".to_string(), 4)));
}

// ---- 文字数・形 ---------------------------------------------------------------------------------------------------

#[tokio::test]
async fn note_length_2000_code_points_saves_and_2001_is_422() {
    let world = world().await;
    let router = router(&world, now());

    let (s, b) = save(&router, TARO, COACH, &"あ".repeat(2001), Some(3)).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(b["code"], "validation_failed");
    assert_eq!(world.notes_for(TARO).await.unwrap().1, 3, "変えない");
    // 新しく書くときも 422（自分の生徒でも）
    let (s, b) = save(&router, SAKURA, COACH, &"a".repeat(2001), None).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(world.notes_for(SAKURA).await, None);

    // 2000 文字ちょうど（コードポイント。バイト数でなく）は通る
    let (s, b) = save(&router, TARO, COACH, &"あ".repeat(2000), Some(3)).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["note"]["body"].as_str().unwrap().chars().count(), 2000);
    assert_eq!(b["note"]["revision"], 4);
}

#[tokio::test]
async fn malformed_requests_are_422_and_change_nothing() {
    let world = world().await;
    let router = router(&world, now());
    let path = note_path(TARO);
    // expected_revision の欠け・型違い・body の欠け・JSON でない
    for body in [
        json!({ "body": "x" }).to_string(),
        json!({ "body": "x", "expected_revision": "3" }).to_string(),
        json!({ "expected_revision": 3 }).to_string(),
        json!({ "body": 1, "expected_revision": 3 }).to_string(),
        "{".to_string(),
    ] {
        let (s, b) = save_raw(&router, &path, COACH, &body).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{body}: {b}");
        assert_eq!(b["code"], "validation_failed");
    }
    // 削除は expected_revision が必須で整数
    for query in [
        "",
        "?expected_revision=",
        "?expected_revision=abc",
        "?expected_revision=1.5",
    ] {
        let (s, b) = delete_at(&router, &format!("{path}{query}"), COACH).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{query}: {b}");
        assert_eq!(b["code"], "validation_failed");
    }
    assert_eq!(world.notes_for(TARO).await.unwrap().1, 3, "何も変えない");
}

fn booking_uuid(n: u128) -> String {
    booking_id_uuid::format(BookingId::from_u128(n))
}

impl World {
    /// コーチ 42 のその生徒のメモの（本文, 版）。無ければ `None`。
    async fn notes_for(&self, student: AccountId) -> Option<(String, u32)> {
        use application::matching::CoachStudentNoteRepository;
        let note = self.notes.find(COACH_ID, student).await.unwrap()?;
        Some((note.body().as_str().to_string(), note.revision().get()))
    }
}
