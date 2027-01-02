//! `PgBookingLatenessRepository`（`scheduling.booking_latenesses`）の検証。期待する振る舞い:
//! `find_many` は渡した予約 ID のうち知らせのある分だけを返す（無い分・空の指定は空）・
//! `save` は予約が無ければ `notify` を呼ばず `BookingNotFound`・`notify` が断ったら `Rejected` で行を作らない・
//! 無ければ作り、あれば 1 行のまま `minutes` と `notified_at` を置き換える（後勝ち）・
//! `withdraw` は行を消し、行が無くても `Ok`・予約が無ければ `BookingNotFound`・`check` が断ったら `Rejected` で消さない・
//! どちらの書き込みも、予約の行の `FOR UPDATE` を待ってから予約を読み（読み取りから書き込みまでが 1 トランザクション）、
//! 待っている間に予約がキャンセルされたら、その新しい状態で断る・
//! 読み戻しは `LatenessMinutes::new` を通す（表の CHECK を外して壊れた値を入れると障害として返す）。
//!
//! Postgres が要るので既定では走らない（`#[ignore]`）。`DATABASE_URL`（ジョブ専用の DB）を設定して
//! `cargo test -p infra -- --include-ignored` で走らせる。入力はすべてこの中の固定の値。

use std::{
    collections::BTreeSet,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use crate::support;

use application::scheduling::{
    BookingLatenessRepository, ChangeBookingLatenessError, booking_id_uuid,
};
use domain::{
    identity::AccountId,
    scheduling::{Booking, BookingId, BookingLateness, BookingLatenessError, LatenessMinutes},
};
use infra::PgBookingLatenessRepository;
use sqlx::PgPool;
use support::at;

fn minutes(m: u32) -> LatenessMinutes {
    LatenessMinutes::new(m).unwrap()
}

/// `support` の枠は 10 時開始。`now_hour` が 8 以上 10 未満なら知らせられる。
async fn notify(
    repo: &PgBookingLatenessRepository,
    booking: &Booking,
    student: AccountId,
    m: u32,
    now_hour: u64,
) -> Result<BookingLateness, ChangeBookingLatenessError> {
    let m = minutes(m);
    repo.save(booking.id(), move |booking| {
        BookingLateness::notify(booking, student, m, at(now_hour))
    })
    .await
}

async fn withdraw(
    repo: &PgBookingLatenessRepository,
    booking: &Booking,
    student: AccountId,
    now_hour: u64,
) -> Result<(), ChangeBookingLatenessError> {
    repo.withdraw(booking.id(), move |booking| {
        BookingLateness::ensure_withdrawable(booking, student, at(now_hour))
    })
    .await
}

async fn rows(pool: &PgPool, booking: &Booking) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM scheduling.booking_latenesses WHERE booking_id = $1")
        .bind(booking_id_uuid::to_uuid(booking.id()))
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn stored(repo: &PgBookingLatenessRepository, booking: &Booking) -> Option<BookingLateness> {
    repo.find_many(&BTreeSet::from([booking.id()]))
        .await
        .unwrap()
        .remove(&booking.id())
}

/// 新しい生徒と、その確定した予約（10 時開始）。
async fn booking_of_student(pool: &PgPool) -> (Booking, AccountId) {
    let (student, coach) = (support::student(pool).await, support::coach(pool).await);
    let slot = support::open_slot(pool, coach, 10, 11).await;
    (
        support::confirmed_booking(pool, student, &slot).await,
        student,
    )
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn find_many_returns_only_the_latenesses_that_exist(pool: PgPool) {
    let repo = PgBookingLatenessRepository::new(pool.clone());
    let student = support::student(&pool).await;
    let coach = support::coach(&pool).await;
    let mut bookings = Vec::new();
    for from in [10, 20, 30] {
        let slot = support::open_slot(&pool, coach, from, from + 1).await;
        bookings.push(support::confirmed_booking(&pool, student, &slot).await);
    }
    // 1 件目は 10 時開始（9 時に知らせる）、2 件目は 20 時開始（19 時に知らせる）。3 件目は知らせない
    let first = notify(&repo, &bookings[0], student, 10, 9).await.unwrap();
    let second = notify(&repo, &bookings[1], student, 30, 19).await.unwrap();
    let missing = BookingId::from_u128(999_999);

    let found = repo
        .find_many(&BTreeSet::from([
            bookings[0].id(),
            bookings[1].id(),
            bookings[2].id(),
            missing,
        ]))
        .await
        .unwrap();
    assert_eq!(found.len(), 2, "ある分だけ返す");
    assert_eq!(found[&bookings[0].id()], first, "保存した値がそのまま戻る");
    assert_eq!(found[&bookings[1].id()], second);

    // 渡した id の分だけ（知らせのある予約でも、渡さなければ返さない）
    let only_second = repo
        .find_many(&BTreeSet::from([bookings[1].id()]))
        .await
        .unwrap();
    assert_eq!(
        only_second.keys().copied().collect::<Vec<_>>(),
        [bookings[1].id()]
    );
    assert!(
        repo.find_many(&BTreeSet::new()).await.unwrap().is_empty(),
        "空の指定は空"
    );
    assert!(
        repo.find_many(&BTreeSet::from([missing]))
            .await
            .unwrap()
            .is_empty()
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn save_creates_then_replaces_minutes_and_notified_at_in_one_row(pool: PgPool) {
    let repo = PgBookingLatenessRepository::new(pool.clone());
    let (booking, student) = booking_of_student(&pool).await;

    let first = notify(&repo, &booking, student, 30, 8).await.unwrap();
    assert_eq!(
        (first.booking_id(), first.minutes(), first.notified_at()),
        (booking.id(), minutes(30), at(8))
    );
    assert_eq!(rows(&pool, &booking).await, 1);
    assert_eq!(stored(&repo, &booking).await, Some(first));

    // 知らせ直し（後勝ち）。行は 1 つのまま
    let second = notify(&repo, &booking, student, 5, 9).await.unwrap();
    assert_eq!(
        (second.minutes(), second.notified_at()),
        (minutes(5), at(9))
    );
    assert_eq!(
        rows(&pool, &booking).await,
        1,
        "行は 1 つのまま（置き換え）"
    );
    assert_eq!(stored(&repo, &booking).await, Some(second));
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn save_for_a_missing_booking_is_booking_not_found_without_calling_notify(pool: PgPool) {
    let repo = PgBookingLatenessRepository::new(pool.clone());
    let result = repo
        .save(BookingId::from_u128(999_999), |_| {
            panic!("予約が無いとき notify は呼ばない")
        })
        .await;
    assert!(matches!(
        result,
        Err(ChangeBookingLatenessError::BookingNotFound)
    ));
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn rejected_save_creates_nothing_and_keeps_the_stored_notice(pool: PgPool) {
    let repo = PgBookingLatenessRepository::new(pool.clone());
    let (booking, student) = booking_of_student(&pool).await;
    let stranger = support::student(&pool).await;

    // 2 時間前より前（境目の 1 秒前ではなく 1 時間前）・開始時刻ちょうど・別の生徒は断られて、行は出来ない
    for (who, now_hour, expected) in [
        (student, 7, BookingLatenessError::NotYetNotifiable),
        (student, 10, BookingLatenessError::AlreadyStarted),
        (stranger, 9, BookingLatenessError::NotOwner),
    ] {
        let result = notify(&repo, &booking, who, 10, now_hour).await;
        assert!(
            matches!(&result, Err(ChangeBookingLatenessError::Rejected(e)) if *e == expected),
            "now={now_hour}: {result:?}"
        );
        assert_eq!(rows(&pool, &booking).await, 0);
    }

    // 保存済みの知らせは、断られた知らせ直しで変わらない
    let kept = notify(&repo, &booking, student, 15, 9).await.unwrap();
    let result = notify(&repo, &booking, student, 30, 10).await;
    assert!(matches!(
        result,
        Err(ChangeBookingLatenessError::Rejected(
            BookingLatenessError::AlreadyStarted
        ))
    ));
    assert_eq!(stored(&repo, &booking).await, Some(kept));
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn withdraw_deletes_the_row_and_is_ok_when_there_is_none(pool: PgPool) {
    let repo = PgBookingLatenessRepository::new(pool.clone());
    let (booking, student) = booking_of_student(&pool).await;

    // 行が無くても Ok
    withdraw(&repo, &booking, student, 9).await.unwrap();
    assert_eq!(rows(&pool, &booking).await, 0);

    notify(&repo, &booking, student, 20, 9).await.unwrap();
    assert_eq!(rows(&pool, &booking).await, 1);
    withdraw(&repo, &booking, student, 9).await.unwrap();
    assert_eq!(rows(&pool, &booking).await, 0);
    assert_eq!(stored(&repo, &booking).await, None);
    // 2 回目も Ok
    withdraw(&repo, &booking, student, 9).await.unwrap();

    // 知らせ直せる
    let again = notify(&repo, &booking, student, 10, 9).await.unwrap();
    assert_eq!(stored(&repo, &booking).await, Some(again));
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn withdraw_for_a_missing_booking_is_booking_not_found_and_a_rejection_keeps_the_row(
    pool: PgPool,
) {
    let repo = PgBookingLatenessRepository::new(pool.clone());
    let result = repo
        .withdraw(BookingId::from_u128(999_999), |_| {
            panic!("予約が無いとき check は呼ばない")
        })
        .await;
    assert!(matches!(
        result,
        Err(ChangeBookingLatenessError::BookingNotFound)
    ));

    let (booking, student) = booking_of_student(&pool).await;
    let stranger = support::student(&pool).await;
    let kept = notify(&repo, &booking, student, 15, 9).await.unwrap();
    // 開始時刻ちょうどは取り消せない・別の生徒も取り消せない
    for (who, now_hour, expected) in [
        (student, 10, BookingLatenessError::AlreadyStarted),
        (stranger, 9, BookingLatenessError::NotOwner),
    ] {
        let result = withdraw(&repo, &booking, who, now_hour).await;
        assert!(
            matches!(&result, Err(ChangeBookingLatenessError::Rejected(e)) if *e == expected),
            "now={now_hour}: {result:?}"
        );
        assert_eq!(stored(&repo, &booking).await, Some(kept.clone()));
    }
}

/// 予約の行を別の接続が `FOR UPDATE` で握っている間、`save`・`withdraw` は待つ。握りが解けたら、
/// そのあとの予約の状態（キャンセル済み）を読んで断る。読み取りから書き込みまでが 1 トランザクションで、
/// 予約の更新と直列になる証拠。
#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn writes_wait_for_the_booking_row_lock_and_then_see_the_cancellation(pool: PgPool) {
    for is_save in [true, false] {
        let repo = PgBookingLatenessRepository::new(pool.clone());
        let (booking, student) = booking_of_student(&pool).await;
        if !is_save {
            notify(&repo, &booking, student, 15, 9).await.unwrap();
        }
        let id = booking_id_uuid::to_uuid(booking.id());

        // 別の接続が予約の行を握り、キャンセルに書き換える（まだコミットしない）
        let mut holder = pool.begin().await.unwrap();
        sqlx::query("SELECT booking_id FROM scheduling.bookings WHERE booking_id = $1 FOR UPDATE")
            .bind(id)
            .execute(&mut *holder)
            .await
            .unwrap();
        sqlx::query(
            "UPDATE scheduling.bookings SET status = 'cancelled', cancelled_at = now() WHERE booking_id = $1",
        )
        .bind(id)
        .execute(&mut *holder)
        .await
        .unwrap();

        let called = Arc::new(AtomicBool::new(false));
        let task = {
            let (repo, called) = (repo.clone(), called.clone());
            let booking_id = booking.id();
            tokio::spawn(async move {
                if is_save {
                    repo.save(booking_id, move |b| {
                        called.store(true, Ordering::SeqCst);
                        BookingLateness::notify(b, student, minutes(10), at(9))
                    })
                    .await
                    .map(|_| ())
                } else {
                    repo.withdraw(booking_id, move |b| {
                        called.store(true, Ordering::SeqCst);
                        BookingLateness::ensure_withdrawable(b, student, at(9))
                    })
                    .await
                }
            })
        };
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(!task.is_finished(), "is_save={is_save}: 行の握りを待つ");
        assert!(
            !called.load(Ordering::SeqCst),
            "is_save={is_save}: 握りが解けるまでクロージャを呼ばない（予約を読む前に判定しない）"
        );

        holder.commit().await.unwrap();
        let result = tokio::time::timeout(Duration::from_secs(10), task)
            .await
            .expect("握りが解けたら終わる")
            .unwrap();
        assert!(
            matches!(
                result,
                Err(ChangeBookingLatenessError::Rejected(
                    BookingLatenessError::InvalidBookingState
                ))
            ),
            "is_save={is_save}: {result:?}"
        );
        assert_eq!(
            rows(&pool, &booking).await,
            i64::from(!is_save),
            "is_save={is_save}: 断られたので save は作らず withdraw は消さない"
        );
    }
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn a_stored_value_outside_the_allowed_minutes_is_unavailable_not_a_panic(pool: PgPool) {
    let repo = PgBookingLatenessRepository::new(pool.clone());
    let (booking, _) = booking_of_student(&pool).await;
    // 表の CHECK を外して、許される分数の外の値を入れる（この試験のためだけ。読み戻しが LatenessMinutes::new を通すことを見る）
    sqlx::query("ALTER TABLE scheduling.booking_latenesses DROP CONSTRAINT booking_latenesses_minutes_check")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO scheduling.booking_latenesses (booking_id, minutes, notified_at) VALUES ($1, 7, now())")
        .bind(booking_id_uuid::to_uuid(booking.id()))
        .execute(&pool)
        .await
        .unwrap();
    let result = repo.find_many(&BTreeSet::from([booking.id()])).await;
    assert!(
        result.is_err(),
        "5・10・15・20・30 以外は障害として返す: {result:?}"
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn the_table_itself_only_accepts_the_allowed_minutes(pool: PgPool) {
    let (booking, _) = booking_of_student(&pool).await;
    for (m, ok) in [
        (5, true),
        (10, true),
        (15, true),
        (20, true),
        (30, true),
        (0, false),
        (25, false),
        (45, false),
    ] {
        let result = sqlx::query(
            "INSERT INTO scheduling.booking_latenesses (booking_id, minutes, notified_at) VALUES ($1, $2, now()) \
             ON CONFLICT (booking_id) DO UPDATE SET minutes = EXCLUDED.minutes",
        )
        .bind(booking_id_uuid::to_uuid(booking.id()))
        .bind(m as i16)
        .execute(&pool)
        .await;
        assert_eq!(result.is_ok(), ok, "minutes={m}");
    }
}
