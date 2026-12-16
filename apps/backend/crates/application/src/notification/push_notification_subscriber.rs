use std::error::Error;

use super::{NotificationRepository, NotificationSettingsRepository, PushSender};
use crate::{
    clock::Clock,
    domain_event::{DomainEvent, DomainEventSubscriber},
};
use domain::{
    notification::{Notification, PushNotification},
    scheduling::BookingCanceller,
};

/// notification による境界間イベントの購読。予約の確定（`BookingConfirmed`）で生徒とコーチに 1 件ずつ、本部による予約の
/// キャンセル（`BookingCancelled` の `cancelled_by` が本部。コーチのお休み）で予約した生徒に、添削の依頼
/// （`VideoReviewRequested`）でコーチに、添削の返却（`VideoReviewReturned`）で生徒に、メッセージの送信（`MessageSent`）で受け手（送り手でない側の当事者）にプッシュ通知を
/// 送る（[`PushNotification`]。受け取る人は [`PushNotification::recipient`]）。発行元のコンテキストは notification を直接
/// 呼ばない（context-map の向き）。
///
/// 送る前に、次に受け取る人の受け取り設定（[`NotificationSettingsRepository`]）を読む。読めなければお知らせも残さず
/// 送らず、障害を返す。続けて、その通知をお知らせ（[`Notification`]。作った時刻は今の時刻）として保存先
/// （[`NotificationRepository`]）に残す。お知らせを残せなければ送らない。プッシュ通知を送るのは、お知らせを新しく残せた
/// （[`NotificationRepository::insert`] が `true`）うえで、受け取り設定でその通知の種類（[`PushNotification::kind`]）が
/// オンのときだけ（オフが止めるのはプッシュ通知だけで、お知らせは残す）。
///
/// 同じイベントの再送・再起動の後・複数台での二重送信は、保存先の一意（同じプッシュ通知のお知らせは 1 件）が防ぐ。
/// すでに残してある通知（`insert` が `false`）は何もしない。プロセスのメモリには覚えない。1 つのイベントで複数の通知を
/// 送るときは通知ごとに扱う。お知らせを残した後でプッシュ通知の送信に失敗した通知は、再送でも送り直さない（at most once。
/// ADR 0013 のリマインドと同じ）。受け取り設定がオフで送らなかった通知も、再送では（その間に設定をオンに戻していても）
/// 送らない。ほかのイベントは何もしない。
pub struct PushNotificationSubscriber<P, S, N, C> {
    sender: P,
    settings: S,
    notifications: N,
    clock: C,
}

impl<P, S, N, C> PushNotificationSubscriber<P, S, N, C>
where
    P: PushSender,
    S: NotificationSettingsRepository,
    N: NotificationRepository,
    C: Clock,
{
    pub fn new(sender: P, settings: S, notifications: N, clock: C) -> Self {
        Self {
            sender,
            settings,
            notifications,
            clock,
        }
    }

    pub fn sender(&self) -> &P {
        &self.sender
    }

    /// イベントの通知 `notifications` を、それぞれ [`Self::record_and_send`] で扱う。1 件が障害でも残りは扱い、
    /// 障害があったときは最初の障害を返す。
    async fn send_once(
        &self,
        notifications: &[PushNotification],
    ) -> Result<(), Box<dyn Error + Send + Sync>> {
        let mut first_error: Option<Box<dyn Error + Send + Sync>> = None;
        for &notification in notifications {
            if let Err(error) = self.record_and_send(notification).await {
                first_error.get_or_insert(error.into());
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    /// 受け取り設定を読み、通知 `notification` をお知らせとして残す。新しく残せ（`insert` が `true`）、かつ受け取り設定で
    /// その種類がオンのときだけ送る。すでに残してあれば何もしない。
    async fn record_and_send(
        &self,
        notification: PushNotification,
    ) -> Result<(), crate::Unavailable> {
        let settings = self.settings.find(notification.recipient()).await?;
        let inserted = self
            .notifications
            .insert(Notification::new(
                self.notifications.next_id(),
                notification,
                self.clock.now(),
            ))
            .await?;
        if !inserted || !settings.allows(&notification) {
            return Ok(());
        }
        self.sender.send(notification).await
    }
}

impl<P, S, N, C> DomainEventSubscriber for PushNotificationSubscriber<P, S, N, C>
where
    P: PushSender,
    S: NotificationSettingsRepository,
    N: NotificationRepository,
    C: Clock,
{
    async fn handle(&self, event: &DomainEvent) -> Result<(), Box<dyn Error + Send + Sync>> {
        match *event {
            DomainEvent::BookingConfirmed {
                student_id,
                coach_id,
                booking_id,
                ..
            } => {
                self.send_once(&[
                    PushNotification::BookingConfirmed {
                        student_id,
                        coach_id,
                        booking_id,
                    },
                    PushNotification::BookingReceived {
                        student_id,
                        coach_id,
                        booking_id,
                    },
                ])
                .await
            }
            DomainEvent::VideoReviewRequested {
                student_id,
                coach_id,
                video_id,
                ..
            } => {
                self.send_once(&[PushNotification::VideoReviewRequested {
                    student_id,
                    coach_id,
                    video_id,
                }])
                .await
            }
            DomainEvent::VideoReviewReturned {
                student_id,
                coach_id,
                video_id,
                review_id,
                ..
            } => {
                self.send_once(&[PushNotification::VideoReviewReturned {
                    student_id,
                    coach_id,
                    video_id,
                    review_id,
                }])
                .await
            }
            DomainEvent::MessageSent {
                student_id,
                coach_id,
                thread_id,
                message_id,
                sender_role,
                ..
            } => {
                self.send_once(&[PushNotification::MessageReceived {
                    student_id,
                    coach_id,
                    thread_id,
                    message_id,
                    sender: sender_role,
                }])
                .await
            }
            DomainEvent::BookingCancelled {
                student_id,
                coach_id,
                booking_id,
                cancelled_by: BookingCanceller::Headquarters,
                ..
            } => {
                self.send_once(&[PushNotification::BookingCancelledByHeadquarters {
                    student_id,
                    coach_id,
                    booking_id,
                }])
                .await
            }
            DomainEvent::BookingCancelled { .. }
            | DomainEvent::LessonCompleted { .. }
            | DomainEvent::SubscriptionStarted { .. } => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::HashSet,
        sync::Mutex,
        time::{Duration, SystemTime},
    };

    use domain::{
        async_lesson::{VideoId, VideoReviewId},
        identity::AccountId,
        messaging::{MessageId, MessageSender, MessageThreadId},
        notification::{NotificationKind, NotificationSettings},
        scheduling::BookingId,
    };
    use uuid::Uuid;

    use super::*;
    use crate::{
        Unavailable,
        in_memory::{
            FixedClock, InMemoryNotificationRepository, InMemoryNotificationSettingsRepository,
            RecordingPushSender,
        },
    };

    const STUDENT: AccountId = AccountId::from_u128(1);
    const COACH: AccountId = AccountId::from_u128(9);

    /// 誰も受け取り設定を変えていない（すべてオン）保存先
    fn all_on() -> InMemoryNotificationSettingsRepository {
        InMemoryNotificationSettingsRepository::default()
    }

    fn oct26() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_792_972_800)
    }

    /// 送り先 `sender`・受け取り設定 `settings` と、空のお知らせの保存先・`oct26` で止めた時計の購読
    fn subscriber_with<P, S>(
        sender: P,
        settings: S,
    ) -> PushNotificationSubscriber<P, S, InMemoryNotificationRepository, FixedClock>
    where
        P: PushSender,
        S: NotificationSettingsRepository,
    {
        PushNotificationSubscriber::new(
            sender,
            settings,
            InMemoryNotificationRepository::default(),
            FixedClock(oct26()),
        )
    }

    /// 購読が残したお知らせの中身（残した順）
    fn recorded<P, S>(
        subscriber: &PushNotificationSubscriber<P, S, InMemoryNotificationRepository, FixedClock>,
    ) -> Vec<PushNotification> {
        subscriber
            .notifications
            .all()
            .iter()
            .map(Notification::push)
            .collect()
    }

    fn confirmed(event_id: Uuid, booking: u128) -> DomainEvent {
        DomainEvent::BookingConfirmed {
            event_id,
            occurred_at: oct26(),
            student_id: STUDENT,
            coach_id: COACH,
            booking_id: BookingId::from_u128(booking),
        }
    }

    /// 予約の確定を生徒に知らせる通知
    fn to_student(booking: u128) -> PushNotification {
        PushNotification::BookingConfirmed {
            student_id: STUDENT,
            coach_id: COACH,
            booking_id: BookingId::from_u128(booking),
        }
    }

    /// 予約の確定をコーチに新しい予約として知らせる通知
    fn to_coach(booking: u128) -> PushNotification {
        PushNotification::BookingReceived {
            student_id: STUDENT,
            coach_id: COACH,
            booking_id: BookingId::from_u128(booking),
        }
    }

    #[tokio::test]
    async fn a_confirmed_booking_notifies_the_student_and_the_coach_once_per_event() {
        let subscriber = subscriber_with(RecordingPushSender::default(), all_on());
        let first = Uuid::new_v4();
        subscriber.handle(&confirmed(first, 1)).await.unwrap();
        subscriber.handle(&confirmed(first, 1)).await.unwrap();
        subscriber
            .handle(&confirmed(Uuid::new_v4(), 2))
            .await
            .unwrap();

        let sent = subscriber.sender().sent();
        assert_eq!(
            sent,
            [to_student(1), to_coach(1), to_student(2), to_coach(2)],
            "1 イベントで生徒とコーチに 1 件ずつ。同じイベントの再送では送らない"
        );
        assert_eq!(
            sent[..2]
                .iter()
                .map(PushNotification::recipient)
                .collect::<Vec<_>>(),
            [STUDENT, COACH]
        );
        assert_eq!(
            recorded(&subscriber),
            sent,
            "送った通知をお知らせとして 1 件ずつ残す"
        );
        assert!(
            subscriber
                .notifications
                .all()
                .iter()
                .all(|n| n.created_at() == oct26() && !n.is_read()),
            "作った時刻は今の時刻で、まだ読んでいない"
        );
    }

    #[tokio::test]
    async fn a_requested_review_notifies_the_coach_once_per_event() {
        let subscriber = subscriber_with(RecordingPushSender::default(), all_on());
        let requested = |video: u128| DomainEvent::VideoReviewRequested {
            event_id: Uuid::from_u128(video),
            occurred_at: oct26(),
            student_id: STUDENT,
            coach_id: COACH,
            video_id: VideoId::from_u128(video),
        };
        let to_coach = |video: u128| PushNotification::VideoReviewRequested {
            student_id: STUDENT,
            coach_id: COACH,
            video_id: VideoId::from_u128(video),
        };
        subscriber.handle(&requested(3)).await.unwrap();
        subscriber.handle(&requested(3)).await.unwrap();
        subscriber.handle(&requested(4)).await.unwrap();

        let sent = subscriber.sender().sent();
        assert_eq!(
            sent,
            [to_coach(3), to_coach(4)],
            "同じイベントの再送では送らない"
        );
        assert_eq!(sent[0].recipient(), COACH, "依頼を受けたコーチに届く");
        assert_eq!(
            recorded(&subscriber),
            sent,
            "コーチへの通知もお知らせとして 1 件ずつ残す"
        );
    }

    #[tokio::test]
    async fn a_returned_review_notifies_the_student_once_per_event() {
        let subscriber = subscriber_with(RecordingPushSender::default(), all_on());
        let event = DomainEvent::VideoReviewReturned {
            event_id: Uuid::new_v4(),
            occurred_at: oct26(),
            student_id: STUDENT,
            coach_id: COACH,
            video_id: VideoId::from_u128(3),
            review_id: VideoReviewId::from_u128(4),
        };
        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        let sent = subscriber.sender().sent();
        assert_eq!(
            sent,
            [PushNotification::VideoReviewReturned {
                student_id: STUDENT,
                coach_id: COACH,
                video_id: VideoId::from_u128(3),
                review_id: VideoReviewId::from_u128(4),
            }],
            "同じイベントの再送では送らない"
        );
        assert_eq!(sent[0].recipient(), STUDENT);
    }

    #[tokio::test]
    async fn a_sent_message_notifies_the_party_who_did_not_send_it() {
        let subscriber = subscriber_with(RecordingPushSender::default(), all_on());
        let sent = |message: u128, sender_role| DomainEvent::MessageSent {
            event_id: Uuid::from_u128(message),
            occurred_at: oct26(),
            student_id: STUDENT,
            coach_id: COACH,
            thread_id: MessageThreadId::from_u128(3),
            message_id: MessageId::from_u128(message),
            sender_role,
        };
        subscriber
            .handle(&sent(1, MessageSender::Student))
            .await
            .unwrap();
        subscriber
            .handle(&sent(1, MessageSender::Student))
            .await
            .unwrap();
        subscriber
            .handle(&sent(2, MessageSender::Coach))
            .await
            .unwrap();

        let notifications = subscriber.sender().sent();
        assert_eq!(
            notifications,
            [
                PushNotification::MessageReceived {
                    student_id: STUDENT,
                    coach_id: COACH,
                    thread_id: MessageThreadId::from_u128(3),
                    message_id: MessageId::from_u128(1),
                    sender: MessageSender::Student,
                },
                PushNotification::MessageReceived {
                    student_id: STUDENT,
                    coach_id: COACH,
                    thread_id: MessageThreadId::from_u128(3),
                    message_id: MessageId::from_u128(2),
                    sender: MessageSender::Coach,
                },
            ],
            "同じイベントの再送では送らない"
        );
        assert_eq!(
            notifications
                .iter()
                .map(PushNotification::recipient)
                .collect::<Vec<_>>(),
            [COACH, STUDENT],
            "生徒が送ればコーチに、コーチが送れば生徒に届く"
        );
    }

    #[tokio::test]
    async fn a_headquarters_cancel_notifies_the_student_once_and_follows_its_own_setting() {
        let event_id = Uuid::new_v4();
        let cancelled = DomainEvent::BookingCancelled {
            event_id,
            occurred_at: oct26(),
            student_id: STUDENT,
            coach_id: COACH,
            booking_id: BookingId::from_u128(3),
            consumes_quota: false,
            cancelled_at: oct26(),
            cancelled_by: BookingCanceller::Headquarters,
        };
        let expected = PushNotification::BookingCancelledByHeadquarters {
            student_id: STUDENT,
            coach_id: COACH,
            booking_id: BookingId::from_u128(3),
        };
        let subscriber = subscriber_with(RecordingPushSender::default(), all_on());
        subscriber.handle(&cancelled).await.unwrap();
        // 再送では送らない
        subscriber.handle(&cancelled).await.unwrap();
        assert_eq!(subscriber.sender().sent(), vec![expected]);
        assert_eq!(recorded(&subscriber), vec![expected]);

        // 予約の確定の通知だけをオフにした生徒にも、キャンセルの知らせは送る
        let mut settings = NotificationSettings::new(STUDENT);
        settings.set(NotificationKind::BookingConfirmed, false);
        let confirmed_off = InMemoryNotificationSettingsRepository::with_settings([settings]);
        let subscriber = subscriber_with(RecordingPushSender::default(), confirmed_off);
        subscriber.handle(&cancelled).await.unwrap();
        assert_eq!(subscriber.sender().sent(), vec![expected]);

        // 本部による予約のキャンセルの通知をオフにした生徒にはプッシュ通知を送らず、お知らせだけを残す
        let mut settings = NotificationSettings::new(STUDENT);
        settings.set(NotificationKind::BookingCancelledByHeadquarters, false);
        let quiet = InMemoryNotificationSettingsRepository::with_settings([settings]);
        let subscriber = subscriber_with(RecordingPushSender::default(), quiet);
        subscriber.handle(&cancelled).await.unwrap();
        assert!(subscriber.sender().sent().is_empty());
        assert_eq!(recorded(&subscriber), vec![expected]);
    }

    #[tokio::test]
    async fn other_events_send_nothing() {
        let subscriber = subscriber_with(RecordingPushSender::default(), all_on());
        subscriber
            .handle(&DomainEvent::BookingCancelled {
                event_id: Uuid::new_v4(),
                occurred_at: oct26(),
                student_id: STUDENT,
                coach_id: COACH,
                booking_id: BookingId::from_u128(1),
                consumes_quota: false,
                cancelled_at: oct26(),
                cancelled_by: domain::scheduling::BookingCanceller::Student,
            })
            .await
            .unwrap();
        assert!(subscriber.sender().sent().is_empty());
    }

    /// `down_for` にあるアカウントへの通知には障害を返し、それ以外は送った通知を記録する送り先。
    #[derive(Default)]
    struct Flaky {
        down_for: Mutex<HashSet<AccountId>>,
        sent: RecordingPushSender,
    }

    impl Flaky {
        fn set_down_for(&self, accounts: &[AccountId]) {
            *self.down_for.lock().unwrap() = accounts.iter().copied().collect();
        }
    }

    impl PushSender for Flaky {
        async fn send(&self, notification: PushNotification) -> Result<(), Unavailable> {
            if self
                .down_for
                .lock()
                .unwrap()
                .contains(&notification.recipient())
            {
                return Err(Unavailable::new("push gateway is down"));
            }
            self.sent.send(notification).await
        }
    }

    #[tokio::test]
    async fn a_failed_send_is_not_sent_again_when_the_event_comes_again() {
        let subscriber = subscriber_with(Flaky::default(), all_on());
        subscriber.sender().set_down_for(&[STUDENT, COACH]);
        let event = confirmed(Uuid::new_v4(), 1);
        assert!(subscriber.handle(&event).await.is_err());
        assert!(subscriber.sender().sent.sent().is_empty());

        assert_eq!(
            recorded(&subscriber),
            [to_student(1), to_coach(1)],
            "送れなくてもお知らせは残す"
        );

        subscriber.sender().set_down_for(&[]);
        subscriber.handle(&event).await.unwrap();
        assert!(
            subscriber.sender().sent.sent().is_empty(),
            "お知らせを残した通知は、送れなかったものも再送では送り直さない（at most once）"
        );
        assert_eq!(
            recorded(&subscriber),
            [to_student(1), to_coach(1)],
            "やり直してもお知らせは 2 件にしない"
        );
    }

    #[tokio::test]
    async fn only_the_notification_that_failed_is_not_sent_again_and_the_other_is_sent() {
        let subscriber = subscriber_with(Flaky::default(), all_on());
        let event = confirmed(Uuid::new_v4(), 1);

        // 生徒への通知だけ送れない。コーチへの通知は送る
        subscriber.sender().set_down_for(&[STUDENT]);
        assert!(subscriber.handle(&event).await.is_err());
        assert_eq!(subscriber.sender().sent.sent(), [to_coach(1)]);

        // 再送ではどちらも送り直さない
        subscriber.sender().set_down_for(&[]);
        subscriber.handle(&event).await.unwrap();
        assert_eq!(
            subscriber.sender().sent.sent(),
            [to_coach(1)],
            "送れなかった生徒への通知も、送れたコーチへの通知も送り直さない"
        );
    }

    #[tokio::test]
    async fn a_restarted_subscriber_sharing_the_store_does_not_push_again() {
        let notifications = InMemoryNotificationRepository::default();
        let sender = RecordingPushSender::default();
        let event = confirmed(Uuid::new_v4(), 1);
        let start = || {
            PushNotificationSubscriber::new(
                sender.clone(),
                all_on(),
                notifications.clone(),
                FixedClock(oct26()),
            )
        };

        start().handle(&event).await.unwrap();
        // 再起動の後: メモリの印を持たない新しい購読に同じイベントが再送される
        start().handle(&event).await.unwrap();

        assert_eq!(sender.sent(), [to_student(1), to_coach(1)]);
        assert_eq!(notifications.all().len(), 2);
    }

    #[tokio::test]
    async fn two_subscribers_sharing_the_store_push_once_per_notification() {
        let notifications = InMemoryNotificationRepository::default();
        let sender = RecordingPushSender::default();
        let event = confirmed(Uuid::new_v4(), 1);
        let a = PushNotificationSubscriber::new(
            sender.clone(),
            all_on(),
            notifications.clone(),
            FixedClock(oct26()),
        );
        let b = PushNotificationSubscriber::new(
            sender.clone(),
            all_on(),
            notifications.clone(),
            FixedClock(oct26()),
        );

        a.handle(&event).await.unwrap();
        b.handle(&event).await.unwrap();

        assert_eq!(sender.sent(), [to_student(1), to_coach(1)]);
    }

    /// 保存先 `settings` で、アカウント `account_id` の種類 `kind` を受け取るか（`enabled`）を変える
    async fn turned(
        settings: &InMemoryNotificationSettingsRepository,
        account_id: AccountId,
        kind: NotificationKind,
        enabled: bool,
    ) {
        settings
            .update(account_id, |s| s.set(kind, enabled))
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_kind_turned_off_is_not_sent_even_when_the_event_comes_again() {
        let settings = all_on();
        let subscriber = subscriber_with(RecordingPushSender::default(), settings.clone());
        turned(
            &settings,
            STUDENT,
            NotificationKind::BookingConfirmed,
            false,
        )
        .await;

        let event = confirmed(Uuid::new_v4(), 1);
        subscriber.handle(&event).await.unwrap();
        assert_eq!(
            subscriber.sender().sent(),
            [to_coach(1)],
            "オフにした生徒には送らず、コーチ（設定はオンのまま）には送る"
        );

        assert_eq!(
            recorded(&subscriber),
            [to_student(1), to_coach(1)],
            "オフでも生徒のお知らせは残す"
        );

        // 送らなかったことは覚えているので、設定をオンに戻しても同じイベントの再送では送らない
        turned(&settings, STUDENT, NotificationKind::BookingConfirmed, true).await;
        subscriber.handle(&event).await.unwrap();
        assert_eq!(subscriber.sender().sent(), [to_coach(1)]);

        // オンに戻したあとの新しいイベントは送る
        subscriber
            .handle(&confirmed(Uuid::new_v4(), 2))
            .await
            .unwrap();
        assert_eq!(
            subscriber.sender().sent(),
            [to_coach(1), to_student(2), to_coach(2)]
        );
    }

    #[tokio::test]
    async fn only_the_kind_turned_off_is_suppressed() {
        let settings = all_on();
        let subscriber = subscriber_with(RecordingPushSender::default(), settings.clone());
        turned(&settings, STUDENT, NotificationKind::MessageReceived, false).await;

        let returned = PushNotification::VideoReviewReturned {
            student_id: STUDENT,
            coach_id: COACH,
            video_id: VideoId::from_u128(3),
            review_id: VideoReviewId::from_u128(4),
        };
        subscriber
            .handle(&DomainEvent::VideoReviewReturned {
                event_id: Uuid::new_v4(),
                occurred_at: oct26(),
                student_id: STUDENT,
                coach_id: COACH,
                video_id: VideoId::from_u128(3),
                review_id: VideoReviewId::from_u128(4),
            })
            .await
            .unwrap();
        subscriber
            .handle(&DomainEvent::MessageSent {
                event_id: Uuid::new_v4(),
                occurred_at: oct26(),
                student_id: STUDENT,
                coach_id: COACH,
                thread_id: MessageThreadId::from_u128(3),
                message_id: MessageId::from_u128(1),
                sender_role: MessageSender::Coach,
            })
            .await
            .unwrap();
        assert_eq!(
            subscriber.sender().sent(),
            [returned],
            "メッセージだけオフ。添削の返却は送る"
        );
    }

    /// `down` のあいだ読み取りに障害を返し、それ以外は中の保存先を読む受け取り設定の保存先。
    #[derive(Default)]
    struct FlakySettings {
        down: Mutex<bool>,
        settings: InMemoryNotificationSettingsRepository,
    }

    impl NotificationSettingsRepository for FlakySettings {
        async fn find(&self, account_id: AccountId) -> Result<NotificationSettings, Unavailable> {
            if *self.down.lock().unwrap() {
                return Err(Unavailable::new("settings store is down"));
            }
            self.settings.find(account_id).await
        }

        async fn update<F>(
            &self,
            account_id: AccountId,
            update: F,
        ) -> Result<NotificationSettings, Unavailable>
        where
            F: FnOnce(&mut NotificationSettings) + Send,
        {
            self.settings.update(account_id, update).await
        }
    }

    #[tokio::test]
    async fn a_notification_whose_settings_could_not_be_read_is_sent_on_redelivery() {
        let subscriber = subscriber_with(RecordingPushSender::default(), FlakySettings::default());
        let event = confirmed(Uuid::new_v4(), 1);

        *subscriber.settings.down.lock().unwrap() = true;
        assert!(subscriber.handle(&event).await.is_err());
        assert!(
            subscriber.sender().sent().is_empty(),
            "設定を読めなければ送らない"
        );
        assert!(
            recorded(&subscriber).is_empty(),
            "設定を読めなければお知らせも残さない"
        );

        *subscriber.settings.down.lock().unwrap() = false;
        subscriber.handle(&event).await.unwrap();
        assert_eq!(
            subscriber.sender().sent(),
            [to_student(1), to_coach(1)],
            "再送で送り直す"
        );
        assert_eq!(recorded(&subscriber), [to_student(1), to_coach(1)]);
    }

    /// `down` のあいだ残すのに障害を返し、それ以外は中の保存先に残すお知らせの保存先。
    #[derive(Default)]
    struct FlakyNotifications {
        down: Mutex<bool>,
        notifications: InMemoryNotificationRepository,
    }

    impl NotificationRepository for FlakyNotifications {
        fn next_id(&self) -> domain::notification::NotificationId {
            self.notifications.next_id()
        }

        async fn insert(&self, notification: Notification) -> Result<bool, Unavailable> {
            if *self.down.lock().unwrap() {
                return Err(Unavailable::new("notification store is down"));
            }
            self.notifications.insert(notification).await
        }

        async fn find_by_recipient(
            &self,
            recipient: AccountId,
        ) -> Result<Vec<Notification>, Unavailable> {
            self.notifications.find_by_recipient(recipient).await
        }

        async fn find_announcements_by_recipient(
            &self,
            recipient: AccountId,
            unread_only: bool,
            limit: usize,
        ) -> Result<Vec<Notification>, Unavailable> {
            self.notifications
                .find_announcements_by_recipient(recipient, unread_only, limit)
                .await
        }

        async fn mark_all_read(
            &self,
            recipient: AccountId,
            at: SystemTime,
        ) -> Result<(), Unavailable> {
            self.notifications.mark_all_read(recipient, at).await
        }

        async fn count_read_by_announcement(
            &self,
            read_until: &std::collections::BTreeMap<
                domain::notification::AnnouncementId,
                Option<SystemTime>,
            >,
        ) -> Result<
            std::collections::BTreeMap<domain::notification::AnnouncementId, u32>,
            Unavailable,
        > {
            self.notifications
                .count_read_by_announcement(read_until)
                .await
        }
    }

    #[tokio::test]
    async fn a_notification_that_could_not_be_recorded_is_not_sent_until_redelivery() {
        let subscriber = PushNotificationSubscriber::new(
            RecordingPushSender::default(),
            all_on(),
            FlakyNotifications::default(),
            FixedClock(oct26()),
        );
        let event = confirmed(Uuid::new_v4(), 1);

        *subscriber.notifications.down.lock().unwrap() = true;
        assert!(subscriber.handle(&event).await.is_err());
        assert!(
            subscriber.sender().sent().is_empty(),
            "お知らせを残せなければ送らない"
        );

        *subscriber.notifications.down.lock().unwrap() = false;
        subscriber.handle(&event).await.unwrap();
        assert_eq!(subscriber.sender().sent(), [to_student(1), to_coach(1)]);
        assert_eq!(
            subscriber
                .notifications
                .notifications
                .all()
                .iter()
                .map(Notification::push)
                .collect::<Vec<_>>(),
            [to_student(1), to_coach(1)]
        );
    }
}
