//! `/bookings` の統合テスト。student-app の `POST /bookings`（`createBooking`）と
//! `POST /bookings/{booking_id}/confirm`（`confirmBooking`）・`POST /bookings/{booking_id}/cancel`（`cancelBooking`）の
//! レスポンスの形を OpenAPI のスキーマで検査し、二重予約の拒否・体験予約の 1 回限り・確定でスロットが埋まること・
//! キャンセルでスロットが空くこととキャンセル規定の判定（`consumes_quota`）・発火するイベントを確かめる。
//! `GET /bookings/me`（`listMyBookings`）は本人の予約だけをスロットの開始時刻の新しい順に返すことと、生徒以外は 403 を確かめる。
//! 各予約には今キャンセルしたら枠を使うか（`cancel_consumes_quota`）と境目（`free_cancel_until`）を載せ、境目の前後・キャンセル済み・
//! 月額の受講権のない生徒の体験予約で値が変わることを確かめる。
//! `GET /coaches/me/bookings`（admin-web の `listMyCoachBookings`）はコーチ本人の枠への予約だけをスロットの開始時刻の古い順に、
//! 生徒の表示名を添えて返すことと、コーチ以外は 403 を確かめる。任意の `from`・`to`（枠の開始の日付。日本時間）を付ければ
//! `listBookings` と同じ規則（省いた日付の決め方・422 の条件）で期間に絞り、付けなければ今までどおり絞らないことを確かめる。
//! 通話中のセッションが結び付いた予約（グループの枠では結び付いた予約のどれも）にだけ `live_lesson_session` を載せ、本部が
//! 終わらせたセッションの予約とセッションのない予約には載せないことを確かめる。
//! `GET /coaches/me/slots`（admin-web の `listMyCoachSlots`）はコーチ本人の枠だけを、終わった枠・閉じた枠も含めて開始時刻の古い順に、
//! 有効な予約が入っているかと、結びついたレッスンメニュー（なければ null）を添えて返すことと、コーチ以外は 403 を確かめる。
//! 任意の `from`・`to`（枠の開始の日付。日本時間）で絞れ、省いたときの決め方と 422 の条件が `listBookings` と同じことを確かめる。
//! 予約の一覧（`listMyBookings`・`listMyCoachBookings`）の枠には `lesson_menu` を載せない。予約には予約した時点のレッスンメニュー
//! `lesson_menu`（なければ null）を載せ、予約した後にメニューを直しても変わらないことを確かめる。

use std::time::{Duration, SystemTime};

use application::{
    analytics::AnalyticsEvent,
    async_lesson::{GetVideoReview, ReturnVideoReview, SubmitVideo},
    domain_event::DomainEvent,
    entitlement::{
        EntitlementQuotaGate, EntitlementReviewGate, EntitlementTrialUsageLookup,
        EntitlementVideoReviewGate, GetEntitlement, StartSubscription,
    },
    identity::{
        AccessToken, InvalidToken, RegisterAccount, TokenClaims, TokenIssuer, TokenVerifier,
        account_id_uuid,
    },
    in_memory::{
        FixedAiFeedbackGenerator, FixedClock, FixedVideoCallProvider, FixedVideoStorage,
        InMemoryAccountRepository, InMemoryBookingRepository, InMemoryEntitlementRepository,
        InMemoryLessonCompletionRepository, InMemoryLiveLessonSessionRepository,
        InMemorySlotRepository, InMemoryVideoRepository, RecordingAnalyticsSink,
        RecordingDomainEventPublisher,
    },
    lesson::RecordLessonCompletion,
    live_lesson::{EndLiveLessonSession, StartLiveLessonSession},
    scheduling::{
        CancelBooking, CoachAcceptanceRepository, ConfirmBooking, CreateBooking, GetSlotSupply,
        ListCoachBookings, ListMyBookings, PublishSlot, SchedulingBookingLookup, SearchSlots,
        booking_id_uuid, slot_id_uuid,
    },
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use domain::{
    catalog::Sport,
    entitlement::{
        Entitlement, EntitlementId, LiveLessonQuota, SubscriptionId, SubscriptionPlan, YearMonth,
    },
    identity::{AccountId, Role},
    scheduling::{BookingId, Slot, SlotId, SlotStatus},
};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::support;

/// 受付を止める・再開する本部のアカウント。
const HEADQUARTERS_ID: AccountId = AccountId::from_u128(900);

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

const STUDENT: &str = "student:1";
const OTHER_STUDENT: &str = "student:2";
const COACH: AccountId = AccountId::from_u128(9);

fn account_id(token: &str) -> AccountId {
    AccountId::from_u128(token.split_once(':').unwrap().1.parse().unwrap())
}

/// 2026-11-01 の `hour` 時（UTC）。
fn nov1(hour: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_793_491_200 + hour * 3600)
}

/// スロット `id` は 2026-11-01 の `id` 時から 1 時間。
fn slot(id: u128, status: SlotStatus) -> Slot {
    let hour = id as u64;
    Slot::restore(
        SlotId::from_u128(id),
        COACH,
        Sport::Tennis,
        nov1(hour),
        nov1(hour + 1),
        status,
        domain::scheduling::SlotSeats::default(),
    )
    .unwrap()
}

fn slot_id(id: u128) -> String {
    slot_id_uuid::format(SlotId::from_u128(id))
}

struct App {
    router: Router,
    slots: InMemorySlotRepository,
    /// 予約の保存先（コーチの予約の一覧の通話中のセッションの準備に、開始時刻を過ぎた枠の予約を直に入れる）
    bookings: InMemoryBookingRepository,
    /// コーチの予約の一覧が読む通話セッションの保存先
    sessions: InMemoryLiveLessonSessionRepository,
    /// 枠に結びついたレッスンメニューを引く保存先
    lesson_menus: application::in_memory::InMemoryLessonMenuRepository,
    accounts: InMemoryAccountRepository,
    /// 完了記録の保存先（体験予約の判定と予約の一覧の `trial_available` が読む）
    completions: InMemoryLessonCompletionRepository,
    analytics: RecordingAnalyticsSink,
    events: RecordingDomainEventPublisher,
}

/// スロット 10・11・12 は公開中、13 は閉じている。
fn app() -> App {
    app_with([])
}

/// [`app`] のスロットに `extra` を足す。
fn app_with(extra: impl IntoIterator<Item = Slot>) -> App {
    app_with_entitlements(extra, InMemoryEntitlementRepository::default())
}

/// [`app_with`] の生徒 `STUDENT` を月額契約（standard）の生徒にする（体験を使った後も通常の予約を何件でも作れる）。
fn app_with_monthly(extra: impl IntoIterator<Item = Slot>) -> App {
    app_with_entitlements(
        extra,
        InMemoryEntitlementRepository::with_entitlements([monthly_entitlement()]),
    )
}

/// 生徒 `STUDENT` が月額契約（standard）を始める（`POST /subscriptions`）。体験予約を取った後に通常の予約を足す試験で使う
/// （月額契約の生徒は体験予約できず（#1653）、月額契約の前の生徒は体験を使った後に通常の予約をできない（#1656））。
async fn start_monthly(app: &App) {
    let body = json!({ "sport": "tennis", "plan": "standard", "payment_method_token": "tok_mock" });
    let request = Request::post("/subscriptions")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, format!("Bearer {STUDENT}"));
    let (status, body) = send(
        &app.router,
        request.body(Body::from(body.to_string())).unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

/// [`app_with`] の受講権の保存先を `entitlements` にする。
fn app_with_entitlements(
    extra: impl IntoIterator<Item = Slot>,
    entitlements: InMemoryEntitlementRepository,
) -> App {
    let analytics = RecordingAnalyticsSink::default();
    let events = RecordingDomainEventPublisher::default();
    let clock = FixedClock(SystemTime::UNIX_EPOCH + NOW);
    let slots = InMemorySlotRepository::with_slots(
        [
            slot(10, SlotStatus::Open),
            slot(11, SlotStatus::Open),
            slot(12, SlotStatus::Open),
            slot(13, SlotStatus::Closed),
        ]
        .into_iter()
        .chain(extra),
    );
    let bookings = InMemoryBookingRepository::new(slots.clone());
    let accounts = InMemoryAccountRepository::default();
    let lesson_menus = application::in_memory::InMemoryLessonMenuRepository::default();
    let completions = InMemoryLessonCompletionRepository::default();
    let videos = InMemoryVideoRepository::default();
    let trial_usage =
        EntitlementTrialUsageLookup::new(entitlements.clone(), completions.clone(), videos.clone());
    let sessions = InMemoryLiveLessonSessionRepository::default();
    let router = interface::router_with(
        RegisterAccount::new(
            InMemoryAccountRepository::default(),
            analytics.clone(),
            clock,
        ),
        application::identity::GetAccount::new(InMemoryAccountRepository::default()),
        application::profile::GetCoachBio::new(InMemoryAccountRepository::default()),
        application::profile::UpdateCoachProfile::new(InMemoryAccountRepository::default()),
        PublishSlot::new(
            slots.clone(),
            application::catalog::CatalogLessonMenuLookup::new(lesson_menus.clone()),
            analytics.clone(),
            clock,
        ),
        SearchSlots::new(
            slots.clone(),
            application::catalog::CatalogLessonMenuLookup::new(lesson_menus.clone()),
            application::profile::ProfileCoachIntroductionLookup::new(
                InMemoryAccountRepository::default(),
            ),
            clock,
        ),
        CreateBooking::new(
            bookings.clone(),
            application::catalog::CatalogLessonMenuLookup::new(lesson_menus.clone()),
            trial_usage.clone(),
            EntitlementQuotaGate::new(entitlements.clone()),
            analytics.clone(),
            clock,
        ),
        ConfirmBooking::new(
            bookings.clone(),
            EntitlementQuotaGate::new(entitlements.clone()),
            analytics.clone(),
            events.clone(),
            clock,
        ),
        CancelBooking::new(
            bookings.clone(),
            EntitlementQuotaGate::new(entitlements.clone()),
            analytics.clone(),
            events.clone(),
            clock,
        ),
        application::scheduling::DescribeBooking::new(
            bookings.clone(),
            application::profile::ProfileCoachDisplayNameLookup::new(accounts.clone()),
        ),
        GetSlotSupply::new(
            InMemoryBookingRepository::new(InMemorySlotRepository::default()),
            application::profile::ProfileCoachAccountLookup::new(
                application::in_memory::InMemoryAccountRepository::default(),
            ),
            clock,
        ),
        ListMyBookings::new(
            bookings.clone(),
            application::profile::ProfileCoachIntroductionLookup::new(accounts.clone()),
            EntitlementQuotaGate::new(entitlements.clone()),
            trial_usage.clone(),
            clock,
        ),
        ListCoachBookings::new(
            bookings.clone(),
            sessions.clone(),
            application::profile::ProfileStudentDisplayNameLookup::new(accounts.clone()),
            clock,
        ),
        application::scheduling::ListCoachSlots::new(
            slots.clone(),
            application::catalog::CatalogLessonMenuLookup::new(lesson_menus.clone()),
            bookings.clone(),
            clock,
        ),
        StartSubscription::new(
            entitlements.clone(),
            analytics.clone(),
            events.clone(),
            clock,
        ),
        GetEntitlement::new(entitlements.clone(), clock),
        StartLiveLessonSession::new(
            InMemoryLiveLessonSessionRepository::default(),
            SchedulingBookingLookup::new(InMemoryBookingRepository::new(
                InMemorySlotRepository::default(),
            )),
            FixedVideoCallProvider::default(),
            RecordingAnalyticsSink::default(),
            clock,
        ),
        EndLiveLessonSession::new(
            InMemoryLiveLessonSessionRepository::default(),
            FixedVideoCallProvider::default(),
            RecordingAnalyticsSink::default(),
            clock,
        ),
        SubmitVideo::new(
            videos,
            application::catalog::CatalogLessonMenuLookup::new(
                application::in_memory::InMemoryLessonMenuRepository::default(),
            ),
            FixedVideoStorage,
            FixedAiFeedbackGenerator,
            EntitlementVideoReviewGate::new(
                trial_usage,
                CancelBooking::new(
                    bookings.clone(),
                    EntitlementQuotaGate::new(entitlements.clone()),
                    analytics.clone(),
                    events.clone(),
                    clock,
                ),
            ),
            RecordingAnalyticsSink::default(),
            RecordingDomainEventPublisher::default(),
            clock,
        ),
        GetVideoReview::new(InMemoryVideoRepository::default()),
        ReturnVideoReview::new(
            InMemoryVideoRepository::default(),
            EntitlementReviewGate,
            RecordingAnalyticsSink::default(),
            events.clone(),
            clock,
        ),
        application::async_lesson::ListCoachVideos::new(
            InMemoryVideoRepository::default(),
            application::profile::ProfileStudentDisplayNameLookup::new(
                InMemoryAccountRepository::default(),
            ),
        ),
        RecordLessonCompletion::new(
            InMemoryLiveLessonSessionRepository::default(),
            InMemoryVideoRepository::default(),
            completions.clone(),
            RecordingAnalyticsSink::default(),
            RecordingDomainEventPublisher::default(),
            clock,
        ),
        application::messaging::ListMessageThreads::new(
            application::in_memory::InMemoryMessageThreadRepository::default(),
            application::profile::ProfileStudentDisplayNameLookup::new(
                application::in_memory::InMemoryAccountRepository::default(),
            ),
            application::profile::ProfileCoachDisplayNameLookup::new(
                application::in_memory::InMemoryAccountRepository::default(),
            ),
        ),
        application::messaging::ListMessages::new(
            application::in_memory::InMemoryMessageThreadRepository::default(),
        ),
        application::messaging::SendMessage::new(
            application::in_memory::InMemoryMessageThreadRepository::default(),
            application::entitlement::EntitlementChatGate::new(
                application::in_memory::InMemoryEntitlementRepository::default(),
            ),
            RecordingAnalyticsSink::default(),
            events.clone(),
            clock,
        ),
        application::messaging::MarkMessageThreadRead::new(
            application::in_memory::InMemoryMessageThreadRepository::default(),
            clock,
        ),
        application::review::SubmitLessonReview::new(
            application::lesson::LessonCompletionLookup::new(
                application::in_memory::InMemoryLessonCompletionRepository::default(),
            ),
            application::in_memory::InMemoryLessonReviewRepository::default(),
            RecordingAnalyticsSink::default(),
            clock,
        ),
        application::review::GetCoachReviewSummary::new(
            application::in_memory::InMemoryLessonReviewRepository::default(),
        ),
        application::review::ListCoachReviews::new(
            application::in_memory::InMemoryLessonReviewRepository::default(),
            application::lesson::LessonCompletionMenuLookup::new(
                application::in_memory::InMemoryLessonCompletionRepository::default(),
                application::in_memory::InMemoryLiveLessonSessionRepository::default(),
                application::scheduling::SchedulingBookingLookup::new(
                    application::in_memory::InMemoryBookingRepository::new(
                        application::in_memory::InMemorySlotRepository::default(),
                    ),
                ),
                application::in_memory::InMemoryVideoRepository::default(),
            ),
        ),
        application::notification::GetNotificationSettings::new(
            application::in_memory::InMemoryNotificationSettingsRepository::default(),
        ),
        application::notification::UpdateNotificationSettings::new(
            application::in_memory::InMemoryNotificationSettingsRepository::default(),
        ),
        FakeTokens,
    );
    App {
        router,
        slots,
        bookings,
        sessions,
        lesson_menus,
        accounts,
        completions,
        analytics,
        events,
    }
}

async fn send(router: &Router, request: Request<Body>) -> (StatusCode, Value) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn post_bookings(router: &Router, token: Option<&str>, body: Value) -> (StatusCode, Value) {
    let mut request = Request::post("/bookings").header(header::CONTENT_TYPE, "application/json");
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    send(router, request.body(Body::from(body.to_string())).unwrap()).await
}

async fn post_confirm(
    router: &Router,
    token: Option<&str>,
    booking_id: &str,
) -> (StatusCode, Value) {
    let mut request = Request::post(format!("/bookings/{booking_id}/confirm"));
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    send(router, request.body(Body::empty()).unwrap()).await
}

fn booking(slot: u128, is_trial: bool) -> Value {
    json!({ "slot_id": slot_id(slot), "is_trial": is_trial })
}

/// 生徒 `token` がスロット `slot` を予約し、booking_id を返す。
async fn create(router: &Router, token: &str, slot: u128, is_trial: bool) -> String {
    let (status, body) = post_bookings(router, Some(token), booking(slot, is_trial)).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["booking_id"].as_str().unwrap().to_string()
}

fn assert_create_contract(status: StatusCode, body: &Value) {
    support::Contract::load("student-app").assert_response("post", "/bookings", status, body);
}

fn assert_confirm_contract(status: StatusCode, body: &Value) {
    support::Contract::load("student-app").assert_response(
        "post",
        "/bookings/{booking_id}/confirm",
        status,
        body,
    );
}

fn slot_status(app: &App, id: u128) -> SlotStatus {
    app.slots
        .all()
        .into_iter()
        .find(|s| s.id() == SlotId::from_u128(id))
        .unwrap()
        .status()
}

// --- POST /bookings ---

#[tokio::test]
async fn student_creates_a_trial_booking_with_the_contract_shape() {
    let app = app();

    let (status, body) = post_bookings(&app.router, Some(STUDENT), booking(10, true)).await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_create_contract(status, &body);
    assert_eq!(body["slot_id"], slot_id(10));
    assert_eq!(
        body["student_id"],
        account_id_uuid::format(account_id(STUDENT)),
        "予約する生徒はトークンのアカウント"
    );
    assert_eq!(body["coach_id"], account_id_uuid::format(COACH));
    assert_eq!(body["is_trial"], true);
    assert_eq!(body["status"], "pending");
    assert_eq!(body["starts_at"], "2026-11-01T10:00:00Z");
    assert_eq!(body["created_at"], "2026-10-26T00:00:00Z");
    assert_eq!(body["confirmed_at"], Value::Null);
    assert_eq!(
        body["ends_at"], "2026-11-01T11:00:00Z",
        "スロットの終了時刻"
    );
    assert_eq!(body["sport"], "tennis", "スロットのスポーツ");
    assert!(
        body.get("coach_display_name").is_none(),
        "コーチのアカウントが引けなければ coach_display_name を載せない: {body}"
    );
    assert_eq!(
        slot_status(&app, 10),
        SlotStatus::Open,
        "作成ではスロットを埋めない"
    );

    let events = app.analytics.events();
    assert_eq!(events.len(), 1, "booking.created は 1 回だけ発火する");
    assert_eq!(events[0].name(), "booking.created");
    let AnalyticsEvent::BookingCreated {
        student_id,
        coach_id,
        booking_id,
        slot_id: event_slot,
        is_trial,
        occurred_at,
    } = &events[0]
    else {
        panic!("{:?}", events[0]);
    };
    assert_eq!(*student_id, account_id(STUDENT));
    assert_eq!(*coach_id, COACH);
    assert_eq!(booking_id_uuid::format(*booking_id), body["booking_id"]);
    assert_eq!(*event_slot, SlotId::from_u128(10));
    assert!(*is_trial);
    assert_eq!(*occurred_at, SystemTime::UNIX_EPOCH + NOW);
    assert!(
        app.events.events().is_empty(),
        "作成では BookingConfirmed を発行しない"
    );
}

#[tokio::test]
async fn double_booking_is_409_slot_already_booked_without_emitting() {
    let app = app();
    create(&app.router, STUDENT, 10, false).await;

    for token in [STUDENT, OTHER_STUDENT] {
        let (status, body) = post_bookings(&app.router, Some(token), booking(10, false)).await;
        assert_eq!(status, StatusCode::CONFLICT, "{token}: {body}");
        assert_create_contract(status, &body);
        assert_eq!(body["code"], "slot_already_booked");
    }
    assert_eq!(app.analytics.events().len(), 1);
}

#[tokio::test]
async fn confirmed_slot_cannot_be_booked() {
    let app = app();
    let booking_id = create(&app.router, STUDENT, 10, false).await;
    post_confirm(&app.router, Some(STUDENT), &booking_id).await;

    let (status, body) = post_bookings(&app.router, Some(OTHER_STUDENT), booking(10, false)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "slot_already_booked");
}

#[tokio::test]
async fn trial_booking_is_only_once_per_student() {
    let app = app();
    create(&app.router, STUDENT, 10, true).await;

    let (status, body) = post_bookings(&app.router, Some(STUDENT), booking(11, true)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_create_contract(status, &body);
    assert_eq!(body["code"], "trial_already_used");

    // 月額契約の前なので、体験を使った後は通常の予約もできない。別の生徒は初回なので体験予約できる
    assert_not_entitled(&app, 11).await;
    create(&app.router, OTHER_STUDENT, 12, true).await;
    let trials: Vec<bool> = app
        .analytics
        .events()
        .iter()
        .map(|event| match event {
            AnalyticsEvent::BookingCreated { is_trial, .. } => *is_trial,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(trials, [true, true]);
}

/// 月額契約の前で体験を使った生徒 `STUDENT` の、枠 `slot` の通常の予約が 403 `live_lesson_not_entitled` で断られ、
/// 行動イベントも増えないこと。
async fn assert_not_entitled(app: &App, slot: u128) {
    let created = app.analytics.events().len();
    let (status, body) = post_bookings(&app.router, Some(STUDENT), booking(slot, false)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_create_contract(status, &body);
    assert_eq!(body["code"], "live_lesson_not_entitled");
    assert_eq!(
        app.analytics.events().len(),
        created,
        "断った予約は発火しない"
    );
}

/// 体験を使い終えた月額契約の前の生徒は、通常の予約でも無料のビデオ通話を受けられない（#1656）。月額契約の生徒は
/// 体験を使った後も通常の予約を作れる。
#[tokio::test]
async fn regular_booking_after_the_trial_is_403_live_lesson_not_entitled_unless_monthly() {
    // 体験予約を確定して受け終えた、月額契約の前の生徒
    let app = app();
    let trial = create(&app.router, STUDENT, 10, true).await;
    let (status, body) = post_confirm(&app.router, Some(STUDENT), &trial).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    record_completion(&app).await;
    assert_not_entitled(&app, 11).await;
    // 体験をまだ使っていない別の生徒の通常の予約は今までどおり
    let (status, body) = post_bookings(&app.router, Some(OTHER_STUDENT), booking(11, false)).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    // 月額契約の生徒は、受け終えたレッスンがあっても通常の予約を作れる
    let app = app_with_monthly([]);
    let first = create(&app.router, STUDENT, 10, false).await;
    let (status, body) = post_confirm(&app.router, Some(STUDENT), &first).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    record_completion(&app).await;
    for slot in [11, 12] {
        let (status, body) = post_bookings(&app.router, Some(STUDENT), booking(slot, false)).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        assert_create_contract(status, &body);
    }
}

/// 生徒 `STUDENT` が予約した通話のレッスンを受け終えた完了記録を保存する（通話セッションの準備を省き、
/// 保存先に直に入れる）。
async fn record_completion(app: &App) {
    use application::lesson::LessonCompletionRepository;
    use domain::{
        lesson::{LessonCompletion, LessonSource},
        live_lesson::SessionId,
    };

    app.completions
        .record(account_id(STUDENT), |history| {
            Ok(LessonCompletion::restore(
                app.completions.next_id(),
                account_id(STUDENT),
                COACH,
                LessonSource::Live(SessionId::from_u128(1)),
                nov1(2),
                history.is_empty(),
            ))
        })
        .await
        .unwrap();
}

/// `GET /bookings/me` の `trial_available`（契約の形も確かめる）。
async fn trial_available(app: &App) -> bool {
    let (status, body) = get_my_bookings(&app.router, Some(STUDENT)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_list_contract(status, &body);
    body["trial_available"].as_bool().unwrap()
}

#[tokio::test]
async fn second_trial_after_cancelling_a_completed_trial_booking_is_409_trial_already_used() {
    let app = app();
    assert!(trial_available(&app).await, "予約も完了記録もない");
    let trial = create(&app.router, STUDENT, 10, true).await;
    let (status, body) = post_confirm(&app.router, Some(STUDENT), &trial).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(!trial_available(&app).await, "有効な体験予約がある");
    // 体験予約のレッスンを受け終えてから、その予約をキャンセルする
    record_completion(&app).await;
    let (status, body) = post_cancel(&app.router, Some(STUDENT), &trial, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        !trial_available(&app).await,
        "キャンセル済みの予約しかなくても、受けたレッスンがあれば使用済み"
    );
    let created = app.analytics.events().len();

    let (status, body) = post_bookings(&app.router, Some(STUDENT), booking(11, true)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_create_contract(status, &body);
    assert_eq!(body["code"], "trial_already_used");
    assert_eq!(
        app.analytics.events().len(),
        created,
        "断った予約は発火しない"
    );

    // 月額契約の前なので通常の予約も通らない
    assert_not_entitled(&app, 11).await;
}

/// 予約を作らずに（動画添削などで）レッスンを受け終えた生徒（#1594）。予約は 0 件でも体験は使用済みで、月額契約の前なので
/// 通常の予約も通らない（#1656）
#[tokio::test]
async fn student_with_a_completed_lesson_and_no_booking_is_not_offered_a_trial() {
    let app = app();
    record_completion(&app).await;
    assert!(
        !trial_available(&app).await,
        "予約がなくても、受けたレッスンがあれば使用済み"
    );

    let (status, body) = post_bookings(&app.router, Some(STUDENT), booking(10, true)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "trial_already_used");

    assert_not_entitled(&app, 10).await;
}

/// `token` の生徒がコーチ `COACH` にテニスの動画を送る（`POST /videos`）。
async fn post_video(router: &Router, token: &str) -> (StatusCode, Value) {
    let body = json!({
        "coach_id": account_id_uuid::format(COACH),
        "sport": "tennis",
        "content_type": "video/mp4",
    });
    let request = Request::post("/videos")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, format!("Bearer {token}"));
    send(router, request.body(Body::from(body.to_string())).unwrap()).await
}

/// 動画を送った（添削待ちのまま）生徒（#1653）。体験は動画添削で使ったので、体験予約は 409 で、月額契約の前なので
/// 通常の予約も 403（#1656）
#[tokio::test]
async fn student_who_submitted_a_video_is_not_offered_a_trial() {
    let app = app();
    let (status, body) = post_video(&app.router, STUDENT).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert!(
        !trial_available(&app).await,
        "添削待ちの動画を送っていれば使用済み"
    );

    let (status, body) = post_bookings(&app.router, Some(STUDENT), booking(10, true)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_create_contract(status, &body);
    assert_eq!(body["code"], "trial_already_used");
    assert_not_entitled(&app, 10).await;
    // 2 本目の動画は送れない（月額契約の前で体験を使い終えた）
    let (status, body) = post_video(&app.router, STUDENT).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["code"], "video_review_not_entitled");
}

/// まだ受けていない体験予約を動画の添削に切り替えると、送付の時点でその予約がキャンセル扱いで解放される（#1653）
#[tokio::test]
async fn submitting_a_video_releases_the_trial_booking_not_taken() {
    let app = app();
    let trial = create(&app.router, STUDENT, 10, true).await;
    let (status, body) = post_confirm(&app.router, Some(STUDENT), &trial).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, body) = post_video(&app.router, STUDENT).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    let (status, body) = get_my_bookings(&app.router, Some(STUDENT)).await;
    assert_list_contract(status, &body);
    assert_eq!(body["bookings"][0]["booking"]["booking_id"], trial);
    assert_eq!(body["bookings"][0]["booking"]["status"], "cancelled");
    assert_eq!(body["trial_available"], false, "{body}");
    assert!(
        app.events.events().iter().any(|event| matches!(
            event,
            DomainEvent::BookingCancelled { booking_id, .. }
                if booking_id_uuid::format(*booking_id) == trial
        )),
        "{:?}",
        app.events.events()
    );
    // 枠は空いて、別の生徒が予約できる
    create(&app.router, OTHER_STUDENT, 10, false).await;
}

/// 月額契約の生徒は体験予約できない（#1653）
#[tokio::test]
async fn monthly_students_are_not_offered_a_trial() {
    let app = app_with_entitlements(
        [],
        InMemoryEntitlementRepository::with_entitlements([monthly_entitlement()]),
    );
    assert!(!trial_available(&app).await);
    let (status, body) = post_bookings(&app.router, Some(STUDENT), booking(10, true)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "trial_already_used");
    create(&app.router, STUDENT, 10, false).await;
    // 添削は何本でも送れる
    for _ in 0..2 {
        let (status, body) = post_video(&app.router, STUDENT).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
}

#[tokio::test]
async fn trial_is_available_again_after_cancelling_a_trial_booking_not_taken() {
    let app = app();
    let trial = create(&app.router, STUDENT, 10, true).await;
    let (status, body) = post_cancel(&app.router, Some(STUDENT), &trial, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        trial_available(&app).await,
        "受けていない体験予約をキャンセルしただけ"
    );

    let (status, body) = post_bookings(&app.router, Some(STUDENT), booking(11, true)).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_create_contract(status, &body);
    assert_eq!(body["is_trial"], true);
}

#[tokio::test]
async fn booking_a_slot_of_a_suspended_coach_is_409_until_resumed_and_keeps_existing_bookings() {
    let app = app();
    let existing = create(&app.router, STUDENT, 10, false).await;
    let acceptances = app.slots.coach_acceptances();
    acceptances
        .update(COACH, |a| {
            a.suspend(
                HEADQUARTERS_ID,
                domain::scheduling::CoachSuspensionReason::default(),
                SystemTime::UNIX_EPOCH,
            )
        })
        .await
        .unwrap();

    let (status, body) = post_bookings(&app.router, Some(OTHER_STUDENT), booking(11, false)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_create_contract(status, &body);
    assert_eq!(body["code"], "coach_not_accepting_bookings");
    assert_eq!(app.analytics.events().len(), 1, "断った予約では発火しない");
    // 閉じた枠はない枠と同じ 404 のまま
    let (status, body) = post_bookings(&app.router, Some(OTHER_STUDENT), booking(13, false)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    // 止める前に入った予約は確定できる
    let (status, body) = post_confirm(&app.router, Some(STUDENT), &existing).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    acceptances
        .update(COACH, |a| a.resume(HEADQUARTERS_ID, SystemTime::UNIX_EPOCH))
        .await
        .unwrap();
    create(&app.router, OTHER_STUDENT, 11, false).await;
}

#[tokio::test]
async fn trial_after_a_regular_booking_is_409() {
    let app = app();
    create(&app.router, STUDENT, 10, false).await;
    let (status, body) = post_bookings(&app.router, Some(STUDENT), booking(11, true)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "trial_already_used");
}

#[tokio::test]
async fn missing_or_closed_slot_is_404() {
    let app = app();
    for slot in [13, 99] {
        let (status, body) = post_bookings(&app.router, Some(STUDENT), booking(slot, false)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{slot}: {body}");
        assert_create_contract(status, &body);
        assert_eq!(body["code"], "not_found");
    }
    assert!(app.analytics.events().is_empty());
}

#[tokio::test]
async fn invalid_request_is_422_validation_failed() {
    let app = app();
    for body in [
        json!({ "slot_id": "not-a-uuid", "is_trial": false }),
        json!({ "slot_id": slot_id(10) }),
        json!({ "slot_id": slot_id(10), "is_trial": "yes" }),
        json!({ "is_trial": false }),
    ] {
        let (status, response) = post_bookings(&app.router, Some(STUDENT), body.clone()).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{body}: {response}"
        );
        assert_create_contract(status, &response);
        assert_eq!(response["code"], "validation_failed", "{body}");
    }
    assert!(app.analytics.events().is_empty());
}

#[tokio::test]
async fn only_students_can_book_and_confirm() {
    let app = app();
    let booking_id = create(&app.router, STUDENT, 10, false).await;
    for token in ["coach:9", "headquarters:5"] {
        let (status, body) = post_bookings(&app.router, Some(token), booking(11, false)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{token}: {body}");
        assert_create_contract(status, &body);
        assert_eq!(body["code"], "forbidden");

        let (status, body) = post_confirm(&app.router, Some(token), &booking_id).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{token}: {body}");
        assert_confirm_contract(status, &body);
    }
    assert_eq!(app.analytics.events().len(), 1);
}

#[tokio::test]
async fn without_a_valid_token_is_401() {
    let app = app();
    for token in [None, Some("unknown")] {
        let (status, body) = post_bookings(&app.router, token, booking(10, false)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{token:?}: {body}");
        assert_create_contract(status, &body);

        let (status, body) = post_confirm(&app.router, token, &slot_id(10)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{token:?}: {body}");
        assert_confirm_contract(status, &body);
    }
}

// --- POST /bookings/{booking_id}/confirm ---

#[tokio::test]
async fn confirming_books_the_slot_and_publishes_booking_confirmed() {
    let app = app();
    let booking_id = create(&app.router, STUDENT, 10, true).await;

    let (status, body) = post_confirm(&app.router, Some(STUDENT), &booking_id).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_confirm_contract(status, &body);
    assert_eq!(body["booking_id"], booking_id);
    assert_eq!(body["status"], "confirmed");
    assert_eq!(body["is_trial"], true);
    assert_eq!(body["confirmed_at"], "2026-10-26T00:00:00Z");
    assert_eq!(
        slot_status(&app, 10),
        SlotStatus::Booked,
        "確定でスロットが埋まる"
    );

    // 予約済みのスロットは生徒の検索に出ない
    let request = Request::get("/slots?sport=tennis")
        .header(header::AUTHORIZATION, format!("Bearer {STUDENT}"))
        .body(Body::empty())
        .unwrap();
    let (_, page) = send(&app.router, request).await;
    let ids: Vec<&str> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["slot_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [slot_id(11), slot_id(12)]);

    let events = app.events.events();
    assert_eq!(events.len(), 1, "BookingConfirmed は 1 回だけ発行する");
    let DomainEvent::BookingConfirmed {
        event_id,
        occurred_at,
        student_id,
        coach_id,
        booking_id: event_booking,
    } = &events[0]
    else {
        panic!("{:?}", events[0]);
    };
    assert!(!event_id.is_nil());
    assert_eq!(*occurred_at, SystemTime::UNIX_EPOCH + NOW);
    assert_eq!(*student_id, account_id(STUDENT));
    assert_eq!(*coach_id, COACH);
    assert_eq!(booking_id_uuid::format(*event_booking), booking_id);

    let analytics = app.analytics.events();
    assert_eq!(
        analytics
            .iter()
            .map(AnalyticsEvent::name)
            .collect::<Vec<_>>(),
        ["booking.created", "booking.confirmed"]
    );
    let AnalyticsEvent::BookingConfirmed {
        student_id,
        coach_id,
        booking_id: analytics_booking,
        slot_id: analytics_slot,
        occurred_at,
    } = &analytics[1]
    else {
        panic!("{:?}", analytics[1]);
    };
    assert_eq!(
        (*student_id, *coach_id, *analytics_slot, *occurred_at),
        (
            account_id(STUDENT),
            COACH,
            SlotId::from_u128(10),
            SystemTime::UNIX_EPOCH + NOW
        )
    );
    assert_eq!(booking_id_uuid::format(*analytics_booking), booking_id);
}

#[tokio::test]
async fn confirming_twice_is_409_invalid_booking_state() {
    let app = app();
    let booking_id = create(&app.router, STUDENT, 10, false).await;
    let (status, _) = post_confirm(&app.router, Some(STUDENT), &booking_id).await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = post_confirm(&app.router, Some(STUDENT), &booking_id).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_confirm_contract(status, &body);
    assert_eq!(body["code"], "invalid_booking_state");
    assert_eq!(app.events.events().len(), 1);
    assert_eq!(app.analytics.events().len(), 2);
}

#[tokio::test]
async fn missing_or_another_students_booking_is_404() {
    let app = app();
    let booking_id = create(&app.router, STUDENT, 10, false).await;

    for (token, id) in [
        (OTHER_STUDENT, booking_id.as_str()),
        (STUDENT, "00000000-0000-4000-8000-000000000000"),
        (STUDENT, "not-a-uuid"),
    ] {
        let (status, body) = post_confirm(&app.router, Some(token), id).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{token} {id}: {body}");
        assert_confirm_contract(status, &body);
        assert_eq!(body["code"], "not_found");
    }
    assert_eq!(slot_status(&app, 10), SlotStatus::Open);
    assert!(app.events.events().is_empty());
}

#[tokio::test]
async fn confirming_without_live_lesson_quota_left_is_409_live_lesson_quota_exceeded() {
    // 今の暦月（2026-10）の枠を使い切った月額の生徒
    let used_up = Entitlement::monthly(
        EntitlementId::from_u128(30),
        account_id(STUDENT),
        Sport::Tennis,
        SubscriptionId::from_u128(40),
        LiveLessonQuota::restore(
            SubscriptionPlan::Standard,
            YearMonth::new(2026, 10).unwrap(),
            [BookingId::from_u128(1), BookingId::from_u128(2)],
        )
        .unwrap(),
    )
    .unwrap();
    let app = app_with_entitlements(
        [],
        InMemoryEntitlementRepository::with_entitlements([used_up]),
    );
    let booking_id = create(&app.router, STUDENT, 10, false).await;

    let (status, body) = post_confirm(&app.router, Some(STUDENT), &booking_id).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_confirm_contract(status, &body);
    assert_eq!(body["code"], "live_lesson_quota_exceeded");
    assert_eq!(
        slot_status(&app, 10),
        SlotStatus::Open,
        "確定しないのでスロットは空いたまま"
    );
    assert!(app.events.events().is_empty());

    // 枠の制約は月額の生徒だけ。受講権のない生徒は確定できる
    let other = create(&app.router, OTHER_STUDENT, 11, false).await;
    let (status, body) = post_confirm(&app.router, Some(OTHER_STUDENT), &other).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

// --- POST /bookings/{booking_id}/cancel ---

/// スロット `id` は現在時刻の `hours` 時間後から 1 時間（公開中）。
fn slot_starting_in(id: u128, hours: u64) -> Slot {
    let starts_at = SystemTime::UNIX_EPOCH + NOW + Duration::from_secs(hours * 3600);
    Slot::restore(
        SlotId::from_u128(id),
        COACH,
        Sport::Tennis,
        starts_at,
        starts_at + Duration::from_secs(3600),
        SlotStatus::Open,
        domain::scheduling::SlotSeats::default(),
    )
    .unwrap()
}

async fn post_cancel(
    router: &Router,
    token: Option<&str>,
    booking_id: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::post(format!("/bookings/{booking_id}/cancel"));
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
    send(router, request.body(body).unwrap()).await
}

fn assert_cancel_contract(status: StatusCode, body: &Value) {
    support::Contract::load("student-app").assert_response(
        "post",
        "/bookings/{booking_id}/cancel",
        status,
        body,
    );
}

/// 発行した `BookingCancelled` の `consumes_quota`（1 件だけのはず）。
fn cancelled_consumes_quota(app: &App) -> bool {
    let cancelled: Vec<bool> = app
        .events
        .events()
        .iter()
        .filter_map(|event| match event {
            DomainEvent::BookingCancelled { consumes_quota, .. } => Some(*consumes_quota),
            _ => None,
        })
        .collect();
    assert_eq!(cancelled.len(), 1, "BookingCancelled は 1 回だけ発行する");
    cancelled[0]
}

#[tokio::test]
async fn cancelling_a_confirmed_booking_23_hours_before_reopens_the_slot_and_consumes_quota() {
    // 回数を消費するのはビデオ通話の暦月の枠を持つ（月額契約の）生徒だけ
    let app = app_with_monthly([slot_starting_in(23, 23)]);
    let booking_id = create(&app.router, STUDENT, 23, false).await;
    post_confirm(&app.router, Some(STUDENT), &booking_id).await;
    assert_eq!(slot_status(&app, 23), SlotStatus::Booked);

    let (status, body) = post_cancel(&app.router, Some(STUDENT), &booking_id, None).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_cancel_contract(status, &body);
    assert_eq!(body["booking_id"], booking_id);
    assert_eq!(body["status"], "cancelled");
    assert_eq!(body["cancelled_at"], "2026-10-26T00:00:00Z");
    assert_eq!(body["confirmed_at"], "2026-10-26T00:00:00Z");
    assert!(
        body.get("consumes_quota").is_none(),
        "回数を消費したかはレスポンスに含めない"
    );
    assert_eq!(
        slot_status(&app, 23),
        SlotStatus::Open,
        "キャンセルでスロットが公開中に戻る"
    );

    // 空いたスロットは別の生徒が予約できる
    create(&app.router, OTHER_STUDENT, 23, false).await;

    let events = app.events.events();
    assert_eq!(
        events.iter().map(DomainEvent::name).collect::<Vec<_>>(),
        ["BookingConfirmed", "BookingCancelled"]
    );
    let DomainEvent::BookingCancelled {
        event_id,
        occurred_at,
        student_id,
        coach_id,
        booking_id: event_booking,
        consumes_quota,
        cancelled_at,
        cancelled_by,
    } = &events[1]
    else {
        panic!("{:?}", events[1]);
    };
    assert!(!event_id.is_nil());
    assert_eq!(*cancelled_by, domain::scheduling::BookingCanceller::Student);
    assert_eq!(*occurred_at, SystemTime::UNIX_EPOCH + NOW);
    assert_eq!(*cancelled_at, SystemTime::UNIX_EPOCH + NOW);
    assert_eq!(*student_id, account_id(STUDENT));
    assert_eq!(*coach_id, COACH);
    assert_eq!(booking_id_uuid::format(*event_booking), booking_id);
    assert!(
        *consumes_quota,
        "開始の 23 時間前のキャンセルは回数を消費する"
    );

    let cancelled: Vec<AnalyticsEvent> = app
        .analytics
        .events()
        .into_iter()
        .filter(|event| event.name() == "booking.cancelled")
        .collect();
    assert_eq!(cancelled.len(), 1, "booking.cancelled は 1 回だけ発火する");
    let AnalyticsEvent::BookingCancelled {
        student_id,
        coach_id,
        booking_id: analytics_booking,
        slot_id: analytics_slot,
        hours_before_start,
        occurred_at,
    } = &cancelled[0]
    else {
        panic!("{:?}", cancelled[0]);
    };
    assert_eq!(
        (
            *student_id,
            *coach_id,
            *analytics_slot,
            *hours_before_start,
            *occurred_at
        ),
        (
            account_id(STUDENT),
            COACH,
            SlotId::from_u128(23),
            23,
            SystemTime::UNIX_EPOCH + NOW
        )
    );
    assert_eq!(booking_id_uuid::format(*analytics_booking), booking_id);
}

#[tokio::test]
async fn cancelling_25_hours_before_does_not_consume_quota() {
    let app = app_with([slot_starting_in(25, 25)]);
    let booking_id = create(&app.router, STUDENT, 25, false).await;
    post_confirm(&app.router, Some(STUDENT), &booking_id).await;

    let (status, body) = post_cancel(
        &app.router,
        Some(STUDENT),
        &booking_id,
        Some(json!({ "reason": "都合が悪くなった" })),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_cancel_contract(status, &body);
    assert!(
        !cancelled_consumes_quota(&app),
        "開始の 25 時間前のキャンセルは回数を消費しない"
    );
    let hours: Vec<i64> = app
        .analytics
        .events()
        .iter()
        .filter_map(|event| match event {
            AnalyticsEvent::BookingCancelled {
                hours_before_start, ..
            } => Some(*hours_before_start),
            _ => None,
        })
        .collect();
    assert_eq!(hours, [25]);
}

#[tokio::test]
async fn cancelling_23_hours_before_without_a_monthly_entitlement_does_not_consume_quota() {
    // 受講権のない生徒は entitlement が回数を数えないので、本人の予約の一覧の cancel_consumes_quota と同じく
    // 開始の 24 時間前より後のキャンセルでも回数を使わない（#1605）
    let app = app_with([slot_starting_in(23, 23)]);
    let booking_id = create(&app.router, STUDENT, 23, false).await;
    post_confirm(&app.router, Some(STUDENT), &booking_id).await;

    let (status, body) = post_cancel(&app.router, Some(STUDENT), &booking_id, None).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(!cancelled_consumes_quota(&app));
}

#[tokio::test]
async fn cancelling_a_pending_booking_keeps_the_slot_open() {
    let app = app_with([slot_starting_in(23, 23)]);
    let booking_id = create(&app.router, STUDENT, 23, true).await;

    let (status, body) = post_cancel(&app.router, Some(STUDENT), &booking_id, None).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_cancel_contract(status, &body);
    assert_eq!(body["status"], "cancelled");
    assert_eq!(body["confirmed_at"], Value::Null);
    assert_eq!(slot_status(&app, 23), SlotStatus::Open);
    assert!(
        !cancelled_consumes_quota(&app),
        "月額契約の前の生徒は開始の 23 時間前でも回数を使わない"
    );
    // キャンセルした体験予約は初回に数えないので、もう一度体験予約できる
    create(&app.router, STUDENT, 23, true).await;
}

#[tokio::test]
async fn cancelling_twice_is_409_invalid_booking_state() {
    let app = app();
    let booking_id = create(&app.router, STUDENT, 10, false).await;
    let (status, _) = post_cancel(&app.router, Some(STUDENT), &booking_id, None).await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = post_cancel(&app.router, Some(STUDENT), &booking_id, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_cancel_contract(status, &body);
    assert_eq!(body["code"], "invalid_booking_state");
    assert_eq!(app.events.events().len(), 1);

    // キャンセルした予約は確定できない
    let (status, body) = post_confirm(&app.router, Some(STUDENT), &booking_id).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "invalid_booking_state");
}

#[tokio::test]
async fn cancelling_missing_or_another_students_booking_is_404() {
    let app = app();
    let booking_id = create(&app.router, STUDENT, 10, false).await;
    post_confirm(&app.router, Some(STUDENT), &booking_id).await;

    for (token, id) in [
        (OTHER_STUDENT, booking_id.as_str()),
        (STUDENT, "00000000-0000-4000-8000-000000000000"),
        (STUDENT, "not-a-uuid"),
    ] {
        let (status, body) = post_cancel(&app.router, Some(token), id, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{token} {id}: {body}");
        assert_cancel_contract(status, &body);
        assert_eq!(body["code"], "not_found");
    }
    assert_eq!(slot_status(&app, 10), SlotStatus::Booked);
    assert_eq!(app.events.events().len(), 1, "BookingConfirmed だけ");
}

#[tokio::test]
async fn only_authenticated_students_can_cancel() {
    let app = app();
    let booking_id = create(&app.router, STUDENT, 10, false).await;
    for token in ["coach:9", "headquarters:5"] {
        let (status, body) = post_cancel(&app.router, Some(token), &booking_id, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{token}: {body}");
        assert_cancel_contract(status, &body);
        assert_eq!(body["code"], "forbidden");
    }
    for token in [None, Some("unknown")] {
        let (status, body) = post_cancel(&app.router, token, &booking_id, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{token:?}: {body}");
        assert_cancel_contract(status, &body);
    }
    assert!(app.events.events().is_empty());
}

// --- 予約を返す操作の終了時刻・スポーツ・コーチの表示名 ---

#[tokio::test]
async fn created_confirmed_and_cancelled_bookings_carry_the_slot_end_sport_and_coach_display_name()
{
    let app = app();
    register_coach(&app).await;
    let added_fields = |body: &Value| {
        (
            body["ends_at"].clone(),
            body["sport"].clone(),
            body["coach_display_name"].clone(),
        )
    };
    let carried = (
        json!("2026-11-01T12:00:00Z"),
        json!("tennis"),
        json!("たなか"),
    );

    let (status, created) = post_bookings(&app.router, Some(STUDENT), booking(11, false)).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_create_contract(status, &created);
    assert_eq!(added_fields(&created), carried, "作成");

    let booking_id = created["booking_id"].as_str().unwrap();
    let (status, confirmed) = post_confirm(&app.router, Some(STUDENT), booking_id).await;
    assert_eq!(status, StatusCode::OK, "{confirmed}");
    assert_confirm_contract(status, &confirmed);
    assert_eq!(added_fields(&confirmed), carried, "確定");

    let (status, cancelled) = post_cancel(&app.router, Some(STUDENT), booking_id, None).await;
    assert_eq!(status, StatusCode::OK, "{cancelled}");
    assert_cancel_contract(status, &cancelled);
    assert_eq!(added_fields(&cancelled), carried, "キャンセル");
}

// --- GET /bookings/me ---

async fn get_my_bookings(router: &Router, token: Option<&str>) -> (StatusCode, Value) {
    let mut request = Request::get("/bookings/me");
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    send(router, request.body(Body::empty()).unwrap()).await
}

fn assert_list_contract(status: StatusCode, body: &Value) {
    support::Contract::load("student-app").assert_response("get", "/bookings/me", status, body);
}

/// コーチ `COACH` のアカウントを保存する（契約にコーチの登録の操作がないので、保存先に直に入れる）。
async fn register_coach(app: &App) {
    use application::identity::AccountRepository;
    use domain::{
        identity::{Account, Email},
        profile::DisplayName,
    };

    let account = Account::new(
        COACH,
        Email::new("tanaka@example.com").unwrap(),
        DisplayName::new("たなか").unwrap(),
        Role::Coach,
        [Sport::Tennis],
        SystemTime::UNIX_EPOCH,
    )
    .unwrap();
    app.accounts.insert(account).await.unwrap();
}

#[tokio::test]
async fn student_lists_own_bookings_newest_slot_first_including_cancelled_ones() {
    let app = app();
    register_coach(&app).await;
    let first = create(&app.router, STUDENT, 10, true).await;
    let (status, body) = post_confirm(&app.router, Some(STUDENT), &first).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    start_monthly(&app).await;
    let cancelled = create(&app.router, STUDENT, 12, false).await;
    let (status, body) = post_cancel(&app.router, Some(STUDENT), &cancelled, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let pending = create(&app.router, STUDENT, 11, false).await;
    // 別の生徒の予約は出ない
    let (status, body) = post_bookings(&app.router, Some(OTHER_STUDENT), booking(12, false)).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let analytics = app.analytics.events().len();
    let events = app.events.events().len();

    let (status, body) = get_my_bookings(&app.router, Some(STUDENT)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_list_contract(status, &body);
    let items = body["bookings"].as_array().unwrap();
    let listed: Vec<(&str, &str, &str)> = items
        .iter()
        .map(|item| {
            (
                item["booking"]["booking_id"].as_str().unwrap(),
                item["booking"]["status"].as_str().unwrap(),
                item["slot"]["slot_id"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            (cancelled.as_str(), "cancelled", slot_id(12).as_str()),
            (pending.as_str(), "pending", slot_id(11).as_str()),
            (first.as_str(), "confirmed", slot_id(10).as_str()),
        ]
    );
    let student_id = account_id_uuid::format(account_id(STUDENT));
    assert!(
        items
            .iter()
            .all(|i| i["booking"]["student_id"] == student_id)
    );
    assert_eq!(
        items[2]["slot"],
        json!({
            "slot_id": slot_id(10),
            "coach_id": account_id_uuid::format(COACH),
            "sport": "tennis",
            "starts_at": "2026-11-01T10:00:00Z",
            "ends_at": "2026-11-01T11:00:00Z",
            "capacity": 1,
            "remaining_seats": 0,
            "coach_display_name": "たなか",
        }),
        "自己紹介文を書いていないコーチは coach_bio を載せない"
    );
    assert_eq!(items[2]["booking"]["is_trial"], true);
    // 予約にも、添えたスロットと同じ終了時刻・スポーツ・コーチの表示名を載せる
    for item in items {
        assert_eq!(
            item["booking"]["ends_at"], item["slot"]["ends_at"],
            "{item}"
        );
        assert_eq!(item["booking"]["sport"], item["slot"]["sport"], "{item}");
        assert_eq!(item["booking"]["coach_display_name"], "たなか", "{item}");
    }
    assert_eq!(items[2]["booking"]["ends_at"], "2026-11-01T11:00:00Z");
    // 月額契約の生徒で、境目（開始の 24 時間前）の前なので、キャンセルできる通常の予約は枠を使わない。キャンセル済みは null
    // （体験を使った後も通常の予約を作れるよう月額契約の生徒にしている。受講権のない生徒は
    // bookings_of_students_without_the_monthly_entitlement_never_consume_the_quota）。月額契約の前に取った体験予約は
    // 月額契約の後も回数を使わず境目もない（#1798）
    assert_eq!(
        items
            .iter()
            .map(|i| (&i["cancel_consumes_quota"], &i["free_cancel_until"]))
            .collect::<Vec<_>>(),
        [
            (&Value::Null, &Value::Null),
            (&json!(false), &json!("2026-10-31T11:00:00Z")),
            (&json!(false), &Value::Null),
        ]
    );
    // 照会では何も発火しない
    assert_eq!(app.analytics.events().len(), analytics);
    assert_eq!(app.events.events().len(), events);
}

/// `STUDENT` の月額（standard）の受講権。今の暦月（2026-10）の枠はまだ使っていない。
fn monthly_entitlement() -> Entitlement {
    Entitlement::monthly(
        EntitlementId::from_u128(30),
        account_id(STUDENT),
        Sport::Tennis,
        SubscriptionId::from_u128(40),
        LiveLessonQuota::restore(
            SubscriptionPlan::Standard,
            YearMonth::new(2026, 10).unwrap(),
            [],
        )
        .unwrap(),
    )
    .unwrap()
}

/// 一覧の各項目の（予約の ID、`cancel_consumes_quota`、`free_cancel_until`）。
fn cancellation_previews(body: &Value) -> Vec<(String, Value, Value)> {
    body["bookings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            (
                item["booking"]["booking_id"].as_str().unwrap().to_string(),
                item["cancel_consumes_quota"].clone(),
                item["free_cancel_until"].clone(),
            )
        })
        .collect()
}

#[tokio::test]
async fn my_bookings_tell_whether_cancelling_now_consumes_the_quota() {
    // 現在は 2026-10-26T00:00Z。枠 25 は 25 時間後・枠 23 は 23 時間後・枠 26 は 26 時間後に始まる
    let app = app_with_entitlements(
        [
            slot_starting_in(25, 25),
            slot_starting_in(23, 23),
            slot_starting_in(26, 26),
        ],
        InMemoryEntitlementRepository::with_entitlements([monthly_entitlement()]),
    );
    let early = create(&app.router, STUDENT, 25, false).await;
    let late = create(&app.router, STUDENT, 23, false).await;
    let (status, body) = post_confirm(&app.router, Some(STUDENT), &late).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let cancelled = create(&app.router, STUDENT, 26, false).await;
    let (status, body) = post_cancel(&app.router, Some(STUDENT), &cancelled, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, body) = get_my_bookings(&app.router, Some(STUDENT)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_list_contract(status, &body);
    assert_eq!(
        cancellation_previews(&body),
        [
            // キャンセル済みはキャンセルできないので null
            (cancelled, Value::Null, Value::Null),
            // 境目（開始の 24 時間前）の前なので使わない
            (early, json!(false), json!("2026-10-26T01:00:00Z")),
            // 境目を過ぎた（確定済み）ので使う
            (late, json!(true), json!("2026-10-25T23:00:00Z")),
        ]
    );
}

#[tokio::test]
async fn bookings_of_students_without_the_monthly_entitlement_never_consume_the_quota() {
    // 受講権のない生徒（月額契約の前）の体験予約は、境目を過ぎても枠を使わず、境目もない
    let app = app_with([slot_starting_in(23, 23)]);
    let trial = create(&app.router, STUDENT, 23, true).await;

    let (status, body) = get_my_bookings(&app.router, Some(STUDENT)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_list_contract(status, &body);
    assert_eq!(
        cancellation_previews(&body),
        [(trial, json!(false), Value::Null)]
    );
}

#[tokio::test]
async fn student_without_bookings_gets_an_empty_list() {
    let app = app();
    create(&app.router, OTHER_STUDENT, 10, false).await;
    let (status, body) = get_my_bookings(&app.router, Some(STUDENT)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_list_contract(status, &body);
    assert_eq!(body, json!({ "bookings": [], "trial_available": true }));
}

#[tokio::test]
async fn only_authenticated_students_can_list_their_bookings() {
    let app = app();
    create(&app.router, STUDENT, 10, false).await;
    for token in ["coach:9", "headquarters:5"] {
        let (status, body) = get_my_bookings(&app.router, Some(token)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{token}: {body}");
        assert_list_contract(status, &body);
        assert_eq!(body["code"], "forbidden");
    }
    for token in [None, Some("unknown")] {
        let (status, body) = get_my_bookings(&app.router, token).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{token:?}: {body}");
        assert_list_contract(status, &body);
    }
}

// --- GET /coaches/me/bookings ---

const COACH_TOKEN: &str = "coach:9";

async fn get_my_coach_bookings(router: &Router, token: Option<&str>) -> (StatusCode, Value) {
    get_my_coach_bookings_with(router, token, "").await
}

/// `query` は `?` から始まるクエリ（なければ空文字列）。
async fn get_my_coach_bookings_with(
    router: &Router,
    token: Option<&str>,
    query: &str,
) -> (StatusCode, Value) {
    let mut request = Request::get(format!("/coaches/me/bookings{query}"));
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    send(router, request.body(Body::empty()).unwrap()).await
}

fn assert_coach_list_contract(status: StatusCode, body: &Value) {
    support::Contract::load("admin-web").assert_response(
        "get",
        "/coaches/me/bookings",
        status,
        body,
    );
}

/// 生徒 `STUDENT` のアカウントを表示名「あおき」で保存する（`OTHER_STUDENT` は保存しない）。
async fn register_student(app: &App) {
    use application::identity::AccountRepository;
    use domain::{
        identity::{Account, Email},
        profile::DisplayName,
    };

    let account = Account::new(
        account_id(STUDENT),
        Email::new("aoki@example.com").unwrap(),
        DisplayName::new("あおき").unwrap(),
        Role::Student,
        [Sport::Tennis],
        SystemTime::UNIX_EPOCH,
    )
    .unwrap();
    app.accounts.insert(account).await.unwrap();
}

#[tokio::test]
async fn coach_lists_bookings_of_own_slots_oldest_slot_first_including_cancelled_ones() {
    // スロット 20 は別のコーチの枠
    let other_coach_slot = Slot::restore(
        SlotId::from_u128(20),
        AccountId::from_u128(8),
        Sport::Tennis,
        nov1(20),
        nov1(21),
        SlotStatus::Open,
        domain::scheduling::SlotSeats::default(),
    )
    .unwrap();
    let app = app_with([other_coach_slot]);
    register_student(&app).await;
    let cancelled = create(&app.router, STUDENT, 12, false).await;
    let (status, body) = post_cancel(&app.router, Some(STUDENT), &cancelled, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let pending = create(&app.router, OTHER_STUDENT, 11, false).await;
    let confirmed = create(&app.router, STUDENT, 10, true).await;
    let (status, body) = post_confirm(&app.router, Some(STUDENT), &confirmed).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    start_monthly(&app).await;
    // 別のコーチの枠への予約は出ない
    create(&app.router, STUDENT, 20, false).await;
    let analytics = app.analytics.events().len();
    let events = app.events.events().len();

    let (status, body) = get_my_coach_bookings(&app.router, Some(COACH_TOKEN)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_coach_list_contract(status, &body);
    let items = body["bookings"].as_array().unwrap();
    let listed: Vec<(&str, &str, &str)> = items
        .iter()
        .map(|item| {
            (
                item["booking"]["booking_id"].as_str().unwrap(),
                item["booking"]["status"].as_str().unwrap(),
                item["slot"]["slot_id"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            (confirmed.as_str(), "confirmed", slot_id(10).as_str()),
            (pending.as_str(), "pending", slot_id(11).as_str()),
            (cancelled.as_str(), "cancelled", slot_id(12).as_str()),
        ]
    );
    let coach_id = account_id_uuid::format(COACH);
    assert!(
        items
            .iter()
            .all(|i| i["booking"]["coach_id"] == coach_id && i["slot"]["coach_id"] == coach_id)
    );
    assert_eq!(
        items[0]["slot"],
        json!({
            "slot_id": slot_id(10),
            "coach_id": coach_id,
            "sport": "tennis",
            "starts_at": "2026-11-01T10:00:00Z",
            "ends_at": "2026-11-01T11:00:00Z",
            "status": "booked",
            "capacity": 1,
            "remaining_seats": 0,
        })
    );
    assert_eq!(
        items[0]["booking"]["student_id"],
        account_id_uuid::format(account_id(STUDENT))
    );
    assert_eq!(items[0]["booking"]["is_trial"], true);
    assert_eq!(items[0]["student_display_name"], "あおき");
    assert_eq!(items[2]["student_display_name"], "あおき");
    assert!(
        items[1].get("student_display_name").is_none(),
        "アカウントが引けない生徒は student_display_name を載せない: {}",
        items[1]
    );
    // 照会では何も発火しない
    assert_eq!(app.analytics.events().len(), analytics);
    assert_eq!(app.events.events().len(), events);
}

/// 確定した予約を、予約の保存先に直に入れる（開始時刻を過ぎた枠は契約の操作では予約できないので）。
async fn confirmed_booking(
    app: &App,
    id: u128,
    student: &str,
    slot: u128,
) -> domain::scheduling::Booking {
    use application::scheduling::BookingRepository;

    let student = account_id(student);
    let booking = app
        .bookings
        .reserve(SlotId::from_u128(slot), student, |slot, existing| {
            domain::scheduling::Booking::reserve(
                BookingId::from_u128(id),
                student,
                false,
                slot,
                existing,
                SystemTime::UNIX_EPOCH,
            )
        })
        .await
        .unwrap();
    app.bookings
        .update(booking.id(), |booking, slot| {
            booking.confirm(student, slot, SystemTime::UNIX_EPOCH)
        })
        .await
        .unwrap()
}

#[tokio::test]
async fn bookings_in_a_call_carry_the_live_lesson_session_summary() {
    use application::live_lesson::LiveLessonSessionRepository;
    use domain::live_lesson::{LiveLessonSession, SessionBooking, SessionId};

    // スロット 30 は現在の 1 時間前に始まった定員 3 の枠、31 は 2 時間前に始まった枠
    let started = |id: u128, hours_ago: u64, capacity: i64| {
        let starts_at = SystemTime::UNIX_EPOCH + NOW - Duration::from_secs(hours_ago * 3600);
        Slot::restore(
            SlotId::from_u128(id),
            COACH,
            Sport::Tennis,
            starts_at,
            starts_at + Duration::from_secs(3 * 3600),
            SlotStatus::Open,
            domain::scheduling::SlotSeats::vacant(
                domain::scheduling::SlotCapacity::new(capacity).unwrap(),
            ),
        )
        .unwrap()
    };
    let app = app_with_monthly([started(30, 1, 3), started(31, 2, 1)]);
    let first = confirmed_booking(&app, 100, STUDENT, 30).await;
    let second = confirmed_booking(&app, 101, OTHER_STUDENT, 30).await;
    let ended = confirmed_booking(&app, 102, STUDENT, 31).await;
    let session_started_at = SystemTime::UNIX_EPOCH + NOW - Duration::from_secs(1800);
    // グループの枠のセッションは 2 人目の予約で開始した
    app.sessions
        .insert(
            LiveLessonSession::restore(
                SessionId::from_u128(500),
                second.id(),
                second.student_id(),
                COACH,
                vec![SessionBooking::new(first.id(), first.student_id())],
                session_started_at,
                None,
            )
            .unwrap(),
        )
        .await
        .unwrap();
    // スロット 31 のセッションは本部が終わらせた
    let mut ended_by_headquarters = LiveLessonSession::restore(
        SessionId::from_u128(501),
        ended.id(),
        ended.student_id(),
        COACH,
        vec![],
        SystemTime::UNIX_EPOCH + NOW - Duration::from_secs(2 * 3600),
        None,
    )
    .unwrap();
    ended_by_headquarters
        .end_by_headquarters(HEADQUARTERS_ID, SystemTime::UNIX_EPOCH + NOW)
        .unwrap();
    app.sessions.insert(ended_by_headquarters).await.unwrap();
    // スロット 10 はまだ始まっていない
    create(&app.router, STUDENT, 10, false).await;

    let (status, body) = get_my_coach_bookings(&app.router, Some(COACH_TOKEN)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_coach_list_contract(status, &body);
    let items = body["bookings"].as_array().unwrap();
    let session_of = |booking: &domain::scheduling::Booking| {
        items
            .iter()
            .find(|item| item["booking"]["booking_id"] == booking_id_uuid::format(booking.id()))
            .unwrap()
            .get("live_lesson_session")
            .cloned()
    };
    let summary = json!({
        "session_id": "00000000-0000-0000-0000-0000000001f4",
        "status": "in_progress",
        "started_at": "2026-10-25T23:30:00Z",
    });
    assert_eq!(
        session_of(&first),
        Some(summary.clone()),
        "グループの枠では結び付いた予約のどれにも載る"
    );
    assert_eq!(session_of(&second), Some(summary));
    assert_eq!(
        session_of(&ended),
        None,
        "本部が終わらせたセッションは終了扱いで載らない"
    );
    assert_eq!(items.len(), 4);
    assert!(
        items
            .iter()
            .filter(|item| item["slot"]["slot_id"] == slot_id(10))
            .all(|item| item.get("live_lesson_session").is_none()),
        "セッションのない予約には載らない"
    );
}

#[tokio::test]
async fn coach_without_bookings_gets_an_empty_list() {
    let app = app();
    create(&app.router, STUDENT, 10, false).await;
    let (status, body) = get_my_coach_bookings(&app.router, Some("coach:8")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_coach_list_contract(status, &body);
    assert_eq!(body, json!({ "bookings": [] }));
}

#[tokio::test]
async fn coach_narrows_own_bookings_by_the_date_the_slot_starts_in_japan() {
    // スロット 15 は 11 月 1 日 15 時（UTC）＝日本時間の 11 月 2 日 0 時に始まる。スロット 20 は別のコーチの枠
    let other_coach_slot = Slot::restore(
        SlotId::from_u128(20),
        AccountId::from_u128(8),
        Sport::Tennis,
        nov1(20),
        nov1(21),
        SlotStatus::Open,
        domain::scheduling::SlotSeats::default(),
    )
    .unwrap();
    let app = app_with_monthly([slot(15, SlotStatus::Open), other_coach_slot]);
    let early = create(&app.router, STUDENT, 10, false).await;
    let next_day = create(&app.router, STUDENT, 15, false).await;
    create(&app.router, OTHER_STUDENT, 20, false).await;
    let listed = |body: &Value| -> Vec<String> {
        body["bookings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["booking"]["booking_id"].as_str().unwrap().to_string())
            .collect()
    };

    // 省けば今までどおり期間で絞らず、期間も載せない
    let (status, body) = get_my_coach_bookings(&app.router, Some(COACH_TOKEN)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_coach_list_contract(status, &body);
    assert_eq!(listed(&body), [early.clone(), next_day.clone()]);
    assert!(
        body.get("from").is_none() && body.get("to").is_none(),
        "{body}"
    );

    for (query, from, to, expected) in [
        (
            "?from=2026-11-01&to=2026-11-01",
            "2026-11-01",
            "2026-11-01",
            vec![early.clone()],
        ),
        (
            "?from=2026-11-02&to=2026-11-02",
            "2026-11-02",
            "2026-11-02",
            vec![next_day.clone()],
        ),
        // to だけなら from は今日（日本時間の 10 月 26 日）
        (
            "?to=2026-11-01",
            "2026-10-26",
            "2026-11-01",
            vec![early.clone()],
        ),
        // from だけなら to は from から 7 日目
        (
            "?from=2026-11-02",
            "2026-11-02",
            "2026-11-08",
            vec![next_day.clone()],
        ),
        ("?from=2026-11-03", "2026-11-03", "2026-11-09", vec![]),
    ] {
        let (status, body) =
            get_my_coach_bookings_with(&app.router, Some(COACH_TOKEN), query).await;
        assert_eq!(status, StatusCode::OK, "{query}: {body}");
        assert_coach_list_contract(status, &body);
        assert_eq!(body["from"], from, "{query}: {body}");
        assert_eq!(body["to"], to, "{query}: {body}");
        assert_eq!(listed(&body), expected, "{query}: {body}");
    }
}

#[tokio::test]
async fn coach_bookings_reject_dates_like_list_bookings() {
    let app = app();
    for query in [
        "?from=2026-11-02&to=2026-11-01",
        "?from=2026-11-01&to=2026-12-02",
        "?to=2026-10-25",
        "?from=2026/11/01",
        "?to=2026-11-31",
        "?from=",
    ] {
        let (status, body) =
            get_my_coach_bookings_with(&app.router, Some(COACH_TOKEN), query).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{query}: {body}");
        assert_coach_list_contract(status, &body);
        assert_eq!(body["code"], "validation_failed", "{query}: {body}");
    }
    // 31 日までは通る
    let (status, body) = get_my_coach_bookings_with(
        &app.router,
        Some(COACH_TOKEN),
        "?from=2026-11-01&to=2026-12-01",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn only_authenticated_coaches_can_list_their_bookings() {
    let app = app();
    create(&app.router, STUDENT, 10, false).await;
    for token in [STUDENT, "headquarters:5"] {
        let (status, body) = get_my_coach_bookings(&app.router, Some(token)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{token}: {body}");
        assert_coach_list_contract(status, &body);
        assert_eq!(body["code"], "forbidden");
    }
    for token in [None, Some("unknown")] {
        let (status, body) = get_my_coach_bookings(&app.router, token).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{token:?}: {body}");
        assert_coach_list_contract(status, &body);
    }
}

// --- GET /coaches/me/slots ---

async fn get_my_coach_slots(router: &Router, token: Option<&str>) -> (StatusCode, Value) {
    get_my_coach_slots_with(router, token, "").await
}

/// クエリ `query`（`?from=...` のように `?` から）を付けて `GET /coaches/me/slots` を呼ぶ。
async fn get_my_coach_slots_with(
    router: &Router,
    token: Option<&str>,
    query: &str,
) -> (StatusCode, Value) {
    let mut request = Request::get(format!("/coaches/me/slots{query}"));
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    send(router, request.body(Body::empty()).unwrap()).await
}

fn assert_coach_slot_list_contract(status: StatusCode, body: &Value) {
    support::Contract::load("admin-web").assert_response("get", "/coaches/me/slots", status, body);
}

#[tokio::test]
async fn coach_lists_own_slots_oldest_first_including_ended_ones_with_whether_booked() {
    // スロット 5 は終わった枠（現在時刻の 2 日前）、20 は別のコーチの枠
    let ended = Slot::restore(
        SlotId::from_u128(5),
        COACH,
        Sport::Tennis,
        SystemTime::UNIX_EPOCH + NOW - Duration::from_secs(48 * 3600),
        SystemTime::UNIX_EPOCH + NOW - Duration::from_secs(47 * 3600),
        SlotStatus::Open,
        domain::scheduling::SlotSeats::default(),
    )
    .unwrap();
    let other_coach_slot = Slot::restore(
        SlotId::from_u128(20),
        AccountId::from_u128(8),
        Sport::Tennis,
        nov1(20),
        nov1(21),
        SlotStatus::Open,
        domain::scheduling::SlotSeats::default(),
    )
    .unwrap();
    let app = app_with([ended, other_coach_slot]);
    // 10 は確定、11 は未確定、12 はキャンセル済みの予約だけ、13（閉じた枠）は予約なし
    let confirmed = create(&app.router, STUDENT, 10, true).await;
    let (status, body) = post_confirm(&app.router, Some(STUDENT), &confirmed).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    start_monthly(&app).await;
    create(&app.router, OTHER_STUDENT, 11, false).await;
    let cancelled = create(&app.router, STUDENT, 12, false).await;
    let (status, body) = post_cancel(&app.router, Some(STUDENT), &cancelled, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    create(&app.router, STUDENT, 20, false).await;
    let analytics = app.analytics.events().len();
    let events = app.events.events().len();

    let (status, body) = get_my_coach_slots(&app.router, Some(COACH_TOKEN)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_coach_slot_list_contract(status, &body);
    let items = body["slots"].as_array().unwrap();
    let listed: Vec<(&str, &str, bool)> = items
        .iter()
        .map(|item| {
            (
                item["slot"]["slot_id"].as_str().unwrap(),
                item["slot"]["status"].as_str().unwrap(),
                item["has_active_booking"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            (slot_id(5).as_str(), "open", false),
            (slot_id(10).as_str(), "booked", true),
            (slot_id(11).as_str(), "open", true),
            (slot_id(12).as_str(), "open", false),
            (slot_id(13).as_str(), "closed", false),
        ],
        "開始時刻の古い順で、別のコーチの枠は出ない"
    );
    assert_eq!(
        items[1],
        json!({
            "slot": {
                "slot_id": slot_id(10),
                "coach_id": account_id_uuid::format(COACH),
                "sport": "tennis",
                "starts_at": "2026-11-01T10:00:00Z",
                "ends_at": "2026-11-01T11:00:00Z",
                "status": "booked",
                "capacity": 1,
                "remaining_seats": 0,
                "lesson_menu": null,
            },
            "has_active_booking": true,
        })
    );
    // 照会では何も発火しない
    assert_eq!(app.analytics.events().len(), analytics);
    assert_eq!(app.events.events().len(), events);
}

#[tokio::test]
async fn coach_slots_carry_the_lesson_menu_bound_to_each_slot() {
    use application::catalog::{LessonMenuRepository, lesson_menu_id_uuid};
    use domain::catalog::{
        LessonDuration, LessonFormat, LessonMenu, LessonMenuContent, LessonMenuDescription,
        LessonMenuId, LessonMenuName,
    };

    // スロット 30 は公開中でなくなったメニュー 50 に、31 は catalog にないメニュー 51 に結びついている
    let bound = |id, menu| {
        slot(id, SlotStatus::Open).with_restored_lesson_menu(Some(LessonMenuId::from_u128(menu)))
    };
    let app = app_with([bound(30, 50), bound(31, 51)]);
    app.lesson_menus
        .insert(LessonMenu::restore(
            LessonMenuId::from_u128(50),
            COACH,
            LessonMenuContent {
                sport: Sport::Tennis,
                format: LessonFormat::Live(LessonDuration::from_minutes(60).unwrap()),
                name: LessonMenuName::new("フォア改善").unwrap(),
                description: LessonMenuDescription::default(),
            },
            false,
            nov1(0),
        ))
        .await
        .unwrap();

    let (status, body) = get_my_coach_slots(&app.router, Some(COACH_TOKEN)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_coach_slot_list_contract(status, &body);
    let menus: Vec<(&str, &Value)> = body["slots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            (
                item["slot"]["slot_id"].as_str().unwrap(),
                &item["slot"]["lesson_menu"],
            )
        })
        .collect();
    let menu = json!({
        "lesson_menu_id": lesson_menu_id_uuid::format(LessonMenuId::from_u128(50)),
        "name": "フォア改善",
        "duration_minutes": 60,
    });
    assert_eq!(
        menus,
        [
            (slot_id(10).as_str(), &Value::Null),
            (slot_id(11).as_str(), &Value::Null),
            (slot_id(12).as_str(), &Value::Null),
            (slot_id(13).as_str(), &Value::Null),
            (slot_id(30).as_str(), &menu),
            (slot_id(31).as_str(), &Value::Null),
        ],
        "コーチには非公開のメニューも載せ、メニューのない枠と catalog にないメニューは null"
    );

    // 予約の一覧の枠には載せない
    create(&app.router, STUDENT, 30, false).await;
    let (status, body) = get_my_coach_bookings(&app.router, Some(COACH_TOKEN)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body["bookings"][0]["slot"].get("lesson_menu").is_none(),
        "{body}"
    );
}

#[tokio::test]
async fn bookings_carry_the_lesson_menu_of_the_time_of_booking() {
    use application::catalog::{LessonMenuRepository, lesson_menu_id_uuid};
    use domain::catalog::{
        LessonDuration, LessonFormat, LessonMenu, LessonMenuContent, LessonMenuId, LessonMenuName,
    };

    let menu = |id, name: &str, is_published| {
        LessonMenu::restore(
            LessonMenuId::from_u128(id),
            COACH,
            LessonMenuContent {
                sport: Sport::Tennis,
                format: LessonFormat::Live(LessonDuration::from_minutes(60).unwrap()),
                name: LessonMenuName::new(name).unwrap(),
                description: domain::catalog::LessonMenuDescription::default(),
            },
            is_published,
            nov1(0),
        )
    };
    // スロット 30 は公開中のメニュー 50 に、31 は非公開のメニュー 51 に結びついている
    let bound = |id, menu| {
        slot(id, SlotStatus::Open).with_restored_lesson_menu(Some(LessonMenuId::from_u128(menu)))
    };
    let app = app_with_monthly([bound(30, 50), bound(31, 51)]);
    register_coach(&app).await;
    register_student(&app).await;
    app.lesson_menus
        .insert(menu(50, "フォア改善", true))
        .await
        .unwrap();
    app.lesson_menus
        .insert(menu(51, "非公開", false))
        .await
        .unwrap();
    let copy = json!({
        "lesson_menu_id": lesson_menu_id_uuid::format(LessonMenuId::from_u128(50)),
        "name": "フォア改善",
        "duration_minutes": 60,
    });

    // 作成の応答に予約した時点のメニューを載せ、公開中でないメニューとメニューのない枠は null（予約は断らない）
    let (status, created) = post_bookings(&app.router, Some(STUDENT), booking(30, false)).await;
    assert_create_contract(status, &created);
    assert_eq!(created["lesson_menu"], copy);
    for slot in [31, 10] {
        let (status, body) = post_bookings(&app.router, Some(STUDENT), booking(slot, false)).await;
        assert_create_contract(status, &body);
        assert_eq!(body["lesson_menu"], Value::Null, "スロット {slot}");
    }
    let (status, confirmed) = post_confirm(
        &app.router,
        Some(STUDENT),
        created["booking_id"].as_str().unwrap(),
    )
    .await;
    assert_confirm_contract(status, &confirmed);
    assert_eq!(confirmed["lesson_menu"], copy);

    // 予約した後にメニューを直しても、予約の一覧は予約した時点のまま
    app.lesson_menus
        .update(menu(50, "直した名前", true))
        .await
        .unwrap();

    let (status, mine) = get_my_bookings(&app.router, Some(STUDENT)).await;
    assert_eq!(status, StatusCode::OK, "{mine}");
    assert_list_contract(status, &mine);
    let (status, of_coach) = get_my_coach_bookings(&app.router, Some(COACH_TOKEN)).await;
    assert_eq!(status, StatusCode::OK, "{of_coach}");
    assert_coach_list_contract(status, &of_coach);
    for body in [&mine, &of_coach] {
        let mut menus: Vec<(&str, &Value)> = body["bookings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| {
                assert!(item["slot"].get("lesson_menu").is_none(), "{item}");
                (
                    item["slot"]["slot_id"].as_str().unwrap(),
                    &item["booking"]["lesson_menu"],
                )
            })
            .collect();
        menus.sort_by_key(|(slot, _)| *slot);
        assert_eq!(
            menus,
            [
                (slot_id(10).as_str(), &Value::Null),
                (slot_id(30).as_str(), &copy),
                (slot_id(31).as_str(), &Value::Null),
            ]
        );
    }
}

#[tokio::test]
async fn coach_narrows_own_slots_to_days_starting_from_from_to_to_in_japan_time() {
    // 現在は日本時間の 10 月 26 日 9 時。スロット 5 は 10 月 24 日（日本時間）に始まった枠、15 は 11 月 2 日 0 時
    // （日本時間）に始まる枠。10〜13 は 11 月 1 日の 19〜22 時（日本時間）
    let ended = Slot::restore(
        SlotId::from_u128(5),
        COACH,
        Sport::Tennis,
        SystemTime::UNIX_EPOCH + NOW - Duration::from_secs(48 * 3600),
        SystemTime::UNIX_EPOCH + NOW - Duration::from_secs(47 * 3600),
        SlotStatus::Open,
        domain::scheduling::SlotSeats::default(),
    )
    .unwrap();
    let app = app_with([ended, slot(15, SlotStatus::Open)]);
    let ids = |body: &Value| -> Vec<String> {
        body["slots"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["slot"]["slot_id"].as_str().unwrap().to_string())
            .collect()
    };
    let expect = |ids: &[u128]| -> Vec<String> { ids.iter().map(|&id| slot_id(id)).collect() };
    for (query, expected) in [
        // 省けば今までどおりすべて
        ("", expect(&[5, 10, 11, 12, 13, 15])),
        ("?from=2026-11-01&to=2026-11-01", expect(&[10, 11, 12, 13])),
        // to を省けば from から 7 日目まで
        ("?from=2026-11-02", expect(&[15])),
        ("?from=2026-10-24", expect(&[5])),
        // from を省けば今日（10 月 26 日）から
        ("?to=2026-11-02", expect(&[10, 11, 12, 13, 15])),
        // 期間に枠がなければ空の配列
        ("?from=2026-12-01&to=2026-12-31", expect(&[])),
    ] {
        let (status, body) = get_my_coach_slots_with(&app.router, Some(COACH_TOKEN), query).await;
        assert_eq!(status, StatusCode::OK, "{query}: {body}");
        assert_coach_slot_list_contract(status, &body);
        assert_eq!(ids(&body), expected, "{query}");
    }
}

#[tokio::test]
async fn coach_slots_with_invalid_days_are_422_like_the_bookings_list() {
    let app = app();
    for (query, message) in [
        (
            "?from=2026-11-02&to=2026-11-01",
            "to は from と同じ日か、それより後の日付にする",
        ),
        // 省いた from は今日（10 月 26 日）
        (
            "?to=2026-10-25",
            "to は from と同じ日か、それより後の日付にする",
        ),
        // 11 月 1 日〜12 月 2 日は 32 日
        (
            "?from=2026-11-01&to=2026-12-02",
            "from から to までは 31 日まで",
        ),
        ("?from=2026-11-31", "from は YYYY-MM-DD の日付でない"),
        ("?from=", "from は YYYY-MM-DD の日付でない"),
        ("?to=tomorrow", "to は YYYY-MM-DD の日付でない"),
    ] {
        let (status, body) = get_my_coach_slots_with(&app.router, Some(COACH_TOKEN), query).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{query}: {body}");
        assert_coach_slot_list_contract(status, &body);
        assert_eq!(body["code"], "validation_failed", "{query}");
        assert_eq!(body["message"], message, "{query}");
    }
    // 31 日までは読める
    let (status, body) = get_my_coach_slots_with(
        &app.router,
        Some(COACH_TOKEN),
        "?from=2026-11-01&to=2026-12-01",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn coach_without_slots_gets_an_empty_slot_list() {
    let app = app();
    let (status, body) = get_my_coach_slots(&app.router, Some("coach:8")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_coach_slot_list_contract(status, &body);
    assert_eq!(body, json!({ "slots": [] }));
}

#[tokio::test]
async fn only_authenticated_coaches_can_list_their_slots() {
    let app = app();
    for token in [STUDENT, "headquarters:5"] {
        let (status, body) = get_my_coach_slots(&app.router, Some(token)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{token}: {body}");
        assert_coach_slot_list_contract(status, &body);
        assert_eq!(body["code"], "forbidden");
    }
    for token in [None, Some("unknown")] {
        let (status, body) = get_my_coach_slots(&app.router, token).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{token:?}: {body}");
        assert_coach_slot_list_contract(status, &body);
    }
}

// --- POST /bookings/{booking_id}/cancel: 任意の本文（理由 `cancel_reason`・一言 `cancel_reason_note`。tk-111）---
//
// 本文は任意で、Content-Type も見ない（契約 `CancelBookingRequest`）。生徒が付けられる 5 つの理由と、`other` のときだけの
// 500 字までの一言を受けて予約に残す。理由はキャンセルの成否・`consumes_quota`・`BookingCancelled`・`booking.cancelled` に効かない。
// 付けられない値・読めない本文は 422 `validation_failed` で、予約はそのまま・席も戻らず・イベントも出ない。
// 字数は `domain::scheduling::BookingCancelReasonNote`（前後の空白を除いた Unicode の文字数）に従う。

/// 本文 `body`（生の文字列）を、Content-Type `content_type`（無ければ付けない）で `POST /bookings/{id}/cancel` する。
async fn post_cancel_raw(
    router: &Router,
    booking_id: &str,
    content_type: Option<&str>,
    body: &str,
) -> (StatusCode, Value) {
    let mut request = Request::post(format!("/bookings/{booking_id}/cancel"))
        .header(header::AUTHORIZATION, format!("Bearer {STUDENT}"));
    if let Some(content_type) = content_type {
        request = request.header(header::CONTENT_TYPE, content_type);
    }
    send(router, request.body(Body::from(body.to_string())).unwrap()).await
}

/// 開始の 23 時間前（月額の生徒なので回数を消費する）の確定済みの予約。
async fn confirmed_booking_23h_before() -> (App, String) {
    let app = app_with_monthly([slot_starting_in(23, 23)]);
    let booking_id = create(&app.router, STUDENT, 23, false).await;
    let (status, body) = post_confirm(&app.router, Some(STUDENT), &booking_id).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    (app, booking_id)
}

/// 予約 `booking_id`（1 件だけのはず）の今の姿。
fn stored_booking(app: &App, booking_id: &str) -> domain::scheduling::Booking {
    let id = booking_id_uuid::parse(booking_id).unwrap();
    app.bookings
        .all()
        .into_iter()
        .find(|booking| booking.id() == id)
        .unwrap_or_else(|| panic!("予約 {booking_id} がない"))
}

/// キャンセルの結果のうち、答えの有無で変わってはいけないもの（`event_id` は毎回違うので入れない）。
#[derive(Debug, PartialEq)]
struct CancelOutcome {
    status: String,
    cancelled_at: Value,
    slot: SlotStatus,
    domain_events: Vec<(&'static str, Option<bool>)>,
    /// 行動イベントの名前と `booking.cancelled` の `hours_before_start`（予約の ID は毎回違うので入れない）
    analytics: Vec<(&'static str, Option<i64>)>,
}

fn cancel_outcome(app: &App, body: &Value, slot: u128) -> CancelOutcome {
    CancelOutcome {
        status: body["status"].as_str().unwrap().to_string(),
        cancelled_at: body["cancelled_at"].clone(),
        slot: slot_status(app, slot),
        domain_events: app
            .events
            .events()
            .iter()
            .map(|event| match event {
                DomainEvent::BookingCancelled { consumes_quota, .. } => {
                    (event.name(), Some(*consumes_quota))
                }
                _ => (event.name(), None),
            })
            .collect(),
        analytics: app
            .analytics
            .events()
            .iter()
            .map(|event| match event {
                AnalyticsEvent::BookingCancelled {
                    hours_before_start, ..
                } => (event.name(), Some(*hours_before_start)),
                _ => (event.name(), None),
            })
            .collect(),
    }
}

/// 答えが残っていないこと（理由も一言も無い）。
fn assert_no_answer(app: &App, booking_id: &str) {
    let booking = stored_booking(app, booking_id);
    assert_eq!(booking.cancel_reason(), None, "{booking:?}");
    assert_eq!(booking.cancel_reason_note(), None, "{booking:?}");
}

#[tokio::test]
async fn cancelling_without_an_answer_gives_the_same_result_however_the_body_is_left_out() {
    // 本文なし・Content-Type なし／本文なし・JSON／空の本文・JSON／`{}`／Content-Type なしの `{}`／空白だけの本文
    let (baseline_app, id) = confirmed_booking_23h_before().await;
    let (status, body) = post_cancel(&baseline_app.router, Some(STUDENT), &id, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_cancel_contract(status, &body);
    let baseline = cancel_outcome(&baseline_app, &body, 23);
    assert_eq!(baseline.status, "cancelled");
    assert_eq!(baseline.cancelled_at, "2026-10-26T00:00:00Z");
    assert_eq!(baseline.slot, SlotStatus::Open);
    assert_eq!(
        baseline.domain_events,
        [("BookingConfirmed", None), ("BookingCancelled", Some(true))]
    );
    assert_no_answer(&baseline_app, &id);

    for (content_type, raw) in [
        (None, ""),
        (Some("application/json"), ""),
        (Some("application/json"), "{}"),
        (None, "{}"),
        (Some("application/json"), " \n"),
        (Some("text/plain"), "{}"),
    ] {
        let (app, id) = confirmed_booking_23h_before().await;
        let (status, body) = post_cancel_raw(&app.router, &id, content_type, raw).await;
        assert_eq!(status, StatusCode::OK, "{content_type:?} {raw:?}: {body}");
        assert_cancel_contract(status, &body);
        assert_eq!(
            cancel_outcome(&app, &body, 23),
            baseline,
            "{content_type:?} {raw:?}"
        );
        assert_no_answer(&app, &id);
    }
}

#[tokio::test]
async fn cancelling_with_only_the_deprecated_reason_succeeds_and_keeps_nothing() {
    let (baseline_app, id) = confirmed_booking_23h_before().await;
    let (status, body) = post_cancel(&baseline_app.router, Some(STUDENT), &id, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let baseline = cancel_outcome(&baseline_app, &body, 23);

    let (app, id) = confirmed_booking_23h_before().await;
    let (status, body) = post_cancel(
        &app.router,
        Some(STUDENT),
        &id,
        Some(json!({ "reason": "都合が悪くなった" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_cancel_contract(status, &body);
    assert_eq!(cancel_outcome(&app, &body, 23), baseline);
    assert_no_answer(&app, &id);
}

#[tokio::test]
async fn each_of_the_five_reasons_is_kept_on_the_booking() {
    use domain::scheduling::BookingCancelReason as Reason;
    for (wire, expected) in [
        ("schedule_conflict", Reason::ScheduleConflict),
        ("illness_or_injury", Reason::IllnessOrInjury),
        ("coach_mismatch", Reason::CoachMismatch),
        ("app_trouble", Reason::AppTrouble),
        ("other", Reason::Other),
    ] {
        let (app, id) = confirmed_booking_23h_before().await;
        let (status, body) = post_cancel(
            &app.router,
            Some(STUDENT),
            &id,
            Some(json!({ "cancel_reason": wire })),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{wire}: {body}");
        assert_cancel_contract(status, &body);
        assert_eq!(body["status"], "cancelled", "{wire}");
        assert!(
            body.get("cancel_reason").is_none() && body.get("cancel_reason_note").is_none(),
            "生徒への応答に理由も一言も載せない: {body}"
        );
        let booking = stored_booking(&app, &id);
        assert_eq!(booking.cancel_reason(), Some(expected), "{wire}");
        assert_eq!(booking.cancel_reason_note(), None, "{wire}");
    }
}

#[tokio::test]
async fn other_with_a_note_keeps_the_trimmed_note() {
    let (app, id) = confirmed_booking_23h_before().await;
    let (status, body) = post_cancel(
        &app.router,
        Some(STUDENT),
        &id,
        Some(json!({ "cancel_reason": "other", "cancel_reason_note": "  引っ越しで通えなくなりました\n" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_cancel_contract(status, &body);
    let booking = stored_booking(&app, &id);
    assert_eq!(
        booking.cancel_reason(),
        Some(domain::scheduling::BookingCancelReason::Other)
    );
    assert_eq!(
        booking.cancel_reason_note().map(|note| note.as_str()),
        Some("引っ越しで通えなくなりました")
    );
}

#[tokio::test]
async fn the_answer_is_read_even_without_a_content_type() {
    // axum の `Json` の取り出し（Content-Type を要る）に頼らない
    let (app, id) = confirmed_booking_23h_before().await;
    let (status, body) = post_cancel_raw(
        &app.router,
        &id,
        None,
        r#"{"cancel_reason":"other","cancel_reason_note":"一言"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let booking = stored_booking(&app, &id);
    assert_eq!(
        booking.cancel_reason(),
        Some(domain::scheduling::BookingCancelReason::Other)
    );
    assert_eq!(
        booking.cancel_reason_note().map(|note| note.as_str()),
        Some("一言")
    );
}

#[tokio::test]
async fn a_blank_note_is_accepted_and_kept_as_no_note() {
    use domain::scheduling::BookingCancelReason as Reason;
    // `other` の空白だけの一言も、`other` でない理由の空白だけの一言も 422 にしない
    for (reason, expected) in [
        ("other", Reason::Other),
        ("schedule_conflict", Reason::ScheduleConflict),
    ] {
        for note in ["", "   ", " \n\t　"] {
            let (app, id) = confirmed_booking_23h_before().await;
            let (status, body) = post_cancel(
                &app.router,
                Some(STUDENT),
                &id,
                Some(json!({ "cancel_reason": reason, "cancel_reason_note": note })),
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{reason} {note:?}: {body}");
            assert_cancel_contract(status, &body);
            let booking = stored_booking(&app, &id);
            assert_eq!(booking.cancel_reason(), Some(expected), "{reason} {note:?}");
            assert_eq!(booking.cancel_reason_note(), None, "{reason} {note:?}");
        }
    }
}

#[tokio::test]
async fn a_note_of_500_chars_is_accepted_and_501_is_422() {
    let max = domain::scheduling::BookingCancelReasonNote::MAX_CHARS;
    assert_eq!(max, 500, "契約の maxLength と同じ");

    // 500 字（日本語。バイトではなく文字で数える）。前後の空白は数えない
    let (app, id) = confirmed_booking_23h_before().await;
    let note = format!("  {}  ", "あ".repeat(max));
    let (status, body) = post_cancel(
        &app.router,
        Some(STUDENT),
        &id,
        Some(json!({ "cancel_reason": "other", "cancel_reason_note": note })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        stored_booking(&app, &id)
            .cancel_reason_note()
            .map(|note| note.as_str().chars().count()),
        Some(max)
    );

    // 501 字
    let (app, id) = confirmed_booking_23h_before().await;
    let (status, body) = post_cancel(
        &app.router,
        Some(STUDENT),
        &id,
        Some(json!({ "cancel_reason": "other", "cancel_reason_note": "あ".repeat(max + 1) })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_cancel_contract(status, &body);
    assert_eq!(body["code"], "validation_failed");
    assert_untouched_after_422(&app, &id);
}

/// 422 のあと、予約が確定のまま・席が戻らず・イベントが出ていないこと。
fn assert_untouched_after_422(app: &App, booking_id: &str) {
    let booking = stored_booking(app, booking_id);
    assert_eq!(
        booking.status(),
        domain::scheduling::BookingStatus::Confirmed
    );
    assert_eq!(booking.cancelled_at(), None);
    assert_no_answer(app, booking_id);
    assert_eq!(slot_status(app, 23), SlotStatus::Booked, "席が戻らない");
    assert_eq!(
        app.events
            .events()
            .iter()
            .map(DomainEvent::name)
            .collect::<Vec<_>>(),
        ["BookingConfirmed"],
        "BookingCancelled を出さない"
    );
    assert!(
        app.analytics
            .events()
            .iter()
            .all(|event| event.name() != "booking.cancelled"),
        "booking.cancelled を出さない"
    );
}

#[tokio::test]
async fn an_answer_that_students_cannot_give_is_422_and_nothing_is_cancelled() {
    let long_note = "あ".repeat(501);
    // (Content-Type, 本文)
    let cases: Vec<(Option<&str>, String)> = vec![
        // 生徒が付けられない理由・知らない値
        (
            Some("application/json"),
            r#"{"cancel_reason":"coach_leave"}"#.into(),
        ),
        (
            Some("application/json"),
            r#"{"cancel_reason":"unknown"}"#.into(),
        ),
        (Some("application/json"), r#"{"cancel_reason":""}"#.into()),
        (
            Some("application/json"),
            r#"{"cancel_reason":"OTHER"}"#.into(),
        ),
        // `other` 以外への一言（理由が無いときも）
        (
            Some("application/json"),
            r#"{"cancel_reason":"schedule_conflict","cancel_reason_note":"一言"}"#.into(),
        ),
        (
            Some("application/json"),
            r#"{"cancel_reason":"app_trouble","cancel_reason_note":"一言"}"#.into(),
        ),
        (
            Some("application/json"),
            r#"{"cancel_reason_note":"一言"}"#.into(),
        ),
        // 501 字の一言
        (
            Some("application/json"),
            format!(r#"{{"cancel_reason":"other","cancel_reason_note":"{long_note}"}}"#),
        ),
        // 読めない JSON（Content-Type が無くても同じ）
        (Some("application/json"), "{".into()),
        (Some("application/json"), "not json".into()),
        (None, "{".into()),
        (
            Some("application/json"),
            r#"{"cancel_reason":"other""#.into(),
        ),
        // 型の違う値
        (Some("application/json"), r#"{"cancel_reason":1}"#.into()),
        (
            Some("application/json"),
            r#"{"cancel_reason":["other"]}"#.into(),
        ),
        (Some("application/json"), r#"{"cancel_reason":true}"#.into()),
        (
            Some("application/json"),
            r#"{"cancel_reason":"other","cancel_reason_note":3}"#.into(),
        ),
        (
            Some("application/json"),
            r#"{"cancel_reason":"other","cancel_reason_note":["一言"]}"#.into(),
        ),
        (Some("application/json"), "[]".into()),
        (Some("application/json"), r#""other""#.into()),
    ];
    for (content_type, raw) in cases {
        let (app, id) = confirmed_booking_23h_before().await;
        let shown: String = raw.chars().take(60).collect();
        let (status, body) = post_cancel_raw(&app.router, &id, content_type, &raw).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{content_type:?} {shown}: {body}"
        );
        assert_cancel_contract(status, &body);
        assert_eq!(body["code"], "validation_failed", "{shown}");
        assert_untouched_after_422(&app, &id);

        // 422 のあとも、答えなしでならキャンセルできる（予約が壊れていない）
        let (status, body) = post_cancel(&app.router, Some(STUDENT), &id, None).await;
        assert_eq!(status, StatusCode::OK, "{shown}: {body}");
    }
}

#[tokio::test]
async fn a_pending_booking_is_not_cancelled_by_an_unreadable_answer() {
    let app = app_with([slot_starting_in(23, 23)]);
    let id = create(&app.router, STUDENT, 23, true).await;
    for raw in [r#"{"cancel_reason":"coach_leave"}"#, "{"] {
        let (status, body) = post_cancel_raw(&app.router, &id, Some("application/json"), raw).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{raw}: {body}");
        assert_eq!(body["code"], "validation_failed");
    }
    let booking = stored_booking(&app, &id);
    assert_eq!(booking.status(), domain::scheduling::BookingStatus::Pending);
    assert_eq!(booking.cancelled_at(), None);
    assert!(app.events.events().is_empty(), "イベントを出さない");
    assert!(
        app.analytics
            .events()
            .iter()
            .all(|event| event.name() != "booking.cancelled")
    );
}

#[tokio::test]
async fn an_unreadable_answer_is_422_for_the_student_and_401_without_a_token() {
    let (app, id) = confirmed_booking_23h_before().await;
    let (status, body) = post_cancel_raw(
        &app.router,
        &id,
        Some("application/json"),
        r#"{"cancel_reason":"coach_leave"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_untouched_after_422(&app, &id);

    // 認証がなければ今までどおり 401（本文より先）
    let (status, _) = send(
        &app.router,
        Request::post(format!("/bookings/{id}/cancel"))
            .body(Body::from("{"))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_answer_does_not_change_consumes_quota_or_the_events() {
    // 回数を消費する（23 時間前・月額）と消費しない（25 時間前）の両方で、答えの有無で結果もイベントの中身も変わらない
    for (hours, consumes) in [(23u64, true), (25, false)] {
        let setup = || async {
            let app = app_with_monthly([slot_starting_in(23, hours)]);
            let id = create(&app.router, STUDENT, 23, false).await;
            post_confirm(&app.router, Some(STUDENT), &id).await;
            (app, id)
        };
        let (baseline_app, id) = setup().await;
        let (status, body) = post_cancel(&baseline_app.router, Some(STUDENT), &id, None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let baseline = cancel_outcome(&baseline_app, &body, 23);
        assert_eq!(
            baseline.domain_events.last(),
            Some(&("BookingCancelled", Some(consumes))),
            "前提: {hours} 時間前の consumes_quota"
        );

        for answer in [
            json!({ "cancel_reason": "schedule_conflict" }),
            json!({ "cancel_reason": "illness_or_injury" }),
            json!({ "cancel_reason": "coach_mismatch" }),
            json!({ "cancel_reason": "app_trouble" }),
            json!({ "cancel_reason": "other" }),
            json!({ "cancel_reason": "other", "cancel_reason_note": "一言" }),
        ] {
            let (app, id) = setup().await;
            let (status, body) =
                post_cancel(&app.router, Some(STUDENT), &id, Some(answer.clone())).await;
            assert_eq!(status, StatusCode::OK, "{answer}: {body}");
            assert_eq!(
                cancel_outcome(&app, &body, 23),
                baseline,
                "{hours} 時間前 {answer}: 答えは結果にもイベントにも効かない"
            );
            assert!(
                stored_booking(&app, &id).cancel_reason().is_some(),
                "{answer}: 答えは残る"
            );
        }
    }
}
