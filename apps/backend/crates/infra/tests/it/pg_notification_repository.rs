//! `PgNotificationRepository`（`notification.notifications`）の検証。プッシュ通知の変種ごとの往復・受け取る人ごとの
//! 新しい順・同じプッシュ通知（同じ動画の添削の依頼を含む）を 2 件にしないこと・すべて既読（最初に読んだ時刻のまま、
//! 後に作ったものは読まない。生徒とコーチのどちらも自分の分だけ）・本部からのお知らせ（コーチを持たず、送った記録を指す）の往復と、
//! 生徒 1 人の本部からのお知らせだけを新しい順に上限まで読むこと・本部からのお知らせごとの既読の数（ほかの種類と、ほかの
//! お知らせは数えない。上限の時刻があればそれまでに既読になったものだけ）・レッスンのリマインド（生徒へとコーチへの往復と、
//! (予約, 時点, 宛先) で 1 件。新しく残したかを返す）。
//!
//! Postgres が要るので既定では走らない（`#[ignore]`）。`DATABASE_URL` を設定して
//! `cargo test -p infra -- --include-ignored` で走らせる。

use crate::support;

use std::{collections::BTreeMap, time::SystemTime};

use application::notification::{AnnouncementRepository, NotificationRepository};
use domain::{
    async_lesson::{VideoId, VideoReviewId},
    identity::{AccountId, Role},
    messaging::{MessageId, MessageSender, MessageThreadId},
    notification::{
        Announcement, AnnouncementBody, AnnouncementTitle, LessonReminderTiming, Notification,
        PushNotification,
    },
    scheduling::BookingId,
};
use infra::{PgAnnouncementRepository, PgNotificationRepository};
use sqlx::PgPool;
use support::at;

/// `student` と `coach` のあいだの、変種ごとのプッシュ通知（予約の確定・新しい予約・添削の返却・メッセージ 2 通・
/// 添削の返却と同じ動画の添削の依頼）。
fn pushes(student: AccountId, coach: AccountId) -> [PushNotification; 6] {
    [
        PushNotification::BookingConfirmed {
            student_id: student,
            coach_id: coach,
            booking_id: BookingId::from_u128(1),
        },
        PushNotification::BookingReceived {
            student_id: student,
            coach_id: coach,
            booking_id: BookingId::from_u128(1),
        },
        PushNotification::VideoReviewReturned {
            student_id: student,
            coach_id: coach,
            video_id: VideoId::from_u128(2),
            review_id: VideoReviewId::from_u128(3),
        },
        PushNotification::MessageReceived {
            student_id: student,
            coach_id: coach,
            thread_id: MessageThreadId::from_u128(4),
            message_id: MessageId::from_u128(5),
            sender: MessageSender::Coach,
        },
        PushNotification::MessageReceived {
            student_id: student,
            coach_id: coach,
            thread_id: MessageThreadId::from_u128(4),
            message_id: MessageId::from_u128(6),
            sender: MessageSender::Student,
        },
        PushNotification::VideoReviewRequested {
            student_id: student,
            coach_id: coach,
            video_id: VideoId::from_u128(2),
        },
    ]
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn every_kind_of_push_round_trips_to_its_recipient_newest_first(pool: PgPool) {
    let notifications = PgNotificationRepository::new(pool.clone());
    let (student, coach) = (support::student(&pool).await, support::coach(&pool).await);
    let [
        confirmed,
        received,
        returned,
        from_coach,
        from_student,
        requested,
    ] = pushes(student, coach);

    let saved: Vec<Notification> = [
        (confirmed, 1),
        (received, 1),
        (returned, 2),
        (from_coach, 3),
        (from_student, 3),
        (requested, 2),
    ]
    .into_iter()
    .map(|(push, hour)| Notification::new(notifications.next_id(), push, at(hour)))
    .collect();
    for notification in &saved {
        notifications.insert(*notification).await.unwrap();
    }

    assert_eq!(
        notifications.find_by_recipient(student).await.unwrap(),
        [saved[3], saved[2], saved[0]],
        "生徒には予約の確定・添削の返却・コーチからのメッセージ。新しい順"
    );
    assert_eq!(
        notifications.find_by_recipient(coach).await.unwrap(),
        [saved[4], saved[5], saved[1]],
        "コーチには新しい予約・添削の依頼・生徒からのメッセージ"
    );
    assert!(
        notifications
            .find_by_recipient(support::student(&pool).await)
            .await
            .unwrap()
            .is_empty()
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn the_same_push_is_kept_once_and_ties_put_the_later_first(pool: PgPool) {
    let notifications = PgNotificationRepository::new(pool.clone());
    let (student, coach) = (support::student(&pool).await, support::coach(&pool).await);
    let [confirmed, _, returned, ..] = pushes(student, coach);

    let first = Notification::new(notifications.next_id(), confirmed, at(1));
    notifications.insert(first).await.unwrap();
    // 同じプッシュ通知は別の ID・時刻でも足さない（障害にもしない）
    notifications
        .insert(Notification::new(notifications.next_id(), confirmed, at(5)))
        .await
        .unwrap();
    let later = Notification::new(notifications.next_id(), returned, at(1));
    notifications.insert(later).await.unwrap();

    assert_eq!(
        notifications.find_by_recipient(student).await.unwrap(),
        [later, first],
        "同じ時刻は後に残したものが先"
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn the_same_review_request_is_kept_once_for_the_coach(pool: PgPool) {
    let notifications = PgNotificationRepository::new(pool.clone());
    let (student, coach) = (support::student(&pool).await, support::coach(&pool).await);
    let [.., requested] = pushes(student, coach);

    let first = Notification::new(notifications.next_id(), requested, at(1));
    notifications.insert(first).await.unwrap();
    notifications
        .insert(Notification::new(notifications.next_id(), requested, at(5)))
        .await
        .unwrap();
    let other_video = PushNotification::VideoReviewRequested {
        student_id: student,
        coach_id: coach,
        video_id: VideoId::from_u128(7),
    };
    let other = Notification::new(notifications.next_id(), other_video, at(2));
    notifications.insert(other).await.unwrap();

    assert_eq!(
        notifications.find_by_recipient(coach).await.unwrap(),
        [other, first],
        "同じ動画の依頼は 1 件。別の動画の依頼は残す"
    );

    notifications.mark_all_read(coach, at(3)).await.unwrap();
    let read_at: Vec<_> = notifications
        .find_by_recipient(coach)
        .await
        .unwrap()
        .iter()
        .map(Notification::read_at)
        .collect();
    assert_eq!(
        read_at,
        [Some(at(3)), Some(at(3))],
        "コーチも自分の分を既読にできる"
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn marking_all_read_keeps_the_first_time_and_skips_later_ones(pool: PgPool) {
    let notifications = PgNotificationRepository::new(pool.clone());
    let (student, coach) = (support::student(&pool).await, support::coach(&pool).await);
    let [confirmed, received, returned, from_coach, ..] = pushes(student, coach);
    for (push, hour) in [
        (confirmed, 1),
        (received, 1),
        (returned, 2),
        (from_coach, 9),
    ] {
        notifications
            .insert(Notification::new(notifications.next_id(), push, at(hour)))
            .await
            .unwrap();
    }

    notifications.mark_all_read(student, at(5)).await.unwrap();
    let read_at = |list: Vec<Notification>| {
        list.iter()
            .map(|n| (n.push(), n.read_at()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        read_at(notifications.find_by_recipient(student).await.unwrap()),
        [
            (from_coach, None),
            (returned, Some(at(5))),
            (confirmed, Some(at(5)))
        ],
        "既読にした時刻より後に作ったものは読まない"
    );
    assert_eq!(
        read_at(notifications.find_by_recipient(coach).await.unwrap()),
        [(received, None)],
        "ほかの人のお知らせは変えない"
    );

    notifications.mark_all_read(student, at(10)).await.unwrap();
    assert_eq!(
        read_at(notifications.find_by_recipient(student).await.unwrap()),
        [
            (from_coach, Some(at(10))),
            (returned, Some(at(5))),
            (confirmed, Some(at(5)))
        ],
        "読んだものは最初に読んだ時刻のまま"
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn an_announcement_round_trips_once_per_student(pool: PgPool) {
    let notifications = PgNotificationRepository::new(pool.clone());
    let announcements = PgAnnouncementRepository::new(pool.clone());
    let headquarters = support::register(&pool, Role::Headquarters, vec![]).await;
    let (student, other, coach) = (
        support::student(&pool).await,
        support::student(&pool).await,
        support::coach(&pool).await,
    );
    let sent = Announcement::new(
        announcements.next_id(),
        headquarters,
        AnnouncementTitle::new("メンテナンスのお知らせ").unwrap(),
        AnnouncementBody::new("11/3 は使えません").unwrap(),
        None,
        2,
        at(3),
    )
    .unwrap();
    announcements.insert(sent.clone()).await.unwrap();

    let [confirmed, ..] = pushes(student, coach);
    let first = Notification::new(notifications.next_id(), confirmed, at(1));
    let to_student = Notification::new(notifications.next_id(), sent.push_to(student), at(3));
    let to_other = Notification::new(notifications.next_id(), sent.push_to(other), at(3));
    for notification in [first, to_student, to_other] {
        notifications.insert(notification).await.unwrap();
    }
    // 同じお知らせは同じ生徒に 1 件（障害にもしない）
    notifications
        .insert(Notification::new(
            notifications.next_id(),
            sent.push_to(student),
            at(4),
        ))
        .await
        .unwrap();

    assert_eq!(
        notifications.find_by_recipient(student).await.unwrap(),
        [to_student, first],
        "本部からのお知らせも新しい順に並ぶ"
    );
    assert_eq!(
        notifications.find_by_recipient(other).await.unwrap(),
        [to_other]
    );

    notifications.mark_all_read(student, at(5)).await.unwrap();
    let read = notifications.find_by_recipient(student).await.unwrap();
    assert_eq!(read[0].push(), sent.push_to(student));
    assert_eq!(read[0].read_at(), Some(at(5)));
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn only_the_announcements_of_the_student_are_found_newest_first_up_to_the_limit(
    pool: PgPool,
) {
    let notifications = PgNotificationRepository::new(pool.clone());
    let announcements = PgAnnouncementRepository::new(pool.clone());
    let headquarters = support::register(&pool, Role::Headquarters, vec![]).await;
    let (student, other, coach) = (
        support::student(&pool).await,
        support::student(&pool).await,
        support::coach(&pool).await,
    );
    let mut sent = Vec::new();
    for minute in [3, 5, 5] {
        let announcement = Announcement::new(
            announcements.next_id(),
            headquarters,
            AnnouncementTitle::new("題").unwrap(),
            AnnouncementBody::new("本文").unwrap(),
            None,
            2,
            at(minute),
        )
        .unwrap();
        announcements.insert(announcement.clone()).await.unwrap();
        sent.push(announcement);
    }
    let [confirmed, ..] = pushes(student, coach);
    let booking = Notification::new(notifications.next_id(), confirmed, at(9));
    let received: Vec<Notification> = sent
        .iter()
        .map(|a| Notification::new(notifications.next_id(), a.push_to(student), a.sent_at()))
        .collect();
    let to_other = Notification::new(notifications.next_id(), sent[0].push_to(other), at(3));
    for notification in received.iter().copied().chain([booking, to_other]) {
        notifications.insert(notification).await.unwrap();
    }
    notifications.mark_all_read(student, at(4)).await.unwrap();

    let found = notifications
        .find_announcements_by_recipient(student, false, 50)
        .await
        .unwrap();
    assert_eq!(
        found.iter().map(Notification::id).collect::<Vec<_>>(),
        [received[2].id(), received[1].id(), received[0].id()],
        "本部からのお知らせだけを新しい順（同じ時刻は後に残したものが先）。ほかの生徒の分は出さない"
    );
    assert_eq!(found[2].read_at(), Some(at(4)), "既読も読む");
    assert!(!found[0].is_read());
    assert_eq!(
        notifications
            .find_announcements_by_recipient(student, false, 2)
            .await
            .unwrap()
            .iter()
            .map(Notification::id)
            .collect::<Vec<_>>(),
        [received[2].id(), received[1].id()],
        "上限までの新しいものだけ"
    );
    assert!(
        notifications
            .find_announcements_by_recipient(coach, false, 50)
            .await
            .unwrap()
            .is_empty()
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn unread_only_finds_the_unread_announcements_and_limits_after_filtering(pool: PgPool) {
    let notifications = PgNotificationRepository::new(pool.clone());
    let announcements = PgAnnouncementRepository::new(pool.clone());
    let headquarters = support::register(&pool, Role::Headquarters, vec![]).await;
    let (student, other) = (support::student(&pool).await, support::student(&pool).await);
    let mut received = Vec::new();
    // 3 分・5 分・7 分に送ったお知らせのうち、3 分と 7 分のものは既読
    for (minute, read) in [(3, true), (5, false), (7, true)] {
        let announcement = Announcement::new(
            announcements.next_id(),
            headquarters,
            AnnouncementTitle::new("題").unwrap(),
            AnnouncementBody::new("本文").unwrap(),
            None,
            2,
            at(minute),
        )
        .unwrap();
        announcements.insert(announcement.clone()).await.unwrap();
        let mut notification = Notification::new(
            notifications.next_id(),
            announcement.push_to(student),
            announcement.sent_at(),
        );
        if read {
            notification.mark_read(at(minute + 1));
        }
        notifications.insert(notification).await.unwrap();
        notifications
            .insert(Notification::new(
                notifications.next_id(),
                announcement.push_to(other),
                announcement.sent_at(),
            ))
            .await
            .unwrap();
        received.push(notification);
    }

    let ids = |found: Vec<Notification>| found.iter().map(Notification::id).collect::<Vec<_>>();
    assert_eq!(
        ids(notifications
            .find_announcements_by_recipient(student, true, 50)
            .await
            .unwrap()),
        [received[1].id()],
        "未読だけ。ほかの生徒の分は出さない"
    );
    assert_eq!(
        ids(notifications
            .find_announcements_by_recipient(student, true, 1)
            .await
            .unwrap()),
        [received[1].id()],
        "上限は絞ったあとに数える（新しい既読の 7 分のものに枠を取られない）"
    );
    assert_eq!(
        ids(notifications
            .find_announcements_by_recipient(student, false, 1)
            .await
            .unwrap()),
        [received[2].id()],
        "絞らなければ既読も数える"
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn read_notifications_are_counted_per_announcement(pool: PgPool) {
    let notifications = PgNotificationRepository::new(pool.clone());
    let announcements = PgAnnouncementRepository::new(pool.clone());
    let headquarters = support::register(&pool, Role::Headquarters, vec![]).await;
    let (first_student, second_student, third_student, coach) = (
        support::student(&pool).await,
        support::student(&pool).await,
        support::student(&pool).await,
        support::coach(&pool).await,
    );
    let sent = |title: &str, hour: u64| {
        Announcement::new(
            announcements.next_id(),
            headquarters,
            AnnouncementTitle::new(title).unwrap(),
            AnnouncementBody::new("本文").unwrap(),
            None,
            3,
            at(hour),
        )
        .unwrap()
    };
    let (maintenance, campaign, unread) = (
        sent("メンテナンス", 1),
        sent("キャンペーン", 2),
        sent("読まれない", 3),
    );
    for announcement in [&maintenance, &campaign, &unread] {
        announcements.insert(announcement.clone()).await.unwrap();
        for student in [first_student, second_student, third_student] {
            notifications
                .insert(Notification::new(
                    notifications.next_id(),
                    announcement.push_to(student),
                    announcement.sent_at(),
                ))
                .await
                .unwrap();
        }
    }
    // ほかの種類のお知らせ（既読）は数えない
    let [confirmed, ..] = pushes(first_student, coach);
    notifications
        .insert(Notification::new(notifications.next_id(), confirmed, at(1)))
        .await
        .unwrap();

    // 生徒 1 は時刻 2 に、生徒 2 は時刻 1 に読む（読んだ時刻より後に作ったものは読まないまま）
    notifications
        .mark_all_read(first_student, at(2))
        .await
        .unwrap();
    notifications
        .mark_all_read(second_student, at(1))
        .await
        .unwrap();

    let no_limit = |ids: &[_]| -> BTreeMap<_, Option<SystemTime>> {
        ids.iter().map(|id| (*id, None)).collect()
    };
    assert_eq!(
        notifications
            .count_read_by_announcement(&no_limit(&[maintenance.id(), campaign.id(), unread.id()]))
            .await
            .unwrap(),
        BTreeMap::from([(maintenance.id(), 2), (campaign.id(), 1)]),
        "既読のものがないお知らせは入れない"
    );
    assert_eq!(
        notifications
            .count_read_by_announcement(&no_limit(&[campaign.id()]))
            .await
            .unwrap(),
        BTreeMap::from([(campaign.id(), 1)]),
        "求めた ID だけを数える"
    );
    // 取り下げたお知らせは上限の時刻（取り下げた時刻）までに既読になったものだけ。ちょうどの時刻は数える
    assert_eq!(
        notifications
            .count_read_by_announcement(&BTreeMap::from([
                (maintenance.id(), Some(at(1))),
                (campaign.id(), Some(at(1))),
            ]))
            .await
            .unwrap(),
        BTreeMap::from([(maintenance.id(), 1)]),
        "上限より後に既読になったものは数えない"
    );
    assert!(
        notifications
            .count_read_by_announcement(&BTreeMap::new())
            .await
            .unwrap()
            .is_empty()
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn lesson_reminders_round_trip_and_are_kept_once_per_booking_timing_and_recipient(
    pool: PgPool,
) {
    let notifications = PgNotificationRepository::new(pool.clone());
    let (student, coach) = (support::student(&pool).await, support::coach(&pool).await);
    let booking = BookingId::from_u128(1);
    let [day_to_student, day_to_coach] = PushNotification::lesson_reminders(
        student,
        coach,
        booking,
        LessonReminderTiming::DayBefore,
    );
    let [hour_to_student, hour_to_coach] = PushNotification::lesson_reminders(
        student,
        coach,
        booking,
        LessonReminderTiming::HourBefore,
    );
    let [confirmed, received, ..] = pushes(student, coach);

    let mut saved = Vec::new();
    for (push, hour) in [
        (confirmed, 1),
        (received, 1),
        (day_to_student, 2),
        (day_to_coach, 2),
        (hour_to_student, 3),
        (hour_to_coach, 3),
    ] {
        let notification = Notification::new(notifications.next_id(), push, at(hour));
        assert!(
            notifications.insert(notification).await.unwrap(),
            "同じ予約の予約の確定・ほかの時点・ほかの宛先とは別の 1 件 {push:?}"
        );
        saved.push(notification);
    }
    // 同じ (予約, 時点, 宛先) は、定期の処理が何度残そうとしても 1 件
    for push in [day_to_student, day_to_coach, hour_to_student] {
        assert!(
            !notifications
                .insert(Notification::new(notifications.next_id(), push, at(4)))
                .await
                .unwrap()
        );
    }

    assert_eq!(
        notifications.find_by_recipient(student).await.unwrap(),
        [saved[4], saved[2], saved[0]],
        "生徒へのリマインドは生徒への変種で読む"
    );
    assert_eq!(
        notifications.find_by_recipient(coach).await.unwrap(),
        [saved[5], saved[3], saved[1]],
        "コーチへのリマインドはコーチへの変種で読む"
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn a_suppressed_reminder_holds_the_unique_slot_and_stays_out_of_the_list_and_unread(
    pool: PgPool,
) {
    let notifications = PgNotificationRepository::new(pool.clone());
    let (student, coach) = (support::student(&pool).await, support::coach(&pool).await);
    let booking = BookingId::from_u128(1);
    let [hour_to_student, hour_to_coach] = PushNotification::lesson_reminders(
        student,
        coach,
        booking,
        LessonReminderTiming::HourBefore,
    );
    let [_, day_to_coach] = PushNotification::lesson_reminders(
        student,
        coach,
        booking,
        LessonReminderTiming::DayBefore,
    );

    // 切っていた間に見送った生徒宛の行（見送りの印 suppressed 付き）。コーチ宛は普通に残る
    let suppressed_id = notifications.next_id();
    assert!(
        notifications
            .insert(Notification::suppressed(
                suppressed_id,
                hour_to_student,
                at(2)
            ))
            .await
            .unwrap()
    );
    let stored: bool =
        sqlx::query_scalar("SELECT suppressed FROM notification.notifications WHERE id = $1")
            .bind(uuid::Uuid::from_u128(suppressed_id.as_u128()))
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(stored, "見送りの印が DB に残る");
    let to_coach = Notification::new(notifications.next_id(), hour_to_coach, at(2));
    assert!(notifications.insert(to_coach).await.unwrap());

    // あとでオンに戻して同じ (予約, 時点, 宛先) を残そうとしても、一意に当たって残さない
    assert!(
        !notifications
            .insert(Notification::new(
                notifications.next_id(),
                hour_to_student,
                at(3)
            ))
            .await
            .unwrap(),
        "見送りの行が同じ (予約, 時点, 宛先) の枠を持っている"
    );

    assert!(
        notifications
            .find_by_recipient(student)
            .await
            .unwrap()
            .is_empty(),
        "見送りの行は受け取る人の一覧に出さない"
    );
    assert_eq!(
        notifications.find_by_recipient(coach).await.unwrap(),
        [to_coach],
        "コーチ宛は一覧に出る"
    );

    // 別の時点（前日のコーチ宛）は別の枠
    assert!(
        notifications
            .insert(Notification::new(
                notifications.next_id(),
                day_to_coach,
                at(1)
            ))
            .await
            .unwrap()
    );

    // すべて既読の対象にも入らない（読んだことにならず、未読として数えない）
    notifications.mark_all_read(student, at(5)).await.unwrap();
    let unread_suppressed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notification.notifications \
         WHERE recipient_id = $1 AND suppressed AND read_at IS NULL",
    )
    .bind(uuid::Uuid::from_u128(student.as_u128()))
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(unread_suppressed, 1, "見送りの行は既読にする操作の対象外");
}
