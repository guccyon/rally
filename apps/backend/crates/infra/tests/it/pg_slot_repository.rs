//! `PgSlotRepository`（`scheduling.slots`）の検証。重なる枠の拒否（並行な公開を含む）と、
//! 検索の絞り込み・ページング。コーチの枠の読み取り（`slots_of_coach`）と、それを読むコーチの自分の枠の一覧。
//! 枠に結びつけたレッスンメニュー（`lesson_menu_id`）の読み書きと、検索・一覧に添えるメニュー。
//! 枠の変更（`update`）と、それを使うコーチの枠の取り下げ（並行な予約との直列化を含む）。
//!
//! Postgres が要るので既定では走らない（`#[ignore]`）。`DATABASE_URL` を設定して
//! `cargo test -p infra -- --include-ignored` で走らせる。

use std::{
    collections::BTreeSet,
    num::NonZeroUsize,
    time::{Duration, SystemTime},
};

use application::{
    catalog::{CatalogLessonMenuLookup, LessonMenuRepository},
    identity::account_id_uuid,
    in_memory::{FixedClock, RecordingAnalyticsSink},
    profile::ProfileCoachIntroductionLookup,
    scheduling::{
        AddToCalendarError, BookingRepository, ListCoachSlots, ListCoachSlotsQuery, PublishSlot,
        PublishSlotCommand, PublishSlotError, ReserveSlotError, SearchSlots, SearchSlotsQuery,
        SlotRepository, WithdrawSlot, WithdrawSlotCommand, WithdrawSlotError,
    },
};
use domain::{
    catalog::Sport,
    catalog::{
        LessonDuration, LessonFormat, LessonMenu, LessonMenuContent, LessonMenuDescription,
        LessonMenuName,
    },
    identity::AccountId,
    scheduling::{
        Booking, SchedulingError, SeriesOccurrence, SeriesOccurrenceOutcome, SeriesWeeks, Slot,
        SlotCapacity, SlotId, SlotStatus, WeeklySlotSeries,
    },
};
use infra::{PgAccountRepository, PgBookingRepository, PgLessonMenuRepository, PgSlotRepository};
use sqlx::PgPool;

use crate::support;

/// 2026-11-01T00:00:00Z
const BASE: Duration = Duration::from_secs(1_793_491_200);

fn at(hour: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + BASE + Duration::from_secs(hour * 3600)
}

/// コーチのアカウントと identity.coaches（slots.coach_id の外部キー）・identity.coach_sports の行を作る。
async fn coach(pool: &PgPool) -> AccountId {
    let id: sqlx::types::Uuid = sqlx::query_scalar(
        "INSERT INTO identity.accounts (role, email, display_name)
         VALUES ('coach', gen_random_uuid()::text || '@example.com', 'コーチ')
         RETURNING account_id",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO identity.coaches (coach_id) VALUES ($1)")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    // 検索がコーチの紹介を引く（提供スポーツのないコーチは読めない）
    sqlx::query("INSERT INTO identity.coach_sports (coach_id, sport) VALUES ($1, 'tennis')")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    account_id_uuid::from_uuid(id)
}

type PgLessonMenuLookup = CatalogLessonMenuLookup<PgLessonMenuRepository>;

fn lesson_menus(pool: &PgPool) -> PgLessonMenuLookup {
    CatalogLessonMenuLookup::new(PgLessonMenuRepository::new(pool.clone()))
}

fn publish_slot(
    pool: &PgPool,
) -> PublishSlot<PgSlotRepository, PgLessonMenuLookup, RecordingAnalyticsSink, FixedClock> {
    PublishSlot::new(
        PgSlotRepository::new(pool.clone()),
        lesson_menus(pool),
        RecordingAnalyticsSink::default(),
        FixedClock(at(0)),
    )
}

fn command(coach_id: AccountId, sport: Sport, from: u64, to: u64) -> PublishSlotCommand {
    PublishSlotCommand {
        coach_id,
        sport,
        starts_at: at(from),
        ends_at: at(to),
        capacity: SlotCapacity::ONE,
        lesson_menu_id: None,
    }
}

fn query(limit: usize) -> SearchSlotsQuery {
    SearchSlotsQuery {
        sport: Sport::Tennis,
        coach_id: None,
        starts_after: None,
        starts_before: None,
        limit: NonZeroUsize::new(limit).unwrap(),
        cursor: None,
        student_id: None,
    }
}

async fn set_status(pool: &PgPool, slot: &Slot, status: &str) {
    sqlx::query("UPDATE scheduling.slots SET status = $1 WHERE slot_id = $2")
        .bind(status)
        .bind(application::scheduling::slot_id_uuid::to_uuid(slot.id()))
        .execute(pool)
        .await
        .unwrap();
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn published_slot_round_trips(pool: PgPool) {
    let coach_id = coach(&pool).await;
    let published = publish_slot(&pool)
        .execute(command(coach_id, Sport::Golf, 10, 11))
        .await
        .unwrap();

    let found = SearchSlots::new(
        PgSlotRepository::new(pool.clone()),
        lesson_menus(&pool),
        ProfileCoachIntroductionLookup::new(PgAccountRepository::new(pool.clone())),
        FixedClock(at(0)),
    )
    .execute(SearchSlotsQuery {
        sport: Sport::Golf,
        ..query(20)
    })
    .await
    .unwrap();
    assert_eq!(found.items, vec![published]);
    assert_eq!(found.items[0].status(), SlotStatus::Open);
    assert_eq!(
        found.coaches[&coach_id].display_name.as_str(),
        "コーチ",
        "枠のコーチの紹介を identity から引く"
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn capacity_and_remaining_seats_round_trip(pool: PgPool) {
    let coach_id = coach(&pool).await;
    let published = publish_slot(&pool)
        .execute(PublishSlotCommand {
            capacity: SlotCapacity::new(3).unwrap(),
            ..command(coach_id, Sport::Tennis, 10, 11)
        })
        .await
        .unwrap();
    let slots = PgSlotRepository::new(pool.clone());
    let read = || async {
        slots
            .slots_of_coach(coach_id)
            .await
            .unwrap()
            .into_iter()
            .next()
            .unwrap()
    };
    assert_eq!(read().await, published);
    assert_eq!(read().await.capacity().value(), 3);
    assert_eq!(read().await.remaining_seats(), 3);

    // 席の数は予約の行から数える（未確定も確定も数え、キャンセルは数えない）
    let (first, second) = (support::student(&pool).await, support::student(&pool).await);
    let confirmed = support::confirmed_booking(&pool, first, &published).await;
    let bookings = PgBookingRepository::new(pool.clone());
    let id = bookings.next_id();
    bookings
        .reserve(published.id(), second, |slot, existing| {
            Booking::reserve(id, second, false, slot, existing, at(0))
        })
        .await
        .unwrap();
    let slot = read().await;
    assert_eq!((slot.seats().pending(), slot.seats().confirmed()), (1, 1));
    assert_eq!(slot.remaining_seats(), 1);
    assert_eq!(slot.status(), SlotStatus::Open);
    let found = SearchSlots::new(
        slots.clone(),
        lesson_menus(&pool),
        ProfileCoachIntroductionLookup::new(PgAccountRepository::new(pool.clone())),
        FixedClock(at(0)),
    )
    .execute(query(20))
    .await
    .unwrap();
    assert_eq!(found.items, vec![slot]);

    bookings
        .update(confirmed.id(), |booking, slot| {
            booking.cancel(first, slot, at(1), true, None).map(|_| ())
        })
        .await
        .unwrap();
    assert_eq!(read().await.remaining_seats(), 2);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn overlapping_slot_of_the_same_coach_is_rejected(pool: PgPool) {
    let coach_id = coach(&pool).await;
    let other_coach = coach(&pool).await;
    let use_case = publish_slot(&pool);
    let first = use_case
        .execute(command(coach_id, Sport::Tennis, 10, 12))
        .await
        .unwrap();

    for (from, to) in [(10, 12), (11, 13), (9, 11), (9, 13)] {
        let result = use_case
            .execute(command(coach_id, Sport::Soccer, from, to))
            .await;
        assert!(
            matches!(
                &result,
                Err(PublishSlotError::Invalid(SchedulingError::SlotOverlaps { existing }))
                    if *existing == first.id()
            ),
            "{from}-{to}: {result:?}"
        );
    }
    // 隣り合う枠・別のコーチの枠は公開できる
    use_case
        .execute(command(coach_id, Sport::Tennis, 12, 13))
        .await
        .unwrap();
    use_case
        .execute(command(other_coach, Sport::Tennis, 10, 12))
        .await
        .unwrap();
    // 予約済みの枠（確定した予約で埋まった枠）も時間を占め、閉じた枠は占めない
    support::confirmed_booking(&pool, support::student(&pool).await, &first).await;
    let result = use_case
        .execute(command(coach_id, Sport::Tennis, 10, 11))
        .await;
    assert!(
        matches!(
            &result,
            Err(PublishSlotError::Invalid(SchedulingError::SlotOverlaps { existing }))
                if *existing == first.id()
        ),
        "{result:?}"
    );
    set_status(&pool, &first, "closed").await;
    use_case
        .execute(command(coach_id, Sport::Tennis, 10, 11))
        .await
        .unwrap();

    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM scheduling.slots")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 4);
    assert_eq!(use_case.analytics().events().len(), 4);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn concurrent_overlapping_publishes_save_only_one(pool: PgPool) {
    let coach_id = coach(&pool).await;
    for round in 0..10 {
        let hour = round * 10;
        let a = publish_slot(&pool);
        let b = publish_slot(&pool);
        let (ra, rb) = tokio::join!(
            a.execute(command(coach_id, Sport::Tennis, hour, hour + 2)),
            b.execute(command(coach_id, Sport::Tennis, hour + 1, hour + 3)),
        );
        assert_eq!(
            [ra.is_ok(), rb.is_ok()].iter().filter(|ok| **ok).count(),
            1,
            "round {round}: {ra:?} / {rb:?}"
        );
    }
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM scheduling.slots")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 10);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn search_filters_open_slots_and_pages_in_start_order(pool: PgPool) {
    let coach_a = coach(&pool).await;
    let coach_b = coach(&pool).await;
    let use_case = publish_slot(&pool);
    let publish = async |coach_id, sport, hour| {
        use_case
            .execute(command(coach_id, sport, hour, hour + 1))
            .await
            .unwrap()
    };
    let past = publish(coach_a, Sport::Tennis, 1).await;
    let t13 = publish(coach_a, Sport::Tennis, 13).await;
    let t11 = publish(coach_a, Sport::Tennis, 11).await;
    let _soccer = publish(coach_a, Sport::Soccer, 12).await;
    let b11 = publish(coach_b, Sport::Tennis, 11).await;
    let t14 = publish(coach_b, Sport::Tennis, 14).await;
    let booked = publish(coach_a, Sport::Tennis, 15).await;
    support::confirmed_booking(&pool, support::student(&pool).await, &booked).await;

    // 現在時刻は 10 時（過去の枠は出ない）
    let search = SearchSlots::new(
        PgSlotRepository::new(pool.clone()),
        lesson_menus(&pool),
        ProfileCoachIntroductionLookup::new(PgAccountRepository::new(pool.clone())),
        FixedClock(at(10)),
    );
    let ids = |slots: &[Slot]| slots.iter().map(Slot::id).collect::<Vec<_>>();

    // 同じ開始時刻はスロット ID の順
    let (first_11, second_11) = if t11.id() < b11.id() {
        (&t11, &b11)
    } else {
        (&b11, &t11)
    };
    let all = search.execute(query(20)).await.unwrap();
    assert_eq!(
        ids(&all.items),
        [first_11.id(), second_11.id(), t13.id(), t14.id()]
    );
    assert_eq!(all.next_cursor, None);

    // ページング
    let page1 = search.execute(query(3)).await.unwrap();
    assert_eq!(ids(&page1.items), [first_11.id(), second_11.id(), t13.id()]);
    let page2 = search
        .execute(SearchSlotsQuery {
            cursor: page1.next_cursor,
            ..query(3)
        })
        .await
        .unwrap();
    assert_eq!(ids(&page2.items), [t14.id()]);
    assert_eq!(page2.next_cursor, None);

    // コーチと期間で絞る
    let by_coach = search
        .execute(SearchSlotsQuery {
            coach_id: Some(coach_b),
            ..query(20)
        })
        .await
        .unwrap();
    assert_eq!(ids(&by_coach.items), [b11.id(), t14.id()]);
    let by_period = search
        .execute(SearchSlotsQuery {
            starts_after: Some(at(1)),
            starts_before: Some(at(13)),
            ..query(20)
        })
        .await
        .unwrap();
    assert_eq!(
        ids(&by_period.items),
        [past.id(), first_11.id(), second_11.id()]
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn search_by_coach_combines_with_the_sport_period_and_paging(pool: PgPool) {
    let coach_a = coach(&pool).await;
    let coach_b = coach(&pool).await;
    let use_case = publish_slot(&pool);
    let publish = async |coach_id, sport, hour| {
        use_case
            .execute(command(coach_id, sport, hour, hour + 1))
            .await
            .unwrap()
    };
    let a11 = publish(coach_a, Sport::Tennis, 11).await;
    let a13 = publish(coach_a, Sport::Tennis, 13).await;
    let a15 = publish(coach_a, Sport::Tennis, 15).await;
    let a_soccer = publish(coach_a, Sport::Soccer, 17).await;
    publish(coach_b, Sport::Tennis, 12).await;
    publish(coach_b, Sport::Tennis, 14).await;

    let search = SearchSlots::new(
        PgSlotRepository::new(pool.clone()),
        lesson_menus(&pool),
        ProfileCoachIntroductionLookup::new(PgAccountRepository::new(pool.clone())),
        FixedClock(at(10)),
    );
    let ids = |slots: &[Slot]| slots.iter().map(Slot::id).collect::<Vec<_>>();
    let by_coach = |limit| SearchSlotsQuery {
        coach_id: Some(coach_a),
        ..query(limit)
    };

    let page = search
        .execute(SearchSlotsQuery {
            starts_after: Some(at(12)),
            starts_before: Some(at(15)),
            ..by_coach(20)
        })
        .await
        .unwrap();
    assert_eq!(ids(&page.items), [a13.id()], "コーチと期間の両方で絞る");
    assert_eq!(
        page.coaches.keys().copied().collect::<Vec<_>>(),
        [coach_a],
        "紹介はそのコーチの分だけ"
    );

    let page = search
        .execute(SearchSlotsQuery {
            sport: Sport::Soccer,
            ..by_coach(20)
        })
        .await
        .unwrap();
    assert_eq!(
        ids(&page.items),
        [a_soccer.id()],
        "コーチとスポーツの両方で絞る"
    );

    let first = search.execute(by_coach(2)).await.unwrap();
    assert_eq!(ids(&first.items), [a11.id(), a13.id()]);
    let second = search
        .execute(SearchSlotsQuery {
            cursor: first.next_cursor,
            ..by_coach(2)
        })
        .await
        .unwrap();
    assert_eq!(ids(&second.items), [a15.id()]);
    assert_eq!(second.next_cursor, None);

    // 枠のない ID は空の一覧
    let none = search
        .execute(SearchSlotsQuery {
            coach_id: Some(AccountId::from_u128(99)),
            ..query(20)
        })
        .await
        .unwrap();
    assert!(none.items.is_empty());
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn search_excludes_full_slots_and_slots_held_by_the_student_before_the_limit(pool: PgPool) {
    let coach_id = coach(&pool).await;
    let (student, other) = (support::student(&pool).await, support::student(&pool).await);
    let use_case = publish_slot(&pool);
    let publish = async |hour, capacity| {
        use_case
            .execute(PublishSlotCommand {
                capacity: SlotCapacity::new(capacity).unwrap(),
                ..command(coach_id, Sport::Tennis, hour, hour + 1)
            })
            .await
            .unwrap()
    };
    // 11 時: ほかの生徒の未確定の予約で埋まった枠。12 時: 生徒が未確定の予約で押さえたグループの枠。
    // 13 時: 生徒が確定した予約を持つグループの枠。14 時・15 時: 空いている枠
    let full = publish(11, 1).await;
    let held = publish(12, 3).await;
    let confirmed = publish(13, 3).await;
    let free14 = publish(14, 1).await;
    let free15 = publish(15, 2).await;
    let bookings = PgBookingRepository::new(pool.clone());
    let reserve = async |student: AccountId, slot: &Slot| {
        let id = bookings.next_id();
        bookings
            .reserve(slot.id(), student, move |slot, existing| {
                Booking::reserve(id, student, false, slot, existing, at(0))
            })
            .await
            .unwrap()
    };
    reserve(other, &full).await;
    let held_booking = reserve(student, &held).await;
    support::confirmed_booking(&pool, student, &confirmed).await;

    let search = SearchSlots::new(
        PgSlotRepository::new(pool.clone()),
        lesson_menus(&pool),
        ProfileCoachIntroductionLookup::new(PgAccountRepository::new(pool.clone())),
        FixedClock(at(10)),
    );
    let ids = |slots: &[Slot]| slots.iter().map(Slot::id).collect::<Vec<_>>();
    let as_student = |limit| SearchSlotsQuery {
        student_id: Some(student),
        ..query(limit)
    };

    // 満席の枠と自分が押さえた枠は出ない。件数とカーソルは除いた後で数える
    let page1 = search.execute(as_student(1)).await.unwrap();
    assert_eq!(ids(&page1.items), [free14.id()]);
    let page2 = search
        .execute(SearchSlotsQuery {
            cursor: page1.next_cursor,
            ..as_student(1)
        })
        .await
        .unwrap();
    assert_eq!(ids(&page2.items), [free15.id()]);
    assert_eq!(page2.next_cursor, None);

    // 生徒を渡さなければ自分の予約では絞らない（満席の枠は出ない）
    let all = search.execute(query(20)).await.unwrap();
    assert_eq!(
        ids(&all.items),
        [held.id(), confirmed.id(), free14.id(), free15.id()]
    );

    // キャンセルすると再び出る
    bookings
        .update(held_booking.id(), |booking, slot| {
            booking.cancel(student, slot, at(1), true, None).map(|_| ())
        })
        .await
        .unwrap();
    let after_cancel = search.execute(as_student(20)).await.unwrap();
    assert_eq!(
        ids(&after_cancel.items),
        [held.id(), free14.id(), free15.id()]
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn search_of_the_repository_respects_the_limit(pool: PgPool) {
    let coach_id = coach(&pool).await;
    let use_case = publish_slot(&pool);
    for hour in 10..15 {
        use_case
            .execute(command(coach_id, Sport::Tennis, hour, hour + 1))
            .await
            .unwrap();
    }
    let found = PgSlotRepository::new(pool.clone())
        .search(&application::scheduling::SlotCriteria {
            sport: Sport::Tennis,
            coach_id: None,
            starts_after: at(0),
            starts_before: None,
            after: None,
            held_by: None,
            limit: 2,
        })
        .await
        .unwrap();
    assert_eq!(found.len(), 2);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn slots_of_coach_reads_own_slots_of_any_status(pool: PgPool) {
    let slots = PgSlotRepository::new(pool.clone());
    let bookings = PgBookingRepository::new(pool.clone());
    let (coach_id, other_coach) = (coach(&pool).await, coach(&pool).await);
    let student = support::student(&pool).await;
    let publish = publish_slot(&pool);
    let mut published = Vec::new();
    for (from, to) in [(40, 41), (10, 11), (30, 31), (20, 21), (50, 51)] {
        published.push(
            publish
                .execute(command(coach_id, Sport::Tennis, from, to))
                .await
                .unwrap(),
        );
    }
    let [cancelled, open, confirmed, pending, closed] = published.try_into().unwrap();
    let others = publish
        .execute(command(other_coach, Sport::Tennis, 10, 11))
        .await
        .unwrap();
    set_status(&pool, &closed, "closed").await;
    support::confirmed_booking(&pool, student, &confirmed).await;
    let reserve = |slot: &Slot| {
        let id = bookings.next_id();
        bookings.reserve(slot.id(), student, move |slot, existing| {
            Booking::reserve(id, student, false, slot, existing, at(0))
        })
    };
    reserve(&pending).await.unwrap();
    reserve(&others).await.unwrap();
    let to_cancel = reserve(&cancelled).await.unwrap();
    bookings
        .update(to_cancel.id(), |booking, slot| {
            booking.cancel(student, slot, at(1), true, None).map(|_| ())
        })
        .await
        .unwrap();

    let mut found = slots.slots_of_coach(coach_id).await.unwrap();
    found.sort_by_key(|slot| slot.starts_at());
    let statuses: Vec<_> = found
        .iter()
        .map(|slot| (slot.id(), slot.status()))
        .collect();
    assert_eq!(
        statuses,
        [
            (open.id(), SlotStatus::Open),
            (pending.id(), SlotStatus::Open),
            (confirmed.id(), SlotStatus::Booked),
            (cancelled.id(), SlotStatus::Open),
            (closed.id(), SlotStatus::Closed),
        ],
        "別のコーチの枠は読まない"
    );
    assert_eq!(found[0], open);

    // ユースケースを通すと、開始時刻の古い順で、有効な予約が入っているかが添わる
    let list_coach_slots = ListCoachSlots::new(
        slots.clone(),
        lesson_menus(&pool),
        bookings,
        FixedClock(at(0)),
    );
    let list = list_coach_slots
        .execute(coach_id, ListCoachSlotsQuery::default())
        .await
        .unwrap();
    let listed: Vec<_> = list
        .items
        .iter()
        .map(|(slot, has_active_booking)| (slot.id(), *has_active_booking))
        .collect();
    assert_eq!(
        listed,
        [
            (open.id(), false),
            (pending.id(), true),
            (confirmed.id(), true),
            (cancelled.id(), false),
            (closed.id(), false),
        ]
    );

    // 日付（日本時間）で絞ると、その日に開始する枠だけ。2026 年 11 月 2 日の日本時間 0 時は `at(15)`、
    // 3 日の 0 時は `at(39)` なので、2 日に開始するのは `at(20)` と `at(30)` の枠
    let nov2 = time::Date::from_calendar_date(2026, time::Month::November, 2).unwrap();
    let list = list_coach_slots
        .execute(
            coach_id,
            ListCoachSlotsQuery {
                from: Some(nov2),
                to: Some(nov2),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        list.items
            .iter()
            .map(|(slot, has_active_booking)| (slot.id(), *has_active_booking))
            .collect::<Vec<_>>(),
        [(pending.id(), true), (confirmed.id(), true)]
    );

    let nobody = coach(&pool).await;
    assert!(slots.slots_of_coach(nobody).await.unwrap().is_empty());
}

/// コーチ `coach_id` のテニスのメニュー（1 回の時間は `minutes` 分）を保存する。
async fn menu(pool: &PgPool, id: u128, coach_id: AccountId, minutes: i64) -> LessonMenu {
    let menu = LessonMenu::restore(
        domain::catalog::LessonMenuId::from_u128(id),
        coach_id,
        LessonMenuContent {
            sport: Sport::Tennis,
            format: LessonFormat::Live(LessonDuration::from_minutes(minutes).unwrap()),
            name: LessonMenuName::new("フォア改善").unwrap(),
            description: LessonMenuDescription::default(),
        },
        true,
        at(0),
    );
    PgLessonMenuRepository::new(pool.clone())
        .insert(menu.clone())
        .await
        .unwrap();
    menu
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn lesson_menu_of_the_slot_round_trips_and_is_added_to_search_and_list(pool: PgPool) {
    let coach_id = coach(&pool).await;
    let student = support::student(&pool).await;
    let sixty = menu(&pool, 1, coach_id, 60).await;
    let forty_five = menu(&pool, 2, coach_id, 45).await;
    let publish = publish_slot(&pool);

    let bound = publish
        .execute(PublishSlotCommand {
            lesson_menu_id: Some(sixty.id()),
            ..command(coach_id, Sport::Tennis, 10, 11)
        })
        .await
        .unwrap();
    let plain = publish
        .execute(command(coach_id, Sport::Tennis, 12, 13))
        .await
        .unwrap();
    assert_eq!(bound.lesson_menu_id(), Some(sixty.id()));

    // 枠の長さ（60 分）とメニューの時間（45 分）が違えば保存しない
    let result = publish
        .execute(PublishSlotCommand {
            lesson_menu_id: Some(forty_five.id()),
            ..command(coach_id, Sport::Tennis, 14, 15)
        })
        .await;
    assert!(
        matches!(
            result,
            Err(PublishSlotError::Invalid(
                SchedulingError::SlotLengthMismatchesLessonMenu { minutes: 45 }
            ))
        ),
        "{result:?}"
    );

    // 保存した枠を読み戻すと、結びついたメニューの ID も戻る（メニューのない枠は NULL のまま）
    let slots = PgSlotRepository::new(pool.clone());
    let mut found = slots.slots_of_coach(coach_id).await.unwrap();
    found.sort_by_key(|slot| slot.starts_at());
    assert_eq!(found, vec![bound.clone(), plain.clone()]);
    assert_eq!(found[1].lesson_menu_id(), None);

    // 検索と自分の枠の一覧に、結びついたメニューが添わる
    let search = SearchSlots::new(
        PgSlotRepository::new(pool.clone()),
        lesson_menus(&pool),
        ProfileCoachIntroductionLookup::new(PgAccountRepository::new(pool.clone())),
        FixedClock(at(0)),
    );
    let page = search.execute(query(20)).await.unwrap();
    assert_eq!(
        page.items.iter().map(Slot::id).collect::<Vec<_>>(),
        [bound.id(), plain.id()]
    );
    assert_eq!(
        page.lesson_menus.keys().copied().collect::<Vec<_>>(),
        [sixty.id()]
    );
    let list_coach_slots = ListCoachSlots::new(
        PgSlotRepository::new(pool.clone()),
        lesson_menus(&pool),
        PgBookingRepository::new(pool.clone()),
        FixedClock(at(0)),
    );
    let list = list_coach_slots
        .execute(coach_id, ListCoachSlotsQuery::default())
        .await
        .unwrap();
    assert_eq!(list.lesson_menus[&sixty.id()], sixty);

    // メニューを非公開にすると、検索には添わず（生徒には見せない）、コーチの一覧には添わる
    let mut unpublished = sixty.clone();
    unpublished
        .revise(
            coach_id,
            &domain::identity::Coach::new([Sport::Tennis]).unwrap(),
            sixty.content().clone(),
            false,
        )
        .unwrap();
    PgLessonMenuRepository::new(pool.clone())
        .update(unpublished.clone())
        .await
        .unwrap();
    let page = search.execute(query(20)).await.unwrap();
    assert_eq!(page.items[0].lesson_menu_id(), Some(sixty.id()));
    assert!(page.lesson_menus.is_empty());
    let list = list_coach_slots
        .execute(coach_id, ListCoachSlotsQuery::default())
        .await
        .unwrap();
    assert_eq!(list.lesson_menus[&sixty.id()], unpublished);

    // 予約の保存先が読むスロットにも戻る（予約が写すメニューは tests/pg_booking_repository.rs）。予約で枠が埋まると
    // 検索に出ないので、検索を確かめた後で予約する
    let bookings = PgBookingRepository::new(pool.clone());
    let id = bookings.next_id();
    bookings
        .reserve(bound.id(), student, move |slot, existing| {
            Booking::reserve(id, student, false, slot, existing, at(0))
        })
        .await
        .unwrap();
    let of_student = bookings.bookings_of_student(student).await.unwrap();
    assert_eq!(of_student[0].1.lesson_menu_id(), Some(sixty.id()));
}

fn withdraw_slot(
    pool: &PgPool,
    now: u64,
) -> WithdrawSlot<PgSlotRepository, RecordingAnalyticsSink, FixedClock> {
    WithdrawSlot::new(
        PgSlotRepository::new(pool.clone()),
        RecordingAnalyticsSink::default(),
        FixedClock(at(now)),
    )
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn withdrawn_slot_is_closed_and_frees_the_time(pool: PgPool) {
    let slots = PgSlotRepository::new(pool.clone());
    let bookings = PgBookingRepository::new(pool.clone());
    let coach_id = coach(&pool).await;
    let student = support::student(&pool).await;
    let publish = publish_slot(&pool);
    let open = publish
        .execute(command(coach_id, Sport::Tennis, 10, 11))
        .await
        .unwrap();
    let pending = publish
        .execute(command(coach_id, Sport::Tennis, 20, 21))
        .await
        .unwrap();
    let id = bookings.next_id();
    bookings
        .reserve(pending.id(), student, move |slot, existing| {
            Booking::reserve(id, student, false, slot, existing, at(0))
        })
        .await
        .unwrap();

    let withdrawn = withdraw_slot(&pool, 1)
        .execute(WithdrawSlotCommand {
            coach_id,
            slot_id: open.id(),
        })
        .await
        .unwrap();
    assert_eq!(withdrawn.status(), SlotStatus::Closed);

    // 予約の入った枠・始まった枠・ない枠は取り下げられず、何も変えない
    for (slot_id, now, expected) in [
        (
            pending.id(),
            1,
            Some(SchedulingError::SlotHasActiveBookings { active: 1 }),
        ),
        (
            open.id(),
            1,
            Some(SchedulingError::SlotNotOpen {
                status: SlotStatus::Closed,
            }),
        ),
        (SlotId::from_u128(99), 1, None),
    ] {
        let error = withdraw_slot(&pool, now)
            .execute(WithdrawSlotCommand { coach_id, slot_id })
            .await
            .unwrap_err();
        match (error, expected) {
            (WithdrawSlotError::Invalid(error), Some(expected)) => assert_eq!(error, expected),
            (WithdrawSlotError::SlotNotFound, None) => {}
            (error, expected) => panic!("{error:?} / {expected:?}"),
        }
    }

    let mut found = slots.slots_of_coach(coach_id).await.unwrap();
    found.sort_by_key(|slot| slot.starts_at());
    let statuses: Vec<_> = found
        .iter()
        .map(|slot| (slot.id(), slot.status(), slot.seats().active()))
        .collect();
    assert_eq!(
        statuses,
        [
            (open.id(), SlotStatus::Closed, 0),
            (pending.id(), SlotStatus::Open, 1),
        ]
    );
    // 閉じた枠と未確定の予約で埋まった枠は生徒の検索に出ず、閉じた枠と同じ時間に新しい枠を公開できる
    let searched = SearchSlots::new(
        slots.clone(),
        lesson_menus(&pool),
        ProfileCoachIntroductionLookup::new(PgAccountRepository::new(pool.clone())),
        FixedClock(at(0)),
    )
    .execute(query(20))
    .await
    .unwrap();
    assert!(searched.items.is_empty());
    publish
        .execute(command(coach_id, Sport::Tennis, 10, 11))
        .await
        .unwrap();
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn withdrawal_and_a_concurrent_reservation_do_not_both_succeed(pool: PgPool) {
    let coach_id = coach(&pool).await;
    let bookings = PgBookingRepository::new(pool.clone());
    for round in 0..10 {
        let student = support::student(&pool).await;
        let slot = publish_slot(&pool)
            .execute(command(coach_id, Sport::Tennis, 10 + round, 11 + round))
            .await
            .unwrap();
        let id = bookings.next_id();
        let withdraw = withdraw_slot(&pool, 1);
        let (reserved, withdrawn) = tokio::join!(
            bookings.reserve(slot.id(), student, move |slot, existing| {
                Booking::reserve(id, student, false, slot, existing, at(0))
            }),
            withdraw.execute(WithdrawSlotCommand {
                coach_id,
                slot_id: slot.id(),
            }),
        );
        match (reserved, withdrawn) {
            (Ok(_), Err(WithdrawSlotError::Invalid(error))) => {
                assert_eq!(error, SchedulingError::SlotHasActiveBookings { active: 1 })
            }
            (Err(ReserveSlotError::Rejected(error)), Ok(withdrawn)) => {
                assert_eq!(
                    error,
                    SchedulingError::SlotNotOpen {
                        status: SlotStatus::Closed
                    }
                );
                assert_eq!(withdrawn.status(), SlotStatus::Closed);
            }
            (reserved, withdrawn) => panic!("{reserved:?} / {withdrawn:?}"),
        }
    }
}

// ---- 毎週のまとめ公開（add_series_to_calendar） ----

const WEEK_HOURS: u64 = 168;

fn series_of(coach_id: AccountId, from: u64, to: u64, weeks: u8) -> WeeklySlotSeries {
    WeeklySlotSeries::new(
        coach_id,
        Sport::Tennis,
        at(from),
        at(to),
        SeriesWeeks::new(weeks).unwrap(),
        SlotCapacity::ONE,
        None,
    )
    .unwrap()
}

/// 本物の `plan`（domain の判定）を通して、まとめて保存する（現在時刻は 0 時、公開しない週なし）。
async fn publish_series(
    slots: &PgSlotRepository,
    coach_id: AccountId,
    series: &WeeklySlotSeries,
) -> Result<Vec<SeriesOccurrence>, AddToCalendarError> {
    slots
        .add_series_to_calendar(coach_id, series.span(), |calendar| {
            series.plan(calendar, at(0), &BTreeSet::new(), |starts_at, ends_at| {
                Slot::publish(
                    slots.next_id(),
                    coach_id,
                    Sport::Tennis,
                    starts_at,
                    ends_at,
                    SlotCapacity::ONE,
                )
            })
        })
        .await
}

fn publishable(occurrences: &[SeriesOccurrence]) -> Vec<Slot> {
    occurrences
        .iter()
        .filter_map(|o| match &o.outcome {
            SeriesOccurrenceOutcome::Publishable(slot) => Some(slot.clone()),
            _ => None,
        })
        .collect()
}

async fn slot_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM scheduling.slots")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn series_saves_every_publishable_slot_and_reads_them_back(pool: PgPool) {
    let coach_id = coach(&pool).await;
    let slots = PgSlotRepository::new(pool.clone());

    let occurrences = publish_series(&slots, coach_id, &series_of(coach_id, 100, 101, 4))
        .await
        .unwrap();

    let saved = publishable(&occurrences);
    assert_eq!(saved.len(), 4);
    let mut read = slots.slots_of_coach(coach_id).await.unwrap();
    read.sort_by_key(Slot::starts_at);
    assert_eq!(read, saved, "全部の枠が同じ中身で読み戻せる");
    assert_eq!(
        read.iter().map(Slot::starts_at).collect::<Vec<_>>(),
        (0..4).map(|k| at(100 + WEEK_HOURS * k)).collect::<Vec<_>>()
    );
    assert!(read.iter().all(|s| s.status() == SlotStatus::Open));
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn series_sees_existing_slots_in_its_span_and_reports_overlaps(pool: PgPool) {
    let coach_id = coach(&pool).await;
    let other_coach = coach(&pool).await;
    let slots = PgSlotRepository::new(pool.clone());
    let use_case = publish_slot(&pool);
    // 第 2 回（268 時）と重なる枠。別のコーチの同じ時間の枠は関係しない
    let existing = use_case
        .execute(command(
            coach_id,
            Sport::Tennis,
            100 + WEEK_HOURS,
            102 + WEEK_HOURS,
        ))
        .await
        .unwrap();
    use_case
        .execute(command(other_coach, Sport::Tennis, 100, 101))
        .await
        .unwrap();

    let occurrences = publish_series(&slots, coach_id, &series_of(coach_id, 100, 101, 3))
        .await
        .unwrap();

    assert!(matches!(
        occurrences[0].outcome,
        SeriesOccurrenceOutcome::Publishable(_)
    ));
    assert!(
        matches!(
            occurrences[1].outcome,
            SeriesOccurrenceOutcome::Overlaps { existing: id } if id == existing.id()
        ),
        "{:?}",
        occurrences[1]
    );
    assert!(matches!(
        occurrences[2].outcome,
        SeriesOccurrenceOutcome::Publishable(_)
    ));
    // 既存 1 + 別のコーチ 1 + 公開した 2。重なった回は保存しない
    assert_eq!(slot_count(&pool).await, 4);
    assert_eq!(slots.slots_of_coach(coach_id).await.unwrap().len(), 3);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn series_with_nothing_publishable_runs_no_insert_and_succeeds(pool: PgPool) {
    let coach_id = coach(&pool).await;
    let slots = PgSlotRepository::new(pool.clone());
    let use_case = publish_slot(&pool);
    for k in 0..2 {
        use_case
            .execute(command(
                coach_id,
                Sport::Tennis,
                100 + WEEK_HOURS * k,
                101 + WEEK_HOURS * k,
            ))
            .await
            .unwrap();
    }

    let occurrences = publish_series(&slots, coach_id, &series_of(coach_id, 100, 101, 2))
        .await
        .unwrap();

    assert!(publishable(&occurrences).is_empty());
    assert_eq!(slot_count(&pool).await, 2);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn series_leaves_nothing_when_the_insert_fails_midway(pool: PgPool) {
    let coach_id = coach(&pool).await;
    let slots = PgSlotRepository::new(pool.clone());
    let kept = publish_slot(&pool)
        .execute(command(coach_id, Sport::Tennis, 10, 11))
        .await
        .unwrap();

    // plan が同じ SlotId の枠を 2 つ Publishable で返す → 主キーの衝突で INSERT が落ちる
    let same_id = slots.next_id();
    let result = slots
        .add_series_to_calendar(coach_id, (at(100), at(300)), |_calendar| {
            let slot = |from: u64| {
                Slot::publish(
                    same_id,
                    coach_id,
                    Sport::Tennis,
                    at(from),
                    at(from + 1),
                    SlotCapacity::ONE,
                )
                .unwrap()
            };
            Ok(vec![
                SeriesOccurrence {
                    starts_at: at(100),
                    ends_at: at(101),
                    outcome: SeriesOccurrenceOutcome::Publishable(slot(100)),
                },
                SeriesOccurrence {
                    starts_at: at(268),
                    ends_at: at(269),
                    outcome: SeriesOccurrenceOutcome::Publishable(slot(268)),
                },
            ])
        })
        .await;

    assert!(
        matches!(result, Err(AddToCalendarError::Unavailable(_))),
        "{result:?}"
    );
    assert_eq!(slot_count(&pool).await, 1, "どちらの枠も残らない");
    assert_eq!(slots.slots_of_coach(coach_id).await.unwrap(), vec![kept]);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn series_leaves_nothing_when_plan_fails(pool: PgPool) {
    let coach_id = coach(&pool).await;
    let slots = PgSlotRepository::new(pool.clone());

    // plan が、カレンダーに枠を入れた後で Err を返しても、何も保存しない
    let result = slots
        .add_series_to_calendar(coach_id, (at(100), at(300)), |calendar| {
            calendar.publish(
                Slot::publish(
                    SlotId::from_u128(1),
                    coach_id,
                    Sport::Tennis,
                    at(100),
                    at(101),
                    SlotCapacity::ONE,
                )
                .unwrap(),
            )?;
            Err(SchedulingError::NothingToPublish)
        })
        .await;

    assert!(
        matches!(
            result,
            Err(AddToCalendarError::Rejected(
                SchedulingError::NothingToPublish
            ))
        ),
        "{result:?}"
    );
    assert_eq!(slot_count(&pool).await, 0);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn concurrent_overlapping_series_save_only_one_of_them(pool: PgPool) {
    let coach_id = coach(&pool).await;
    let slots = PgSlotRepository::new(pool.clone());
    for round in 0..10_u64 {
        // 公開できる範囲（現在から 366 日 = 8784 時間）に 10 周が収まるよう、周の間隔は 500 時間（1 周は約 340 時間）
        let hour = 100 + round * 500;
        // 3 回とも互いに重なる 2 つの並び（A は hour〜hour+2、B は hour+1〜hour+3）
        let a = series_of(coach_id, hour, hour + 2, 3);
        let b = series_of(coach_id, hour + 1, hour + 3, 3);
        let (ra, rb) = tokio::join!(
            publish_series(&slots, coach_id, &a),
            publish_series(&slots, coach_id, &b),
        );
        let counts = [
            publishable(&ra.unwrap()).len(),
            publishable(&rb.unwrap()).len(),
        ];
        assert!(
            counts == [3, 0] || counts == [0, 3],
            "round {round}: 重なる並びが両方は保存されない: {counts:?}"
        );
    }
    assert_eq!(slot_count(&pool).await, 30);
    let overlapping_pairs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM scheduling.slots a JOIN scheduling.slots b
           ON a.coach_id = b.coach_id AND a.slot_id < b.slot_id
          AND a.starts_at < b.ends_at AND b.starts_at < a.ends_at",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(overlapping_pairs, 0);
}
