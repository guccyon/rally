//! コーチの生徒のメモ（`GET /coaches/me/student-notes`・`GET`/`PUT`/`DELETE /coaches/me/students/{student_id}/note`）を、
//! 保存先を Postgres にした組み立て（`server::router_with_postgres`）で通す。受け入れの試験（作り手より先に書いた）。
//!
//! - 作る・直す・空で消す・削除、一覧の note=with/without と excerpt、詳細の next_lesson/previous_lesson
//! - 「自分の生徒」は、キャンセル済み・確定待ちの予約だけの生徒・動画だけの生徒も含む。ほかのコーチの生徒・いない生徒は 404
//! - 生徒・本部のトークンは 4 操作とも 403、トークンなしは 401
//! - 古い expected_revision の保存・削除は 409 `note_revision_conflict` で変わらない。同じ版の保存を並べた 2 つは 200 と 409 が 1 つずつ
//! - 2000 文字は保存でき、2001 文字は 422
//!
//! 契約の形の細かい検査は interface の `tests/it/coach_student_notes.rs`。
//! 試験の入力は、この中に書いた固定のデータと、試験ごとの空の DB に作るものだけ（リポジトリの外の設定に頼らない）。
//!
//! Postgres が要るので既定では走らない（`#[ignore]`）。`DATABASE_URL` を設定して
//! `cargo test -p server --test it coach_student_notes:: -- --include-ignored` で走らせる。

use std::time::{Duration, SystemTime};

use application::{
    async_lesson::VideoRepository,
    clock::SystemClock,
    identity::{
        RegisterAccount, RegisterAccountCommand, TokenClaims, TokenIssuer, account_id_uuid,
    },
    in_memory::RecordingAnalyticsSink,
    scheduling::{BookingRepository, SlotRepository, booking_id_uuid},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use domain::{
    async_lesson::Video,
    catalog::Sport,
    identity::{AccountId, Role},
    scheduling::{Booking, Slot, SlotCapacity},
};
use infra::{
    MockTokenService, PgAccountRepository, PgBookingRepository, PgSlotRepository, PgVideoRepository,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use tower::ServiceExt;

const DAY: Duration = Duration::from_secs(86_400);

/// 今（サーバーは `SystemClock`）から `days` 日あとの、秒に丸めた時刻。
fn in_days(days: i64) -> SystemTime {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let at = if days >= 0 {
        now + days as u64 * DAY.as_secs()
    } else {
        now - days.unsigned_abs() * DAY.as_secs()
    };
    SystemTime::UNIX_EPOCH + Duration::from_secs(at)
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
    let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    // ルートが無いときの 404 は本文が空。パースで落とさず、各 assert の status の検査で落とす
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn note_path(student: AccountId) -> String {
    format!(
        "/coaches/me/students/{}/note",
        account_id_uuid::format(student)
    )
}

async fn list(router: &Router, query: &str, token: &str) -> (StatusCode, Value) {
    call(
        router,
        Method::GET,
        &format!("/coaches/me/student-notes{query}"),
        Some(token),
        None,
    )
    .await
}

async fn get(router: &Router, student: AccountId, token: &str) -> (StatusCode, Value) {
    call(router, Method::GET, &note_path(student), Some(token), None).await
}

async fn save(
    router: &Router,
    student: AccountId,
    token: &str,
    body: &str,
    expected: Option<u32>,
) -> (StatusCode, Value) {
    call(
        router,
        Method::PUT,
        &note_path(student),
        Some(token),
        Some(json!({ "body": body, "expected_revision": expected })),
    )
    .await
}

async fn delete(
    router: &Router,
    student: AccountId,
    token: &str,
    expected: u32,
) -> (StatusCode, Value) {
    call(
        router,
        Method::DELETE,
        &format!("{}?expected_revision={expected}", note_path(student)),
        Some(token),
        None,
    )
    .await
}

/// アカウントを登録して ID とトークンを返す（表示名はメールの `@` の前）。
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

/// コーチの枠（今から `from_days` 日あとの 1 時間）。
async fn open_slot(pool: &PgPool, coach: AccountId, from_days: i64) -> Slot {
    let slots = PgSlotRepository::new(pool.clone());
    let start = in_days(from_days);
    let slot = Slot::publish(
        slots.next_id(),
        coach,
        Sport::Tennis,
        start,
        start + Duration::from_secs(3600),
        SlotCapacity::new(1).unwrap(),
    )
    .unwrap();
    slots
        .add_to_calendar(slot.clone(), |calendar, slot| calendar.publish(slot))
        .await
        .unwrap();
    slot
}

/// `student` が `slot` を予約しただけ（確定していない）の予約。
async fn pending_booking(pool: &PgPool, student: AccountId, slot: &Slot) -> Booking {
    let bookings = PgBookingRepository::new(pool.clone());
    let id = bookings.next_id();
    let before = slot.starts_at() - DAY;
    bookings
        .reserve(slot.id(), student, |slot, existing| {
            Booking::reserve(id, student, false, slot, existing, before)
        })
        .await
        .unwrap()
}

async fn confirmed_booking(pool: &PgPool, student: AccountId, slot: &Slot) -> Booking {
    let booking = pending_booking(pool, student, slot).await;
    let before = slot.starts_at() - DAY;
    PgBookingRepository::new(pool.clone())
        .update(booking.id(), |booking, slot| {
            booking.confirm(student, slot, before)
        })
        .await
        .unwrap()
}

async fn cancelled_booking(pool: &PgPool, student: AccountId, slot: &Slot) {
    let booking = pending_booking(pool, student, slot).await;
    let before = slot.starts_at() - DAY;
    PgBookingRepository::new(pool.clone())
        .update(booking.id(), |booking, slot| {
            booking
                .cancel(student, slot, before, true, None)
                .map(|_| ())
        })
        .await
        .unwrap();
}

async fn send_video(pool: &PgPool, student: AccountId, coach: AccountId, days_ago: i64) {
    let videos = PgVideoRepository::new(pool.clone());
    videos
        .insert(Video::submit(
            videos.next_video_id(),
            student,
            coach,
            Sport::Tennis,
            in_days(-days_ago),
        ))
        .await
        .unwrap();
}

fn router(pool: PgPool) -> Router {
    server::router_with_postgres(pool, SystemClock, RecordingAnalyticsSink::default())
}

fn rfc3339(value: &Value) -> SystemTime {
    SystemTime::from(OffsetDateTime::parse(value.as_str().unwrap(), &Rfc3339).unwrap())
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn the_coach_creates_updates_deletes_and_lists_notes_in_postgres(pool: PgPool) {
    let (coach, token) = register(&pool, "coach@example.com", Role::Coach).await;
    let (sakura, _) = register(&pool, "sakura@example.com", Role::Student).await;
    let (taro, _) = register(&pool, "taro@example.com", Role::Student).await;
    // さくら: 前回（2 日前）と次（2 日後・5 日後）。接点が最も新しい。たろう: 7 日前に 1 回
    let previous = open_slot(&pool, coach, -2).await;
    let next = open_slot(&pool, coach, 2).await;
    let later = open_slot(&pool, coach, 5).await;
    let previous_booking = confirmed_booking(&pool, sakura, &previous).await;
    let next_booking = confirmed_booking(&pool, sakura, &next).await;
    confirmed_booking(&pool, sakura, &later).await;
    let old = open_slot(&pool, coach, -7).await;
    confirmed_booking(&pool, taro, &old).await;
    let router = router(pool);

    // 最初は誰もメモが無い。直近の接点の新しい順
    let (status, body) = list(&router, "", &token).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        json!({ "students": [
            { "student_id": account_id_uuid::format(sakura), "student_display_name": "sakura" },
            { "student_id": account_id_uuid::format(taro), "student_display_name": "taro" },
        ]})
    );

    // 空の本文で版なしの保存は何もしない
    let (status, body) = save(&router, sakura, &token, " \n", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["note"], Value::Null);

    // 作る（版 1）。次・前回のレッスンはキャンセル済みでない最も近いもの
    let (status, body) = save(
        &router,
        sakura,
        &token,
        "  \n前回: トスが低い\n二行目",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["note"]["revision"], 1);
    assert_eq!(
        body["note"]["body"], "  \n前回: トスが低い\n二行目",
        "書いたとおり"
    );
    assert_eq!(
        body["next_lesson"]["booking_id"],
        booking_id_uuid::format(next_booking.id())
    );
    assert_eq!(rfc3339(&body["next_lesson"]["starts_at"]), next.starts_at());
    assert_eq!(
        body["previous_lesson"]["booking_id"],
        booking_id_uuid::format(previous_booking.id())
    );

    // 読める。一覧にはメモの冒頭が載り、note=with/without で絞れる
    let (status, body) = get(&router, sakura, &token).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["note"]["revision"], 1);
    // 作成の応答の時刻は時計のまま（ナノ秒）で、保存した値は Postgres の精度（マイクロ秒）。直した後と比べるのは読み直した値
    let created_at = body["note"]["created_at"].clone();
    let (_, body) = list(&router, "?note=with", &token).await;
    assert_eq!(body["students"].as_array().unwrap().len(), 1, "{body}");
    assert_eq!(
        body["students"][0]["student_id"],
        account_id_uuid::format(sakura)
    );
    assert_eq!(body["students"][0]["note"]["excerpt"], "前回: トスが低い");
    let (_, body) = list(&router, "?note=without", &token).await;
    assert_eq!(body["students"].as_array().unwrap().len(), 1, "{body}");
    assert_eq!(
        body["students"][0]["student_id"],
        account_id_uuid::format(taro)
    );

    // 直す（版 2。created_at はそのまま）
    let (status, body) = save(&router, sakura, &token, "直した", Some(1)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["note"]["revision"], 2);
    assert_eq!(body["note"]["body"], "直した");
    assert_eq!(body["note"]["created_at"], created_at);

    // 空で消す → もう一度作る（版は 1 から） → 削除。何度消しても 200
    let (status, body) = save(&router, sakura, &token, "", Some(2)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["note"], Value::Null);
    let (_, body) = get(&router, sakura, &token).await;
    assert_eq!(body["note"], Value::Null);
    let (_, body) = save(&router, sakura, &token, "また書く", None).await;
    assert_eq!(body["note"]["revision"], 1, "{body}");
    let (status, body) = delete(&router, sakura, &token, 1).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["note"], Value::Null);
    let (status, body) = delete(&router, sakura, &token, 1).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["note"], Value::Null);
    let (_, body) = list(&router, "?note=with", &token).await;
    assert_eq!(body["students"], json!([]));
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn cancelled_pending_and_video_only_students_are_my_students_and_cancelled_lessons_are_not_shown(
    pool: PgPool,
) {
    let (coach, token) = register(&pool, "coach@example.com", Role::Coach).await;
    let (cancelled, _) = register(&pool, "cancelled@example.com", Role::Student).await;
    let (pending, _) = register(&pool, "pending@example.com", Role::Student).await;
    let (video_only, _) = register(&pool, "video@example.com", Role::Student).await;
    cancelled_booking(&pool, cancelled, &open_slot(&pool, coach, 3).await).await;
    pending_booking(&pool, pending, &open_slot(&pool, coach, 4).await).await;
    send_video(&pool, video_only, coach, 1).await;
    let router = router(pool);

    for (student, name) in [
        (cancelled, "cancelled"),
        (pending, "pending"),
        (video_only, "video"),
    ] {
        let (status, body) = get(&router, student, &token).await;
        assert_eq!(status, StatusCode::OK, "{name}: {body}");
        assert_eq!(body["note"], Value::Null);
        let (status, body) = save(&router, student, &token, &format!("{name}のメモ"), None).await;
        assert_eq!(status, StatusCode::OK, "{name}: {body}");
        assert_eq!(body["note"]["revision"], 1);
    }
    // キャンセル済みの予約は次のレッスンに出ない。確定待ちは出る。動画だけの生徒にレッスンは無い
    let (_, body) = get(&router, cancelled, &token).await;
    assert!(body.get("next_lesson").is_none(), "{body}");
    let (_, body) = get(&router, pending, &token).await;
    assert!(body.get("next_lesson").is_some(), "{body}");
    let (_, body) = get(&router, video_only, &token).await;
    assert!(body.get("next_lesson").is_none() && body.get("previous_lesson").is_none());

    // 3 人とも一覧に出る
    let (_, body) = list(&router, "?note=with", &token).await;
    assert_eq!(body["students"].as_array().unwrap().len(), 3, "{body}");
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn roles_and_ownership_are_enforced_in_postgres(pool: PgPool) {
    let (coach, coach_token) = register(&pool, "coach@example.com", Role::Coach).await;
    let (_, other_token) = register(&pool, "other@example.com", Role::Coach).await;
    let (student, student_token) = register(&pool, "student@example.com", Role::Student).await;
    let (_, hq_token) = register(&pool, "hq@example.com", Role::Headquarters).await;
    let (stranger, _) = register(&pool, "stranger@example.com", Role::Student).await;
    confirmed_booking(&pool, student, &open_slot(&pool, coach, 1).await).await;
    let router = router(pool);
    let (status, body) = save(&router, student, &coach_token, "秘密のメモ", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // 生徒・本部は 4 操作とも 403
    for token in [&student_token, &hq_token] {
        let (s, b) = list(&router, "", token).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "list: {b}");
        let (s, b) = get(&router, student, token).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "get: {b}");
        let (s, b) = save(&router, student, token, "横取り", Some(1)).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "save: {b}");
        let (s, b) = delete(&router, student, token, 1).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "delete: {b}");
        assert_eq!(b["code"], "forbidden");
    }
    let (s, b) = call(
        &router,
        Method::GET,
        "/coaches/me/student-notes",
        None,
        None,
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "{b}");

    // ほかのコーチ・自分の生徒でない・いない生徒・UUID でない → 404 で本文なし
    let unknown = AccountId::from_u128(0xdead_beef);
    let mut attempts = vec![
        (
            get(&router, student, &other_token).await,
            "他のコーチの get",
        ),
        (
            save(&router, student, &other_token, "のっとり", Some(1)).await,
            "他のコーチの save",
        ),
        (
            delete(&router, student, &other_token, 1).await,
            "他のコーチの delete",
        ),
        (
            get(&router, stranger, &coach_token).await,
            "自分の生徒でない get",
        ),
        (
            save(&router, stranger, &coach_token, "x", None).await,
            "自分の生徒でない save",
        ),
        (
            delete(&router, stranger, &coach_token, 1).await,
            "自分の生徒でない delete",
        ),
        (get(&router, unknown, &coach_token).await, "いない生徒 get"),
        (
            save(&router, unknown, &coach_token, "x", None).await,
            "いない生徒 save",
        ),
        (
            delete(&router, unknown, &coach_token, 1).await,
            "いない生徒 delete",
        ),
    ];
    attempts.push((
        call(
            &router,
            Method::GET,
            "/coaches/me/students/not-a-uuid/note",
            Some(&coach_token),
            None,
        )
        .await,
        "UUID でない get",
    ));
    attempts.push((
        call(
            &router,
            Method::PUT,
            "/coaches/me/students/not-a-uuid/note",
            Some(&coach_token),
            Some(json!({ "body": "x", "expected_revision": null })),
        )
        .await,
        "UUID でない put",
    ));
    attempts.push((
        call(
            &router,
            Method::DELETE,
            "/coaches/me/students/not-a-uuid/note?expected_revision=1",
            Some(&coach_token),
            None,
        )
        .await,
        "UUID でない delete",
    ));
    for ((status, body), what) in attempts {
        assert_eq!(status, StatusCode::NOT_FOUND, "{what}: {body}");
        assert_eq!(body["code"], "not_found", "{what}");
        assert!(!body.to_string().contains("秘密のメモ"), "{what}: {body}");
    }

    // 何も変わっていない。ほかのコーチの一覧に 42 のメモは出ない
    let (_, body) = get(&router, student, &coach_token).await;
    assert_eq!(body["note"]["body"], "秘密のメモ");
    assert_eq!(body["note"]["revision"], 1);
    let (_, body) = list(&router, "", &other_token).await;
    assert_eq!(body, json!({ "students": [] }));
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn stale_revisions_are_409_and_two_concurrent_saves_end_200_and_409(pool: PgPool) {
    let (coach, token) = register(&pool, "coach@example.com", Role::Coach).await;
    let (student, _) = register(&pool, "student@example.com", Role::Student).await;
    confirmed_booking(&pool, student, &open_slot(&pool, coach, 1).await).await;
    let router = router(pool);
    let (_, body) = save(&router, student, &token, "最初", None).await;
    assert_eq!(body["note"]["revision"], 1);
    let (_, body) = save(&router, student, &token, "二回目", Some(1)).await;
    assert_eq!(body["note"]["revision"], 2);

    // 古い版・版なし（メモがあるとき）の保存と、古い版の削除は 409 で変わらない
    for expected in [Some(1), None] {
        let (s, b) = save(&router, student, &token, "古い画面", expected).await;
        assert_eq!(s, StatusCode::CONFLICT, "{expected:?}: {b}");
        assert_eq!(b["code"], "note_revision_conflict");
    }
    let (s, b) = delete(&router, student, &token, 1).await;
    assert_eq!(s, StatusCode::CONFLICT, "{b}");
    assert_eq!(b["code"], "note_revision_conflict");
    let (_, body) = get(&router, student, &token).await;
    assert_eq!(body["note"]["body"], "二回目");
    assert_eq!(body["note"]["revision"], 2);

    // 同じ expected_revision の保存を同時に 2 つ。ちょうど 1 つが 200、もう 1 つが 409
    let (a, b) = tokio::join!(
        save(&router, student, &token, "画面 A", Some(2)),
        save(&router, student, &token, "画面 B", Some(2)),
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
    assert_eq!(loser.1["code"], "note_revision_conflict");
    assert_eq!(winner.1["note"]["revision"], 3);
    // 残るのは勝った側の本文だけ（版は 1 つしか進まない）
    let (_, body) = get(&router, student, &token).await;
    assert_eq!(body["note"]["revision"], 3, "{body}");
    assert_eq!(body["note"]["body"], winner.1["note"]["body"]);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn note_length_2000_saves_and_2001_is_422_and_the_note_survives(pool: PgPool) {
    let (coach, token) = register(&pool, "coach@example.com", Role::Coach).await;
    let (student, _) = register(&pool, "student@example.com", Role::Student).await;
    confirmed_booking(&pool, student, &open_slot(&pool, coach, 1).await).await;
    let router = router(pool);

    let (s, b) = save(&router, student, &token, &"あ".repeat(2001), None).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(b["code"], "validation_failed");
    let (_, body) = get(&router, student, &token).await;
    assert_eq!(body["note"], Value::Null, "保存されない");

    // 2000 文字（コードポイント）は保存でき、そのまま読める
    let text = "あ".repeat(2000);
    let (s, b) = save(&router, student, &token, &text, None).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let (_, body) = get(&router, student, &token).await;
    assert_eq!(body["note"]["body"], text);

    // 2001 文字への直しは 422 で、2000 文字のメモは残る
    let (s, b) = save(&router, student, &token, &"い".repeat(2001), Some(1)).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    let (_, body) = get(&router, student, &token).await;
    assert_eq!(body["note"]["body"], text);
    assert_eq!(body["note"]["revision"], 1);

    // 形の違う入力（expected_revision の欠け・note の値違い・削除の版の欠け）も 422
    let (s, _) = call(
        &router,
        Method::PUT,
        &note_path(student),
        Some(&token),
        Some(json!({ "body": "x" })),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let (s, _) = list(&router, "?note=all", &token).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let (s, _) = call(
        &router,
        Method::DELETE,
        &note_path(student),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
}
