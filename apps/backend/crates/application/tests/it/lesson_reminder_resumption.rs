//! レッスンのリマインドをオフにしていた生徒が、オンに戻したあとの振る舞い（Issue #1745。ADR 0013 の決定 5）。
//! 切っていた間に作らなかったリマインドは、同じ窓の中でオンに戻しても作り直さない（お知らせにも出さず、プッシュも送らない）。
//! 次の窓がまだ開いていなければ、その窓のリマインドは作る。コーチ宛は設定に関わらず 1 件だけ。時刻は [`ManualClock`] だけで進める。

use std::{
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};

use application::{
    Unavailable,
    in_memory::{
        InMemoryNotificationRepository, InMemoryNotificationSettingsRepository, ManualClock,
        RecordingPushSender,
    },
    notification::{
        LessonReminderTarget, LessonReminderTargetLookup, NotificationRepository,
        NotificationSettingsRepository, SendLessonReminders,
    },
};
use domain::{
    identity::AccountId,
    notification::{LessonReminderTiming, NotificationKind, PushNotification},
    scheduling::BookingId,
};

const STUDENT: AccountId = AccountId::from_u128(1);
const ALWAYS_ON_STUDENT: AccountId = AccountId::from_u128(2);
const COACH: AccountId = AccountId::from_u128(9);
const BOOKING: BookingId = BookingId::from_u128(30);
const OTHER_BOOKING: BookingId = BookingId::from_u128(31);
const HOUR: Duration = Duration::from_secs(60 * 60);
const MINUTE: Duration = Duration::from_secs(60);

/// レッスンの開始
fn start() -> SystemTime {
    SystemTime::UNIX_EPOCH + HOUR * 1000
}

#[derive(Clone, Default)]
struct Targets(Arc<Mutex<Vec<LessonReminderTarget>>>);

impl LessonReminderTargetLookup for Targets {
    async fn confirmed_bookings_starting_between(
        &self,
        from: SystemTime,
        until: SystemTime,
    ) -> Result<Vec<LessonReminderTarget>, Unavailable> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|t| from <= t.starts_at && t.starts_at < until)
            .copied()
            .collect())
    }
}

struct Fixture {
    settings: InMemoryNotificationSettingsRepository,
    notifications: InMemoryNotificationRepository,
    sender: RecordingPushSender,
    clock: ManualClock,
    use_case: SendLessonReminders<
        Targets,
        InMemoryNotificationSettingsRepository,
        InMemoryNotificationRepository,
        RecordingPushSender,
        ManualClock,
    >,
}

fn fixture() -> Fixture {
    let targets = Targets::default();
    *targets.0.lock().unwrap() = vec![
        LessonReminderTarget {
            booking_id: BOOKING,
            student_id: STUDENT,
            coach_id: COACH,
            starts_at: start(),
        },
        LessonReminderTarget {
            booking_id: OTHER_BOOKING,
            student_id: ALWAYS_ON_STUDENT,
            coach_id: COACH,
            starts_at: start(),
        },
    ];
    let settings = InMemoryNotificationSettingsRepository::default();
    let notifications = InMemoryNotificationRepository::default();
    let sender = RecordingPushSender::default();
    let clock = ManualClock::new(start() - HOUR * 48);
    Fixture {
        use_case: SendLessonReminders::new(
            targets,
            settings.clone(),
            notifications.clone(),
            sender.clone(),
            clock.clone(),
        ),
        settings,
        notifications,
        sender,
        clock,
    }
}

impl Fixture {
    async fn run_at(&self, now: SystemTime) -> usize {
        self.clock.set(now);
        self.use_case.execute().await.unwrap()
    }

    async fn set_reminders(&self, enabled: bool) {
        self.settings
            .update(STUDENT, |settings| {
                settings.set(NotificationKind::LessonReminder, enabled)
            })
            .await
            .unwrap();
    }

    async fn pushes_for(&self, recipient: AccountId) -> Vec<PushNotification> {
        self.notifications
            .find_by_recipient(recipient)
            .await
            .unwrap()
            .iter()
            .map(|n| n.push())
            .collect()
    }
}

fn reminders(
    student: AccountId,
    booking: BookingId,
    timing: LessonReminderTiming,
) -> [PushNotification; 2] {
    PushNotification::lesson_reminders(student, COACH, booking, timing)
}

#[tokio::test]
async fn turning_reminders_back_on_inside_the_window_does_not_recreate_the_skipped_one() {
    let f = fixture();
    f.set_reminders(false).await;
    let [_, coach_hour] = reminders(STUDENT, BOOKING, LessonReminderTiming::HourBefore);
    let [other_student_hour, other_coach_hour] = reminders(
        ALWAYS_ON_STUDENT,
        OTHER_BOOKING,
        LessonReminderTiming::HourBefore,
    );

    // 1 時間前の窓の中。切っている生徒には作らず、コーチとずっとオンの生徒には作る
    assert_eq!(f.run_at(start() - HOUR + MINUTE).await, 3);
    assert!(f.pushes_for(STUDENT).await.is_empty());
    let sent = f.sender.sent().len();

    // 同じ窓の中でオンに戻して回しても、作り直さない・送らない
    f.set_reminders(true).await;
    for minutes in [2, 3, 20, 58] {
        assert_eq!(f.run_at(start() - HOUR + MINUTE * minutes).await, 0);
    }
    assert!(
        f.pushes_for(STUDENT).await.is_empty(),
        "切っていた間に届くはずだったリマインドは作り直さない"
    );
    assert_eq!(f.sender.sent().len(), sent, "プッシュも送らない");
    assert!(
        !f.sender.sent().iter().any(|p| p.recipient() == STUDENT),
        "生徒宛は送っていない"
    );
    assert_eq!(f.pushes_for(COACH).await.len(), 2);
    assert_eq!(
        f.pushes_for(COACH)
            .await
            .iter()
            .filter(|p| **p == coach_hour)
            .count(),
        1,
        "コーチ宛は 1 件だけ"
    );
    assert!(f.pushes_for(COACH).await.contains(&other_coach_hour));
    assert_eq!(
        f.pushes_for(ALWAYS_ON_STUDENT).await,
        [other_student_hour],
        "ずっとオンの生徒には 1 件"
    );
}

#[tokio::test]
async fn turning_reminders_back_on_before_the_next_window_creates_that_window_reminder() {
    let f = fixture();
    f.set_reminders(false).await;
    let [day_student, day_coach] = reminders(STUDENT, BOOKING, LessonReminderTiming::DayBefore);
    let [hour_student, hour_coach] = reminders(STUDENT, BOOKING, LessonReminderTiming::HourBefore);

    // 前日の窓の中は切ったまま。生徒には作らず、コーチには作る
    assert_eq!(f.run_at(start() - HOUR * 24 + MINUTE).await, 3);
    assert!(f.pushes_for(STUDENT).await.is_empty());
    assert!(f.pushes_for(COACH).await.contains(&day_coach));

    // 1 時間前の窓の前にオンに戻す。前日の窓は戻らない
    f.set_reminders(true).await;
    assert_eq!(f.run_at(start() - HOUR * 12).await, 0);
    assert!(f.pushes_for(STUDENT).await.is_empty());
    assert!(!f.pushes_for(STUDENT).await.contains(&day_student));

    // 1 時間前の窓が開いたら、生徒宛を 1 件作って送る
    f.run_at(start() - HOUR).await;
    assert_eq!(f.pushes_for(STUDENT).await, [hour_student]);
    assert!(f.sender.sent().contains(&hour_student), "プッシュも送る");
    assert!(f.pushes_for(COACH).await.contains(&hour_coach));
    assert_eq!(f.run_at(start() - HOUR + MINUTE).await, 0);
    assert_eq!(f.pushes_for(STUDENT).await, [hour_student], "増えない");
}
