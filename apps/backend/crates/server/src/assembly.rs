//! [`Ports`] の実装。集約ごとの保存先と、時計・行動トラッキング・通話基盤・境界間イベントの発行先・アクセストークン・確認コードのメールの送り先をまとめて持つ。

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

use crate::{Repositories, ports::Ports};

/// 保存先（[`Repositories`]）と、保存先のほかのポートの実装。
#[allow(clippy::type_complexity)]
pub(crate) struct Assembly<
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
    V,
    P,
    D,
    T,
    O,
> {
    pub(crate) repositories:
        Repositories<R, S, B, E, L, W, M, X, N, Z, K, J, Q, G, H, F, Y, U, I, GL, GP, GT, GN>,
    pub(crate) clock: C,
    pub(crate) analytics: A,
    pub(crate) video_call: V,
    pub(crate) push: P,
    pub(crate) events: D,
    pub(crate) tokens: T,
    pub(crate) login_code_mailer: O,
}

impl<R, S, B, E, L, W, M, X, N, Z, K, J, Q, G, H, F, Y, U, I, GL, GP, GT, GN, C, A, V, P, D, T, O>
    Ports
    for Assembly<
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
        V,
        P,
        D,
        T,
        O,
    >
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
    V: VideoCallProvider + Clone + 'static,
    P: PushSender + Clone + 'static,
    D: DomainEventPublisher + Clone + 'static,
    T: TokenIssuer + TokenVerifier + Clone + 'static,
    O: LoginCodeSender + Clone + 'static,
{
    type Accounts = R;
    type Slots = S;
    type Bookings = B;
    type Entitlements = E;
    type Sessions = L;
    type Videos = W;
    type Completions = M;
    type Threads = X;
    type Reviews = N;
    type NotificationSettings = Z;
    type Notifications = K;
    type LessonMenus = J;
    type CoachAcceptances = Q;
    type FavoriteCoaches = G;
    type CoachStudentNotes = Y;
    type CoachStudents = U;
    type CoachReplyPhrases = I;
    type BookingLessonGoals = GL;
    type BookingPractices = GP;
    type BookingLatenesses = GT;
    type CoachTimeOffNotices = GN;
    type Announcements = H;
    type AnnouncementDrafts = F;
    type Clock = C;
    type Analytics = A;
    type VideoCall = V;
    type Push = P;
    type Events = D;
    type Tokens = T;
    type LoginCodeMailer = O;

    fn accounts(&self) -> R {
        self.repositories.accounts.clone()
    }

    fn slots(&self) -> S {
        self.repositories.slots.clone()
    }

    fn bookings(&self) -> B {
        self.repositories.bookings.clone()
    }

    fn entitlements(&self) -> E {
        self.repositories.entitlements.clone()
    }

    fn sessions(&self) -> L {
        self.repositories.sessions.clone()
    }

    fn videos(&self) -> W {
        self.repositories.videos.clone()
    }

    fn completions(&self) -> M {
        self.repositories.completions.clone()
    }

    fn threads(&self) -> X {
        self.repositories.threads.clone()
    }

    fn reviews(&self) -> N {
        self.repositories.reviews.clone()
    }

    fn notification_settings(&self) -> Z {
        self.repositories.notification_settings.clone()
    }

    fn notifications(&self) -> K {
        self.repositories.notifications.clone()
    }

    fn lesson_menus(&self) -> J {
        self.repositories.lesson_menus.clone()
    }

    fn coach_acceptances(&self) -> Q {
        self.repositories.coach_acceptances.clone()
    }

    fn favorite_coaches(&self) -> G {
        self.repositories.favorite_coaches.clone()
    }

    fn coach_student_notes(&self) -> Y {
        self.repositories.coach_student_notes.clone()
    }

    fn booking_lesson_goals(&self) -> GL {
        self.repositories.booking_lesson_goals.clone()
    }

    fn booking_practices(&self) -> GP {
        self.repositories.booking_practices.clone()
    }

    fn booking_latenesses(&self) -> GT {
        self.repositories.booking_latenesses.clone()
    }

    fn coach_time_off_notices(&self) -> GN {
        self.repositories.coach_time_off_notices.clone()
    }

    fn coach_reply_phrases(&self) -> I {
        self.repositories.coach_reply_phrases.clone()
    }

    fn coach_students(&self) -> U {
        self.repositories.coach_students.clone()
    }

    fn announcements(&self) -> H {
        self.repositories.announcements.clone()
    }

    fn announcement_drafts(&self) -> F {
        self.repositories.announcement_drafts.clone()
    }

    fn clock(&self) -> C {
        self.clock.clone()
    }

    fn analytics(&self) -> A {
        self.analytics.clone()
    }

    fn video_call(&self) -> V {
        self.video_call.clone()
    }

    fn push(&self) -> P {
        self.push.clone()
    }

    fn events(&self) -> D {
        self.events.clone()
    }

    fn tokens(&self) -> T {
        self.tokens.clone()
    }

    fn login_code_mailer(&self) -> O {
        self.login_code_mailer.clone()
    }
}
