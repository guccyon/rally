//! `GET /students/{student_id}/activity`（admin-web の `getStudentActivity`）の統合テスト。本部には生徒 1 人の表示名・
//! これからの予約・直近の受けたレッスン（最大 20 件）・キャンセルの件数・送った動画の数と返却待ちの数・返信のないまま既定の
//! 時間の過ぎたスレッドの数・その生徒がつけた直近の低い評価の件数と未対応の件数を返すことを OpenAPI のスキーマで検査する。
//! コーチ・生徒は 403、トークンがなければ 401、生徒でない・ない・UUID でない ID は 404。

use std::time::{Duration, SystemTime};

use application::{
    async_lesson::AsyncLessonStudentVideoActivityLookup,
    identity::{
        AccessToken, AccountRepository, GetStudentActivity, InvalidToken, TokenClaims, TokenIssuer,
        TokenVerifier,
    },
    in_memory::{
        InMemoryAccountRepository, InMemoryBookingRepository, InMemoryLessonCompletionRepository,
        InMemoryLessonReviewRepository, InMemoryMessageThreadRepository, InMemorySlotRepository,
        InMemoryVideoRepository, ManualClock,
    },
    lesson::LessonStudentLessonHistoryLookup,
    messaging::MessagingStudentUnansweredMessageThreadCountLookup,
    profile::ProfileCoachDisplayNameLookup,
    review::ReviewStudentLowRatedReviewCountLookup,
    scheduling::{BookingRepository, SchedulingStudentBookingActivityLookup},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use domain::{
    async_lesson::{ReviewComment, Video, VideoId, VideoReviewId},
    catalog::Sport,
    identity::{Account, AccountId, Email, Role},
    lesson::{LessonCompletion, LessonCompletionId, LessonSource},
    live_lesson::SessionId,
    messaging::{MessageBody, MessageContent, MessageId, MessageThread, MessageThreadId},
    profile::DisplayName,
    review::{LessonReview, LessonReviewComment, LessonReviewId, LowRatedReviewHandling, Rating},
    scheduling::{Booking, Slot, SlotId, SlotSeats, SlotStatus},
};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::support;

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

const HEADQUARTERS: &str = "headquarters:1";
const COACH: AccountId = AccountId::from_u128(2);
/// 予約とレッスンのある生徒
const STUDENT: AccountId = AccountId::from_u128(3);
/// 予約もレッスンもない生徒
const NEW_STUDENT: AccountId = AccountId::from_u128(4);
/// アカウントのないコーチ（表示名が引けない）
const GONE_COACH: AccountId = AccountId::from_u128(9);

/// 2026-10-01T00:00:00Z から `hour` 時間後。
fn at(hour: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_790_812_800 + hour * 3600)
}

fn account(id: AccountId, role: Role) -> Account {
    let sports: &[Sport] = match role {
        Role::Headquarters => &[],
        _ => &[Sport::Tennis],
    };
    Account::new(
        id,
        Email::new(format!("user{}@example.com", id.as_u128())).unwrap(),
        DisplayName::new(format!("なまえ{}", id.as_u128())).unwrap(),
        role,
        sports.iter().copied(),
        at(0),
    )
    .unwrap()
}

fn slot(id: u128, coach: AccountId, hour: u64) -> Slot {
    Slot::restore(
        SlotId::from_u128(id),
        coach,
        Sport::Tennis,
        at(hour),
        at(hour + 1),
        SlotStatus::Open,
        SlotSeats::default(),
    )
    .unwrap()
}

/// 生徒の完了したレッスン。ID が偶数なら同期（通話）、奇数なら非同期（動画添削）。
fn lesson(id: u128, coach: AccountId, hour: u64) -> LessonCompletion {
    let source = if id.is_multiple_of(2) {
        LessonSource::Live(SessionId::from_u128(id))
    } else {
        LessonSource::Async(VideoId::from_u128(id))
    };
    LessonCompletion::restore(
        LessonCompletionId::from_u128(id),
        STUDENT,
        coach,
        source,
        at(hour),
        false,
    )
}

/// `student` が `COACH` に `hour` 時に送った動画 `id`。`returned` なら 1 時間後に添削が返っている。
fn video(id: u128, student: AccountId, hour: u64, returned: bool) -> Video {
    Video::restore(
        VideoId::from_u128(id),
        student,
        COACH,
        Sport::Tennis,
        at(hour),
        returned.then(|| {
            (
                VideoReviewId::from_u128(id),
                ReviewComment::new("フォロースルーを大きく").unwrap(),
                at(hour + 1),
            )
        }),
        None,
    )
    .unwrap()
}

/// `student` と `coach` のスレッド `id` を 0 時に開き、生徒が `hour` 時に本文を送ったまま返信がない。
fn waiting_thread(id: u128, student: AccountId, coach: AccountId, hour: u64) -> MessageThread {
    let mut thread =
        MessageThread::open(MessageThreadId::from_u128(id), student, coach, at(0)).unwrap();
    thread
        .send(
            MessageId::from_u128(id),
            student,
            MessageContent::Text(MessageBody::new("本部には見せない本文").unwrap()),
            true,
            at(hour),
        )
        .unwrap();
    thread
}

/// `student` が `coach` に `submitted_at` に点 `rating` で付けた評価 `id`。
fn review(
    id: u128,
    student: AccountId,
    coach: AccountId,
    rating: i64,
    submitted_at: SystemTime,
) -> LessonReview {
    LessonReview::restore(
        LessonReviewId::from_u128(id),
        LessonCompletionId::from_u128(id),
        student,
        coach,
        Rating::new(rating).unwrap(),
        LessonReviewComment::new("本部には見せない評価の本文").unwrap(),
        submitted_at,
    )
}

/// 今は 100 時。生徒 `STUDENT` は 200 時の枠（`COACH`）と 150 時の枠（`GONE_COACH`）をこれから受け、50 時の枠は
/// 始まっていて、300 時の枠はキャンセルした。完了したレッスンは 22 件（1〜22 時）。動画は 3 本送り、1 本は添削が
/// 返っていて 2 本は返却待ち（ほかに別の生徒の返却待ちが 1 本ある）。スレッドは、生徒が 70 時（30 時間前）に送ったまま
/// 返信のないものと 80 時（20 時間前）に送ったまま返信のないもの（ほかに別の生徒の 30 時間前のものが 1 つある）。
/// 評価は、生徒が ★1（`COACH`）と ★2（`GONE_COACH`。本部が対応済み）と ★3 を 30 日の中に、★1 を 30 日より前に付けた
/// （ほかに別の生徒の ★1 が 1 件ある）。
async fn app() -> Router {
    let accounts = InMemoryAccountRepository::default();
    for account in [
        account(AccountId::from_u128(1), Role::Headquarters),
        account(COACH, Role::Coach),
        account(STUDENT, Role::Student),
        account(NEW_STUDENT, Role::Student),
    ] {
        accounts.insert(account).await.unwrap();
    }
    let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([
        slot(20, COACH, 200),
        slot(21, GONE_COACH, 150),
        slot(22, COACH, 50),
        slot(23, COACH, 300),
    ]));
    for slot_id in [20, 21, 22, 23] {
        let booking = bookings
            .reserve(SlotId::from_u128(slot_id), STUDENT, |slot, existing| {
                Booking::reserve(bookings.next_id(), STUDENT, false, slot, existing, at(10))
            })
            .await
            .unwrap();
        if slot_id == 23 {
            bookings
                .update(booking.id(), |booking, slot| {
                    booking
                        .cancel(STUDENT, slot, at(11), true, None)
                        .map(|_| ())
                })
                .await
                .unwrap();
        }
    }
    let completions = InMemoryLessonCompletionRepository::with_completions((1..=22).map(|id| {
        let coach = if id == 22 { GONE_COACH } else { COACH };
        lesson(id, coach, id as u64)
    }));
    let videos = InMemoryVideoRepository::with_videos([
        video(40, STUDENT, 30, true),
        video(41, STUDENT, 40, false),
        video(42, STUDENT, 90, false),
        video(43, AccountId::from_u128(99), 40, false),
    ]);
    let threads = InMemoryMessageThreadRepository::with_threads([
        waiting_thread(60, STUDENT, COACH, 70),
        waiting_thread(61, STUDENT, GONE_COACH, 80),
        waiting_thread(62, AccountId::from_u128(99), COACH, 70),
    ]);
    let reviews = InMemoryLessonReviewRepository::with_reviews([
        review(80, STUDENT, COACH, 1, at(90)),
        review(81, STUDENT, GONE_COACH, 2, at(95)).with_handling(Some(
            LowRatedReviewHandling::new(AccountId::from_u128(1), at(96)),
        )),
        review(82, STUDENT, COACH, 3, at(95)),
        review(
            83,
            STUDENT,
            COACH,
            1,
            at(100) - Duration::from_secs(30 * 24 * 3600 + 1),
        ),
        review(84, AccountId::from_u128(99), COACH, 1, at(90)),
    ]);
    router(accounts, bookings, completions, videos, threads, reviews)
}

fn router(
    accounts: InMemoryAccountRepository,
    bookings: InMemoryBookingRepository,
    completions: InMemoryLessonCompletionRepository,
    videos: InMemoryVideoRepository,
    threads: InMemoryMessageThreadRepository,
    reviews: InMemoryLessonReviewRepository,
) -> Router {
    interface::student_activity_router(
        GetStudentActivity::new(
            accounts.clone(),
            SchedulingStudentBookingActivityLookup::new(bookings),
            LessonStudentLessonHistoryLookup::new(completions),
            AsyncLessonStudentVideoActivityLookup::new(videos),
            MessagingStudentUnansweredMessageThreadCountLookup::new(threads),
            ReviewStudentLowRatedReviewCountLookup::new(reviews),
            ProfileCoachDisplayNameLookup::new(accounts),
            ManualClock::new(at(100)),
        ),
        FakeTokens,
    )
}

/// `GET /students/{student_id}/activity`。レスポンスを admin-web の契約で検査する。
async fn get_activity(
    router: &Router,
    student_id: &str,
    token: Option<&str>,
) -> (StatusCode, Value) {
    let mut request = Request::get(format!("/students/{student_id}/activity"));
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let response = router
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    let body = serde_json::from_slice(&bytes).unwrap();
    support::Contract::load("admin-web").assert_response(
        "get",
        "/students/{student_id}/activity",
        status,
        &body,
    );
    (status, body)
}

fn uuid(id: u128) -> String {
    format!("00000000-0000-0000-0000-{id:012x}")
}

#[tokio::test]
async fn headquarters_sees_upcoming_bookings_recent_lessons_cancelled_count_and_videos() {
    let (status, body) = get_activity(&app().await, &uuid(3), Some(HEADQUARTERS)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["student_id"], uuid(3));
    assert_eq!(body["display_name"], "なまえ3");
    assert_eq!(body["cancelled_booking_count"], 1);
    assert_eq!(body["submitted_video_count"], 3, "返却済みも数える");
    assert_eq!(
        body["pending_video_review_count"], 2,
        "別の生徒の動画は数えない"
    );
    assert_eq!(
        body["unanswered_message_thread_count"], 1,
        "24 時間に満たないスレッド・別の生徒のスレッドは数えない"
    );
    assert_eq!(
        body["low_rated_review_count"], 2,
        "★3・30 日より前・別の生徒の評価は数えない"
    );
    assert_eq!(
        body["unhandled_low_rated_review_count"], 1,
        "対応済みの印のある評価は未対応に数えない"
    );

    let upcoming = body["upcoming_bookings"].as_array().unwrap();
    assert_eq!(
        upcoming
            .iter()
            .map(|b| (
                b["booking"]["slot_id"].as_str().unwrap(),
                b["booking"]["status"].as_str().unwrap(),
                b.get("coach_display_name").and_then(Value::as_str),
            ))
            .collect::<Vec<_>>(),
        [
            (uuid(21).as_str(), "pending", None),
            (uuid(20).as_str(), "pending", Some("なまえ2")),
        ],
        "開始の早い順。始まった予約とキャンセルした予約は載せない。コーチが引けなければ表示名を載せない"
    );

    let lessons = body["recent_lessons"].as_array().unwrap();
    assert_eq!(lessons.len(), 20, "最大 20 件");
    assert_eq!(
        lessons[0],
        json!({
            "lesson_id": uuid(22),
            "coach_id": uuid(9),
            "lesson_type": "live_lesson",
            "completed_at": "2026-10-01T22:00:00Z",
        }),
        "コーチが引けなければ表示名を載せない"
    );
    assert_eq!(
        lessons[1],
        json!({
            "lesson_id": uuid(21),
            "coach_id": uuid(2),
            "coach_display_name": "なまえ2",
            "lesson_type": "async_lesson",
            "completed_at": "2026-10-01T21:00:00Z",
        })
    );
    assert_eq!(
        lessons[19]["lesson_id"],
        uuid(3),
        "完了の新しい順で、古い 2 件は載せない"
    );
    assert!(
        !body.to_string().contains("@example.com"),
        "メールアドレスは載せない: {body}"
    );
    assert!(
        !body.to_string().contains("本部には見せない本文"),
        "メッセージの本文は載せない: {body}"
    );
    assert!(
        !body.to_string().contains("本部には見せない評価の本文"),
        "評価の本文は載せない: {body}"
    );
}

#[tokio::test]
async fn student_without_bookings_or_lessons_is_empty() {
    let (status, body) = get_activity(&app().await, &uuid(4), Some(HEADQUARTERS)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        json!({
            "student_id": uuid(4),
            "display_name": "なまえ4",
            "upcoming_bookings": [],
            "recent_lessons": [],
            "cancelled_booking_count": 0,
            "submitted_video_count": 0,
            "pending_video_review_count": 0,
            "unanswered_message_thread_count": 0,
            "low_rated_review_count": 0,
            "unhandled_low_rated_review_count": 0,
        })
    );
}

#[tokio::test]
async fn non_student_missing_and_malformed_ids_are_404() {
    let router = app().await;
    // 1 は本部、2 はコーチ、5 はないアカウント
    for id in [uuid(1), uuid(2), uuid(5), "not-a-uuid".to_string()] {
        let (status, body) = get_activity(&router, &id, Some(HEADQUARTERS)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{id}: {body}");
        assert_eq!(body["code"], "not_found");
    }
}

#[tokio::test]
async fn coach_and_student_are_403_and_no_token_is_401() {
    let router = app().await;
    for token in ["coach:2", "student:3"] {
        let (status, body) = get_activity(&router, &uuid(3), Some(token)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{token}: {body}");
        assert_eq!(body["code"], "forbidden");
    }

    let (status, body) = get_activity(&router, &uuid(3), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    assert_eq!(body["code"], "unauthorized");
}
