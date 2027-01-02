//! 機能ごとの組み立て（`features`）が受け取る、ポートの実装の一覧。

use application::{
    analytics::AnalyticsSink,
    async_lesson::VideoRepository,
    catalog::LessonMenuRepository,
    clock::Clock,
    domain_event::DomainEventPublisher,
    entitlement::EntitlementRepository,
    identity::{
        AccountRepository, LoginCodeRepository, LoginCodeSender, TokenIssuer, TokenVerifier,
    },
    lesson::LessonCompletionRepository,
    live_lesson::{LiveLessonSessionRepository, VideoCallProvider},
    matching::{CoachStudentLookup, CoachStudentNoteRepository, FavoriteCoachRepository},
    messaging::{CoachReplyPhraseRepository, MessageThreadRepository},
    notification::{
        AnnouncementDraftRepository, AnnouncementRepository, NotificationRepository,
        NotificationSettingsRepository, PushSender,
    },
    profile::CoachProfileRepository,
    review::LessonReviewRepository,
    scheduling::{
        BookingLatenessRepository, BookingLessonGoalRepository, BookingPracticeRepository,
        BookingRepository, CoachAcceptanceRepository, CoachLeaveRepository,
        CoachTimeOffNoticeRepository, SlotRepository,
    },
};

/// 機能ごとの組み立てに渡すポートの実装。どれも複製を返し、複製は同じ中身を読み書きする。
///
/// 型を関連型にまとめて、機能ごとの組み立ての関数が型引数を 1 つ（`P: Ports`）だけ取ればよいようにする。
pub(crate) trait Ports {
    type Accounts: AccountRepository
        + CoachProfileRepository
        + LoginCodeRepository
        + Clone
        + 'static;
    type Slots: SlotRepository + Clone + 'static;
    type Bookings: BookingRepository + CoachLeaveRepository + Clone + 'static;
    type Entitlements: EntitlementRepository + Clone + 'static;
    type Sessions: LiveLessonSessionRepository + Clone + 'static;
    type Videos: VideoRepository + Clone + 'static;
    type Completions: LessonCompletionRepository + Clone + 'static;
    type Threads: MessageThreadRepository + Clone + 'static;
    type Reviews: LessonReviewRepository + Clone + 'static;
    type NotificationSettings: NotificationSettingsRepository + Clone + 'static;
    type Notifications: NotificationRepository + Clone + 'static;
    type LessonMenus: LessonMenuRepository + Clone + 'static;
    type CoachAcceptances: CoachAcceptanceRepository + Clone + 'static;
    type FavoriteCoaches: FavoriteCoachRepository + Clone + 'static;
    type CoachStudentNotes: CoachStudentNoteRepository + Clone + 'static;
    type CoachStudents: CoachStudentLookup + Clone + 'static;
    type BookingLessonGoals: BookingLessonGoalRepository + Clone + 'static;
    type BookingPractices: BookingPracticeRepository + Clone + 'static;
    type BookingLatenesses: BookingLatenessRepository + Clone + 'static;
    type CoachTimeOffNotices: CoachTimeOffNoticeRepository + Clone + 'static;
    type CoachReplyPhrases: CoachReplyPhraseRepository + Clone + 'static;
    type Announcements: AnnouncementRepository + Clone + 'static;
    type AnnouncementDrafts: AnnouncementDraftRepository + Clone + 'static;
    type Clock: Clock + Clone + 'static;
    type Analytics: AnalyticsSink + Clone + 'static;
    type VideoCall: VideoCallProvider + Clone + 'static;
    type Push: PushSender + Clone + 'static;
    type Events: DomainEventPublisher + Clone + 'static;
    type Tokens: TokenIssuer + TokenVerifier + Clone + 'static;
    type LoginCodeMailer: LoginCodeSender + Clone + 'static;

    fn accounts(&self) -> Self::Accounts;
    fn slots(&self) -> Self::Slots;
    fn bookings(&self) -> Self::Bookings;
    fn entitlements(&self) -> Self::Entitlements;
    fn sessions(&self) -> Self::Sessions;
    fn videos(&self) -> Self::Videos;
    fn completions(&self) -> Self::Completions;
    fn threads(&self) -> Self::Threads;
    fn reviews(&self) -> Self::Reviews;
    fn notification_settings(&self) -> Self::NotificationSettings;
    fn notifications(&self) -> Self::Notifications;
    fn lesson_menus(&self) -> Self::LessonMenus;
    fn coach_acceptances(&self) -> Self::CoachAcceptances;
    fn favorite_coaches(&self) -> Self::FavoriteCoaches;
    /// コーチが生徒ごとに残す自分だけのメモ。
    fn coach_student_notes(&self) -> Self::CoachStudentNotes;
    /// 生徒が予約ごとに書く「やりたいこと」。
    fn booking_lesson_goals(&self) -> Self::BookingLessonGoals;
    /// コーチが予約ごとに残す「次までの練習」。
    fn booking_practices(&self) -> Self::BookingPractices;
    fn booking_latenesses(&self) -> Self::BookingLatenesses;
    fn coach_time_off_notices(&self) -> Self::CoachTimeOffNotices;
    /// コーチが返信に呼び出すためにためておく定型文。
    fn coach_reply_phrases(&self) -> Self::CoachReplyPhrases;
    /// コーチの「自分の生徒」と、その生徒のレッスンの日時（予約・動画の保存先から読む）。
    fn coach_students(&self) -> Self::CoachStudents;
    /// 本部が送ったお知らせの記録。
    fn announcements(&self) -> Self::Announcements;
    /// 本部が書きかけで残したお知らせの下書き。
    fn announcement_drafts(&self) -> Self::AnnouncementDrafts;
    fn clock(&self) -> Self::Clock;
    fn analytics(&self) -> Self::Analytics;
    /// 通話基盤。
    fn video_call(&self) -> Self::VideoCall;
    /// プッシュ通知の送り先（境界間イベントの購読と、本部からのお知らせが同じ送り先を使う）。
    fn push(&self) -> Self::Push;
    /// 境界間イベントの発行先（インメモリのイベントバス）。
    fn events(&self) -> Self::Events;
    /// アクセストークンの発行・検証（本部・コーチ・生徒のどの機能も同じものを使う）。
    fn tokens(&self) -> Self::Tokens;
    /// 生徒のログインの確認コードのメールの送り先。
    fn login_code_mailer(&self) -> Self::LoginCodeMailer;
}
