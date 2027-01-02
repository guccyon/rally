//! 組み立て用のクレート（composition root）。interface のルーターに、ポートの実装を渡す。
//!
//! interface と infra の両方に依存してよいのはこのクレートだけ（docs/adr/0003-backend-layers.md の決定 5）。

// 配信先の選択は seed と共有するので infra に置き、ここでは同じ名前で公開し続ける
pub use infra::AnalyticsDestination;
// 通話基盤の選択は配信先の選択と同じく infra に置き、ここでも公開する
pub use infra::{UnknownVideoCallProvider, VideoCallBackend};
// アクセストークンの選択も infra に置き（staging でトークンを作る seed の `access-token` と共有）、ここでも公開する
pub use infra::{AccessTokenBackend, AccessTokenConfigError, InvalidSigningKey};

mod app;
mod assembly;
mod features;
mod ports;

pub use app::{App, LESSON_REMINDER_INTERVAL};

use application::{
    analytics::AnalyticsSink,
    async_lesson::VideoRepository,
    catalog::LessonMenuRepository,
    clock::{Clock, SystemClock},
    entitlement::{EntitlementRepository, LiveLessonQuotaSubscriber},
    identity::{
        AccountRepository, LoginCodeRepository, LoginCodeSender, TokenIssuer, TokenVerifier,
    },
    in_memory::{
        InMemoryAccountRepository, InMemoryAnnouncementDraftRepository,
        InMemoryAnnouncementRepository, InMemoryBookingLatenessRepository,
        InMemoryBookingLessonGoalRepository, InMemoryBookingPracticeRepository,
        InMemoryBookingRepository, InMemoryCoachAcceptanceRepository,
        InMemoryCoachReplyPhraseRepository, InMemoryCoachStudentLookup,
        InMemoryCoachStudentNoteRepository, InMemoryCoachTimeOffNoticeRepository,
        InMemoryEntitlementRepository, InMemoryFavoriteCoachRepository,
        InMemoryLessonCompletionRepository, InMemoryLessonMenuRepository,
        InMemoryLessonReviewRepository, InMemoryLiveLessonSessionRepository,
        InMemoryMessageThreadRepository, InMemoryNotificationRepository,
        InMemoryNotificationSettingsRepository, InMemorySlotRepository, InMemoryVideoRepository,
        RecordingAnalyticsSink,
    },
    lesson::LessonCompletionRepository,
    live_lesson::{LiveLessonSessionRepository, VideoCallProvider},
    matching::{CoachStudentLookup, CoachStudentNoteRepository, FavoriteCoachRepository},
    messaging::{CoachReplyPhraseRepository, MessageThreadRepository, MessageThreadSubscriber},
    notification::{
        AnnouncementDraftRepository, AnnouncementRepository, NotificationRepository,
        NotificationSettingsRepository, PushNotificationSubscriber, PushSender,
        SendLessonReminders,
    },
    profile::CoachProfileRepository,
    review::LessonReviewRepository,
    scheduling::{
        BookingLatenessRepository, BookingLessonGoalRepository, BookingPracticeRepository,
        BookingRepository, CoachAcceptanceRepository, CoachLeaveRepository,
        CoachTimeOffNoticeRepository, SchedulingLessonReminderTargetLookup, SlotRepository,
    },
};
use axum::Router;
use infra::{
    InMemoryDomainEventBus, MockLoginCodeMailer, MockPushSender, PgAccountRepository,
    PgAnnouncementDraftRepository, PgAnnouncementRepository, PgBookingLatenessRepository,
    PgBookingLessonGoalRepository, PgBookingPracticeRepository, PgBookingRepository,
    PgCoachAcceptanceRepository, PgCoachReplyPhraseRepository, PgCoachStudentLookup,
    PgCoachStudentNoteRepository, PgCoachTimeOffNoticeRepository, PgEntitlementRepository,
    PgFavoriteCoachRepository, PgLessonCompletionRepository, PgLessonMenuRepository,
    PgLessonReviewRepository, PgLiveLessonSessionRepository, PgMessageThreadRepository,
    PgNotificationRepository, PgNotificationSettingsRepository, PgSlotRepository,
    PgVideoRepository,
};
use sqlx::PgPool;

use crate::assembly::Assembly;

/// HTTP のルーター（現在時刻は OS の時計）。組み立ては [`router_at`]。
pub fn router() -> Router {
    router_at(SystemClock)
}

/// 現在時刻を `clock` から読むルーター。アカウント・スロット・予約・受講権・通話セッションの保存先と
/// 行動トラッキングは当面インメモリ、アクセストークンは infra のモック（署名なし。署名付きにするのは
/// [`router_with_access_tokens`]）で組み立てる。
///
/// 境界間イベントは infra のインメモリのイベントバス（モック。標準出力にも書く）で発行し、entitlement の購読
/// （`LiveLessonQuotaSubscriber`）と messaging の購読（`MessageThreadSubscriber`）、notification の購読（`PushNotificationSubscriber`）につなぐ。予約の確定・キャンセルで
/// ビデオ通話の暦月の枠が動き、予約の確定は entitlement に枠が残っているかを問い合わせる（`EntitlementQuotaGate`）。
/// 予約の確定で、その生徒とコーチのチャットのスレッドが開く。動画の送付（`VideoReviewRequested`）と添削の返却
/// （`VideoReviewReturned`）では、そのスレッドに（なければ開いて）添削依頼・添削の返却のメッセージが足される。
/// 予約の確定で、生徒にプッシュ通知を送る（送り先の基盤は infra のモック `MockPushSender`）。受け取る人の通知の受け取り設定
/// （`GET` / `PUT /notification-settings/me`）でオフの種類は送らない。送る通知はオフの種類も含めてお知らせとして残し、
/// 生徒とコーチは自分のお知らせを一覧で読んで既読にできる（`GET /notifications/me`・`POST /notifications/me/read`）。受け取り設定と
/// お知らせの保存先も当面インメモリ。本部は生徒全員か、あるスポーツの生徒全員にお知らせを送り（`POST /announcements`）、
/// 送った記録を一覧で見る（`GET /announcements`）。受け取る生徒はアカウントの保存先から読み
/// （`ProfileAnnouncementRecipientLookup`）、生徒ごとにお知らせを残して、受け取り設定に従って同じ送り先にプッシュ通知を送る。
/// 送った記録の保存先も当面インメモリ。本部は送る前のお知らせを下書きとして残し（`/announcement-drafts`。保存先は当面
/// インメモリ）、下書きから送る（送るのは `POST /announcements` と同じ組み立てで、送ったら下書きを消す）。
///
/// チャットの送信は entitlement にその生徒がチャットを送ってよいか（月額は送り放題）を問い合わせて
/// （`EntitlementChatGate`。照会だけで回数を消費しない）組み立てる。スレッドの保存先も当面インメモリ。
///
/// 通話セッションの開始・終了は通話基盤のモック（既定の [`VideoCallBackend`]。Twilio Video 相当の `MockVideoCallProvider`。
/// 終了時に接続品質の指標を乱数で生成する）で組み立て、開始は scheduling の予約の保存先に予約を問い合わせる（`SchedulingBookingLookup`）。
///
/// 動画の送付は動画の保存先のモック（`MockVideoStorage`。固定の形のアップロード URL を返す）と AI の一次フィードバックの
/// モック（`MockAiFeedbackGenerator`。スポーツごとの決まった文を返す）で組み立て、送る前に entitlement に生徒が添削を
/// 依頼してよいかを問い合わせる（`EntitlementVideoReviewGate`。月額は送り放題、月額契約の前は体験として 1 本だけで、
/// 使い終えていれば 403 `video_review_not_entitled`）。体験として受け付けるときは、まだ受けていない体験予約を scheduling の
/// `CancelBooking` で解放する。体験の使用状況（月額の受講権・完了したレッスン・送った動画）は受講権・完了記録・動画の
/// 保存先から読み（`EntitlementTrialUsageLookup`）、体験予約の作成と自分の予約の一覧の `trial_available` も同じ照会を使う。
/// 添削の返却は
/// entitlement に着手してよいかを問い合わせて（`EntitlementReviewGate`。月額は常に通し、ゴルフは通さない）組み立てる。
/// 動画と添削の保存先は当面インメモリ。
///
/// レッスンの完了記録は、通話セッション・動画の保存先と同じ中身を読み（元の集約が完了記録を発行する。
/// docs/adr/0006）、完了記録の保存先も当面インメモリ。境界間イベント `LessonCompleted` は同じイベントバスで発行する
/// （billing・review の購読はまだない）。
///
/// スポーツごとの予約枠の需給（本部の `GET /slot-supply`）は予約の保存先から期間の枠と予約を読み、競技で絞るときは
/// コーチの提供スポーツをアカウントの保存先から読む（`GetSlotSupply`。`ProfileCoachAccountLookup`）。
/// 本部が見る予約の一覧（`GET /bookings`）も同じく予約の保存先から期間に開始する予約を読み、コーチと生徒の表示名を
/// アカウントの保存先から読んで添える（`ListBookings`。`ProfileCoachDisplayNameLookup`・`ProfileStudentDisplayNameLookup`）。
/// 競技で絞るときは予約の需給と同じくコーチの提供スポーツをアカウントの保存先から読む（`ProfileCoachAccountLookup`）。
/// 本部が見るキャンセルされた予約の一覧（`GET /bookings/cancelled`）は予約の保存先から期間にキャンセルした予約を読み、
/// 表示名を同じように添え、本部がキャンセルして理由の記録がない予約は同じ保存先からお休みの記録を読んで理由を戻す
/// （`ListCancelledBookings`。予約の保存先が `CoachLeaveRepository` を兼ねる）。競技で絞るときも予約の一覧と同じくコーチの提供スポーツを
/// アカウントの保存先から読む（`ProfileCoachAccountLookup`）。
/// 本部が見る生徒の一覧（`GET /students`）はアカウントの保存先から生徒を読み、受講権の契約種別と契約プランを受講権の
/// 保存先から（`EntitlementStudentContractLookup`）、最後に予約した時刻を予約の保存先から（`SchedulingStudentLastBookingLookup`）、
/// 直近 30 日の予約の数を同じく予約の保存先から時計の今の時刻で（`SchedulingStudentRecentBookingCountLookup`）読んで添え、コーチで絞るときはそのコーチを予約したことがある生徒を予約の保存先から（`SchedulingStudentCoachBookingLookup`）
/// 読む（identity は entitlement・scheduling の表を直接読まない）。
/// 本部が見る生徒 1 人の利用の様子（`GET /students/{student_id}/activity`）はアカウントの保存先から生徒の表示名を読み、
/// これからの予約とキャンセルの件数を予約の保存先から（`SchedulingStudentBookingActivityLookup`）、直近の受けたレッスンを
/// 完了記録の保存先から（`LessonStudentLessonHistoryLookup`）、コーチの表示名をアカウントの保存先から
/// （`ProfileCoachDisplayNameLookup`）読んで添える。
///
/// スロットの検索（`GET /slots`）と自分の予約の一覧（`GET /bookings/me`）は、出るコーチの表示名と自己紹介文をアカウントの保存先から読んで添える
/// （`ProfileCoachIntroductionLookup`。scheduling は profile を直接読まない）。コーチの自分の予約の一覧（`GET /coaches/me/bookings`）は
/// 予約した生徒の表示名を同じくアカウントの保存先から読んで添える（`ProfileStudentDisplayNameLookup`）。コーチに届いた動画の一覧
/// （`GET /coaches/me/videos`）も、動画を送った生徒の表示名を同じ実装で添える。生徒が送った動画の一覧（`GET /videos/me`）は、
/// 送り先のコーチの表示名をアカウントの保存先から読んで添える（`ProfileCoachDisplayNameLookup`）。本部が見るレッスンメニューの横断の一覧（`GET /lesson-menus`）も、作ったコーチの表示名を同じ実装で添える。コーチの自分の枠の一覧（`GET /coaches/me/slots`）は、
/// スロットの保存先から枠を、予約の保存先から枠に入った予約を読む（`ListCoachSlots`）。
/// 生徒が見るコーチの紹介（`GET /coaches/{coach_id}`）は、アカウントの保存先から表示名・自己紹介文・提供スポーツを読み、
/// お気に入りの保存先からその生徒のお気に入りかを読む（`GetCoachProfile`。`MatchingCoachFavoriteLookup`）。
/// 生徒のお気に入りのコーチ（`GET /favorite-coaches`・`PUT`・`DELETE /favorite-coaches/{coach_id}`）は、お気に入りの保存先
/// （当面インメモリ）に入れ・外し、一覧はコーチの表示名と提供スポーツをアカウントの保存先から、評価の件数と平均を評価の
/// 保存先から読んで添える（`ListFavoriteCoaches`）。コーチを探す一覧（`GET /coaches`）にも、お気に入りかを添える。
///
/// レッスンの評価（`POST /lesson-reviews`）は完了記録の保存先から評価するレッスンを読み（`LessonCompletionLookup`）、
/// 評価の保存先も当面インメモリ。コーチの評価の件数と平均（`GET /coaches/{coach_id}/review-summary`）と
/// 評価の一覧（`GET /coaches/{coach_id}/reviews`）は同じ保存先から読む。評価の一覧に添えるレッスンメニューは、
/// 完了記録の元（通話セッションに結び付いた予約・動画）が持つ写しを読む（`LessonCompletionMenuLookup`。予約は
/// `SchedulingBookingLookup` で読み、review は予約・動画を直接読まない）。本部が見る低い評価の一覧
/// （`GET /lesson-reviews/low`）も同じ保存先から読み、同じメニューの写しと、コーチ・生徒の表示名をアカウントの保存先から
/// （`ProfileCoachDisplayNameLookup`・`ProfileStudentDisplayNameLookup`）読んで添える。スポーツで絞るときは、評価した
/// レッスンのスポーツを完了記録の元（予約の枠・動画）から読む（`LessonCompletionSportLookup`）。
///
/// 生徒が受けたレッスンの一覧（`GET /lessons/completions/me`）は完了記録の保存先から生徒の完了したレッスンを読み、
/// メニューは評価の一覧と同じく完了記録の元が持つ写しを、コーチの表示名は `ProfileCoachDisplayNameLookup` で、評価を
/// 付けたかは評価の保存先から（`ReviewLessonCompletionReviewLookup`）読む（完了記録は profile・review を直接読まない）。
///
/// 生徒の次の操作（`GET /me/next-actions`。ADR 0010）は予約・通話セッション・動画・完了記録・受講権の保存先から本人の分を
/// 読んで domain の `NextAction::decide` で決め、コーチの表示名を `ProfileCoachDisplayNameLookup` で添える
/// （`GetMyNextActions`）。読むだけで、ビデオ通話の枠は消費しない。
///
/// 本部によるコーチの受付の停止・再開（`POST /coaches/{coach_id}/suspend`・`/resume`）は、コーチがいるかをアカウントの
/// 保存先に問い合わせ（`ProfileCoachIntroductionLookup`）、コーチの受付の保存先に書く（`SuspendCoach`・`ResumeCoach`）。
/// 受付の状態はスロットの検索と予約の作成が同じ中身を読み、コーチの一覧（`GET /coaches`）は scheduling に問い合わせて
/// 添える・除く（`SchedulingCoachAcceptanceLookup`）。インメモリの組み立てではスロットの保存先と中身を共有する。
///
/// レッスンのリマインド（確定した同期レッスンの予約の、開始の前日と 1 時間前の生徒とコーチへのお知らせ）は、ルーターと
/// 同じ保存先・時計・送り先で組み立てた定期の処理（[`App::lesson_reminders`]。`SendLessonReminders`）が作る。対象の予約は
/// 予約の保存先から読む（`SchedulingLessonReminderTargetLookup`）。ルーターだけを返すこの関数たちは定期の処理を捨てる
/// （`main` は [`app_with_access_tokens`]・[`app_with_postgres_and_access_tokens`] で両方を受け取って回す）。
///
/// 生徒のログイン（`POST /login-codes`・`POST /sessions`。ADR 0012）は、確認コードをアカウントの保存先に持ち（送り直しの待ち・
/// 期限・間違いの上限は domain の `LoginCodeChallenge`）、生徒のアカウントのメールアドレスにだけ、メールの送信のモック
/// （`MockLoginCodeMailer`。標準出力に書く）でコードを送る。
///
/// 保存先をすべて Postgres にした組み立ては [`router_with_postgres`]。
pub fn router_at<C>(clock: C) -> Router
where
    C: Clock + Clone + 'static,
{
    router_with_analytics(clock, RecordingAnalyticsSink::default())
}

/// [`router_at`] の行動イベントの配信先を `analytics` に替えたルーター（`main` は [`AnalyticsDestination`] で選ぶ）。
pub fn router_with_analytics<C, A>(clock: C, analytics: A) -> Router
where
    C: Clock + Clone + 'static,
    A: AnalyticsSink + Clone + 'static,
{
    router_with_video_call(clock, analytics, VideoCallBackend::default())
}

/// [`router_with_analytics`] の通話基盤を `video` に替えたルーター（`main` は [`VideoCallBackend`] で選ぶ）。
pub fn router_with_video_call<C, A, V>(clock: C, analytics: A, video: V) -> Router
where
    C: Clock + Clone + 'static,
    A: AnalyticsSink + Clone + 'static,
    V: VideoCallProvider + Clone + 'static,
{
    router_with_access_tokens(clock, analytics, video, AccessTokenBackend::default())
}

/// [`router_with_video_call`] のアクセストークンを `tokens` に替えたルーター。本部・コーチ・生徒のどの操作も、トークンの
/// 発行と検証に `tokens` を使う。
pub fn router_with_access_tokens<C, A, V, T>(clock: C, analytics: A, video: V, tokens: T) -> Router
where
    C: Clock + Clone + 'static,
    A: AnalyticsSink + Clone + 'static,
    V: VideoCallProvider + Clone + 'static,
    T: TokenIssuer + TokenVerifier + Clone + 'static,
{
    app_with_access_tokens(clock, analytics, video, tokens).router
}

/// [`router_with_access_tokens`] と、同じ保存先を読み書きするレッスンのリマインドの定期の処理（`DATABASE_URL` がないときの
/// `main` が [`AccessTokenBackend`] で選んだ `tokens` で使う）。
pub fn app_with_access_tokens<C, A, V, T>(clock: C, analytics: A, video: V, tokens: T) -> App
where
    C: Clock + Clone + 'static,
    A: AnalyticsSink + Clone + 'static,
    V: VideoCallProvider + Clone + 'static,
    T: TokenIssuer + TokenVerifier + Clone + 'static,
{
    compose(
        in_memory_repositories(),
        clock,
        analytics,
        MockPushSender::new(),
        video,
        tokens,
        MockLoginCodeMailer::new(),
    )
}

/// [`router_with_analytics`] のプッシュ通知の送り先を `push` に替えたルーター（テストが送った通知を読むのに使う）。
pub fn router_with_push_sender<C, A, P>(clock: C, analytics: A, push: P) -> Router
where
    C: Clock + Clone + 'static,
    A: AnalyticsSink + Clone + 'static,
    P: PushSender + Clone + 'static,
{
    compose(
        in_memory_repositories(),
        clock,
        analytics,
        push,
        VideoCallBackend::default(),
        AccessTokenBackend::default(),
        MockLoginCodeMailer::new(),
    )
    .router
}

/// [`router_with_analytics`] の生徒のログインの確認コードのメールの送り先を `mailer` に替えたルーター（テストが送ったコードを
/// 読むのに使う）。
pub fn router_with_login_code_mailer<C, A, O>(clock: C, analytics: A, mailer: O) -> Router
where
    C: Clock + Clone + 'static,
    A: AnalyticsSink + Clone + 'static,
    O: LoginCodeSender + Clone + 'static,
{
    compose(
        in_memory_repositories(),
        clock,
        analytics,
        MockPushSender::new(),
        VideoCallBackend::default(),
        AccessTokenBackend::default(),
        mailer,
    )
    .router
}

/// 保存先をすべてインメモリにした集約ごとの保存先。
#[allow(clippy::type_complexity)]
fn in_memory_repositories() -> Repositories<
    InMemoryAccountRepository,
    InMemorySlotRepository,
    InMemoryBookingRepository,
    InMemoryEntitlementRepository,
    InMemoryLiveLessonSessionRepository,
    InMemoryVideoRepository,
    InMemoryLessonCompletionRepository,
    InMemoryMessageThreadRepository,
    InMemoryLessonReviewRepository,
    InMemoryNotificationSettingsRepository,
    InMemoryNotificationRepository,
    InMemoryLessonMenuRepository,
    InMemoryCoachAcceptanceRepository,
    InMemoryFavoriteCoachRepository,
    InMemoryAnnouncementRepository,
    InMemoryAnnouncementDraftRepository,
    InMemoryCoachStudentNoteRepository,
    InMemoryCoachStudentLookup,
    InMemoryCoachReplyPhraseRepository,
    InMemoryBookingLessonGoalRepository,
    InMemoryBookingPracticeRepository,
    InMemoryBookingLatenessRepository,
    InMemoryCoachTimeOffNoticeRepository,
> {
    let slots = InMemorySlotRepository::default();
    let bookings = InMemoryBookingRepository::new(slots.clone());
    Repositories {
        coach_acceptances: slots.coach_acceptances(),
        accounts: InMemoryAccountRepository::default(),
        booking_lesson_goals: InMemoryBookingLessonGoalRepository::new(bookings.clone()),
        booking_practices: InMemoryBookingPracticeRepository::new(bookings.clone()),
        booking_latenesses: InMemoryBookingLatenessRepository::new(bookings.clone()),
        coach_time_off_notices: InMemoryCoachTimeOffNoticeRepository::default(),
        bookings,
        slots,
        entitlements: InMemoryEntitlementRepository::default(),
        sessions: InMemoryLiveLessonSessionRepository::default(),
        videos: InMemoryVideoRepository::default(),
        completions: InMemoryLessonCompletionRepository::default(),
        threads: InMemoryMessageThreadRepository::default(),
        reviews: InMemoryLessonReviewRepository::default(),
        notification_settings: InMemoryNotificationSettingsRepository::default(),
        notifications: InMemoryNotificationRepository::default(),
        lesson_menus: InMemoryLessonMenuRepository::default(),
        favorite_coaches: InMemoryFavoriteCoachRepository::default(),
        announcements: InMemoryAnnouncementRepository::default(),
        announcement_drafts: InMemoryAnnouncementDraftRepository::default(),
        coach_student_notes: InMemoryCoachStudentNoteRepository::default(),
        coach_students: InMemoryCoachStudentLookup::default(),
        coach_reply_phrases: InMemoryCoachReplyPhraseRepository::default(),
    }
}

/// 保存先をすべて infra の Postgres の実装にしたルーター（`pool` はマイグレーション `infra::MIGRATOR` を当てた DB）。
/// 保存先のほかは [`router_with_analytics`] と同じで、境界間イベントはインメモリのイベントバス、通話基盤・動画の
/// 保存先・プッシュ通知の送り先・アクセストークンは infra のモック。一周シナリオの E2E（`tests/it/walking_skeleton.rs`）が使う。
pub fn router_with_postgres<C, A>(pool: PgPool, clock: C, analytics: A) -> Router
where
    C: Clock + Clone + 'static,
    A: AnalyticsSink + Clone + 'static,
{
    router_with_postgres_and_video_call(pool, clock, analytics, VideoCallBackend::default())
}

/// [`router_with_postgres`] の通話基盤を `video` に替えたルーター（[`VideoCallBackend`] で選ぶ）。
pub fn router_with_postgres_and_video_call<C, A, V>(
    pool: PgPool,
    clock: C,
    analytics: A,
    video: V,
) -> Router
where
    C: Clock + Clone + 'static,
    A: AnalyticsSink + Clone + 'static,
    V: VideoCallProvider + Clone + 'static,
{
    router_with_postgres_and_access_tokens(
        pool,
        clock,
        analytics,
        video,
        AccessTokenBackend::default(),
    )
}

/// [`router_with_postgres_and_video_call`] のアクセストークンを `tokens` に替えたルーター（[`AccessTokenBackend`] で選ぶ。
/// `ACCESS_TOKEN_SIGNING_KEY` の鍵で署名付き）。
pub fn router_with_postgres_and_access_tokens<C, A, V, T>(
    pool: PgPool,
    clock: C,
    analytics: A,
    video: V,
    tokens: T,
) -> Router
where
    C: Clock + Clone + 'static,
    A: AnalyticsSink + Clone + 'static,
    V: VideoCallProvider + Clone + 'static,
    T: TokenIssuer + TokenVerifier + Clone + 'static,
{
    app_with_postgres_and_access_tokens(pool, clock, analytics, video, tokens).router
}

/// [`router_with_postgres_and_access_tokens`] と、同じ保存先を読み書きするレッスンのリマインドの定期の処理
/// （`DATABASE_URL` があるときの `main` が使う）。
pub fn app_with_postgres_and_access_tokens<C, A, V, T>(
    pool: PgPool,
    clock: C,
    analytics: A,
    video: V,
    tokens: T,
) -> App
where
    C: Clock + Clone + 'static,
    A: AnalyticsSink + Clone + 'static,
    V: VideoCallProvider + Clone + 'static,
    T: TokenIssuer + TokenVerifier + Clone + 'static,
{
    compose(
        Repositories {
            accounts: PgAccountRepository::new(pool.clone()),
            slots: PgSlotRepository::new(pool.clone()),
            bookings: PgBookingRepository::new(pool.clone()),
            entitlements: PgEntitlementRepository::new(pool.clone()),
            sessions: PgLiveLessonSessionRepository::new(pool.clone()),
            videos: PgVideoRepository::new(pool.clone()),
            completions: PgLessonCompletionRepository::new(pool.clone()),
            threads: PgMessageThreadRepository::new(pool.clone()),
            reviews: PgLessonReviewRepository::new(pool.clone()),
            notification_settings: PgNotificationSettingsRepository::new(pool.clone()),
            notifications: PgNotificationRepository::new(pool.clone()),
            coach_acceptances: PgCoachAcceptanceRepository::new(pool.clone()),
            lesson_menus: PgLessonMenuRepository::new(pool.clone()),
            favorite_coaches: PgFavoriteCoachRepository::new(pool.clone()),
            announcements: PgAnnouncementRepository::new(pool.clone()),
            announcement_drafts: PgAnnouncementDraftRepository::new(pool.clone()),
            coach_student_notes: PgCoachStudentNoteRepository::new(pool.clone()),
            coach_students: PgCoachStudentLookup::new(pool.clone()),
            coach_reply_phrases: PgCoachReplyPhraseRepository::new(pool.clone()),
            booking_lesson_goals: PgBookingLessonGoalRepository::new(pool.clone()),
            booking_practices: PgBookingPracticeRepository::new(pool.clone()),
            booking_latenesses: PgBookingLatenessRepository::new(pool.clone()),
            coach_time_off_notices: PgCoachTimeOffNoticeRepository::new(pool),
        },
        clock,
        analytics,
        MockPushSender::new(),
        video,
        tokens,
        MockLoginCodeMailer::new(),
    )
}

/// 版を読む環境変数の名前（`GET /version` が返す）。
pub const APP_VERSION_VAR: &str = "APP_VERSION";

/// `router` に、版を答える `GET /version`（認証なし。契約に載せない運用の口）を足す。版は `var`（環境変数の名前から
/// 値）で [`APP_VERSION_VAR`] を読み、ないか空なら `"unknown"`。
pub fn with_app_version(router: Router, var: impl Fn(&str) -> Option<String>) -> Router {
    router.merge(interface::version::router(var(APP_VERSION_VAR).as_deref()))
}

/// `router` のすべての応答の `Date` ヘッダーを `clock` の時刻で付ける（[`interface::server_date`]）。画面はこの `Date` で
/// サーバーの時刻に合わせるので、触れる環境で時計を進めたとき（`CLOCK_OFFSET_SECONDS`）も画面と API が食い違わない。
pub fn with_server_date<C>(router: Router, clock: C) -> Router
where
    C: Clock + Clone + 'static,
{
    interface::server_date::with_server_date(router, clock)
}

/// 集約ごとの保存先。予約の保存先はスロットの保存先と同じ中身を読み書きする。コーチの受付の保存先も、スロットの検索と
/// 予約の作成が読むのと同じ中身を読み書きする。
struct Repositories<R, S, B, E, L, W, M, X, N, Z, K, J, Q, G, H, F, Y, U, I, GL, GP, GT, GN> {
    accounts: R,
    slots: S,
    bookings: B,
    entitlements: E,
    sessions: L,
    videos: W,
    completions: M,
    threads: X,
    reviews: N,
    notification_settings: Z,
    notifications: K,
    lesson_menus: J,
    coach_acceptances: Q,
    favorite_coaches: G,
    announcements: H,
    announcement_drafts: F,
    coach_student_notes: Y,
    coach_students: U,
    coach_reply_phrases: I,
    booking_lesson_goals: GL,
    booking_practices: GP,
    booking_latenesses: GT,
    coach_time_off_notices: GN,
}

/// 保存先のほかの組み立て（インメモリと Postgres で共通）。境界間イベントのバスを作り、機能ごとの組み立て（[`features`]）に
/// ポートの実装をまとめて渡す。アクセストークンは本部・コーチ・生徒のどの機能にも同じ `tokens` を渡す。レッスンのリマインドの
/// 定期の処理も同じ保存先・時計・送り先で組み立てる。
#[allow(clippy::type_complexity)]
fn compose<
    R,
    S,
    B,
    E,
    L,
    W,
    M,
    X,
    N,
    Z,
    K,
    J,
    Q,
    G,
    H,
    F,
    Y,
    U,
    I,
    GL,
    GP,
    GT,
    GN,
    C,
    A,
    P,
    V,
    T,
    O,
>(
    repositories: Repositories<
        R,
        S,
        B,
        E,
        L,
        W,
        M,
        X,
        N,
        Z,
        K,
        J,
        Q,
        G,
        H,
        F,
        Y,
        U,
        I,
        GL,
        GP,
        GT,
        GN,
    >,
    clock: C,
    analytics: A,
    push: P,
    video: V,
    tokens: T,
    login_code_mailer: O,
) -> App
where
    R: AccountRepository + CoachProfileRepository + LoginCodeRepository + Clone + 'static,
    S: SlotRepository + Clone + 'static,
    B: BookingRepository + CoachLeaveRepository + Clone + 'static,
    E: EntitlementRepository + Clone + 'static,
    L: LiveLessonSessionRepository + Clone + 'static,
    W: VideoRepository + Clone + 'static,
    M: LessonCompletionRepository + Clone + 'static,
    X: MessageThreadRepository + Clone + 'static,
    N: LessonReviewRepository + Clone + 'static,
    Z: NotificationSettingsRepository + Clone + 'static,
    K: NotificationRepository + Clone + 'static,
    J: LessonMenuRepository + Clone + 'static,
    Q: CoachAcceptanceRepository + Clone + 'static,
    G: FavoriteCoachRepository + Clone + 'static,
    H: AnnouncementRepository + Clone + 'static,
    F: AnnouncementDraftRepository + Clone + 'static,
    Y: CoachStudentNoteRepository + Clone + 'static,
    U: CoachStudentLookup + Clone + 'static,
    I: CoachReplyPhraseRepository + Clone + 'static,
    GL: BookingLessonGoalRepository + Clone + 'static,
    GP: BookingPracticeRepository + Clone + 'static,
    GT: BookingLatenessRepository + Clone + 'static,
    GN: CoachTimeOffNoticeRepository + Clone + 'static,
    C: Clock + Clone + 'static,
    A: AnalyticsSink + Clone + 'static,
    P: PushSender + Clone + 'static,
    V: VideoCallProvider + Clone + 'static,
    T: TokenIssuer + TokenVerifier + Clone + 'static,
    O: LoginCodeSender + Clone + 'static,
{
    let events = InMemoryDomainEventBus::new((
        LiveLessonQuotaSubscriber::new(repositories.entitlements.clone()),
        (
            MessageThreadSubscriber::new(repositories.threads.clone()),
            PushNotificationSubscriber::new(
                push.clone(),
                repositories.notification_settings.clone(),
                repositories.notifications.clone(),
                clock.clone(),
            ),
        ),
    ));
    let reminders = SendLessonReminders::new(
        SchedulingLessonReminderTargetLookup::new(repositories.bookings.clone()),
        repositories.notification_settings.clone(),
        repositories.notifications.clone(),
        push.clone(),
        clock.clone(),
    );
    let router = features::router(&Assembly {
        repositories,
        clock,
        analytics,
        video_call: video,
        push,
        events,
        tokens,
        login_code_mailer,
    });
    App::new(router, reminders)
}
