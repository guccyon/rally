//! `PgBookingPracticeRepository`（`scheduling.booking_practices`）の検証。期待する振る舞い:
//! `find_many` は渡した予約 ID のうち練習のある分だけを返す（無い分・空の指定は空）・
//! `save_body` は予約が無ければ `write` を呼ばず `BookingNotFound`・`write` が断ったら `Rejected` で行を作らない・
//! 無ければ作り（`done_at` 無し）、あれば 1 行のまま `body` と `updated_at` だけ置き換える（`created_at`・`done_at` は残る）・
//! `save_done` は `done_at` だけを記録・取り消す（`body`・`updated_at` は変えない）・練習が無い予約は `PracticeNotFound`、
//! 予約が無ければ `BookingNotFound`・`change` が断ったら `Rejected` で変えない・キャンセル済みの予約は書けず記録もできない。
//!
//! Postgres が要るので既定では走らない（`#[ignore]`）。`DATABASE_URL`（ジョブ専用の DB）を設定して
//! `cargo test -p infra -- --include-ignored` で走らせる。入力はすべてこの中の固定の値。

use std::collections::BTreeSet;

use crate::support;

use application::scheduling::{
    BookingPracticeRepository, BookingRepository, MarkBookingPracticeError,
    SaveBookingPracticeError, booking_id_uuid,
};
use domain::{
    identity::AccountId,
    scheduling::{Booking, BookingId, BookingPractice, BookingPracticeBody, BookingPracticeError},
};
use infra::{PgBookingPracticeRepository, PgBookingRepository};
use sqlx::PgPool;
use support::at;

fn body(text: &str) -> BookingPracticeBody {
    BookingPracticeBody::parse(text).unwrap()
}

/// `coach` が残す（domain の規則のとおり）。`support` の枠は 10 時開始なので、`now_hour` が 10 以上なら書ける。
async fn write(
    repo: &PgBookingPracticeRepository,
    booking: &Booking,
    coach: AccountId,
    text: &str,
    now_hour: u64,
) -> Result<BookingPractice, SaveBookingPracticeError> {
    let body = body(text);
    repo.save_body(booking.id(), move |booking, current| {
        BookingPractice::write(booking, coach, current, body, at(now_hour))
    })
    .await
}

async fn mark(
    repo: &PgBookingPracticeRepository,
    booking: &Booking,
    student: AccountId,
    done: bool,
    now_hour: u64,
) -> Result<BookingPractice, MarkBookingPracticeError> {
    repo.save_done(booking.id(), move |booking, current| {
        BookingPractice::ensure_markable(booking, student)
            .map_err(MarkBookingPracticeError::Rejected)?;
        let current = current.ok_or(MarkBookingPracticeError::PracticeNotFound)?;
        if done {
            current.mark_done(booking, student, at(now_hour))
        } else {
            current.unmark_done(booking, student)
        }
        .map_err(MarkBookingPracticeError::Rejected)
    })
    .await
}

async fn rows(pool: &PgPool, booking: &Booking) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM scheduling.booking_practices WHERE booking_id = $1")
        .bind(booking_id_uuid::to_uuid(booking.id()))
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn stored(repo: &PgBookingPracticeRepository, booking: &Booking) -> Option<BookingPractice> {
    repo.find_many(&BTreeSet::from([booking.id()]))
        .await
        .unwrap()
        .remove(&booking.id())
}

/// 新しい生徒・コーチと、その確定した予約（10 時開始）。
async fn booking_with_coach(pool: &PgPool) -> (Booking, AccountId, AccountId) {
    let (student, coach) = (support::student(pool).await, support::coach(pool).await);
    let slot = support::open_slot(pool, coach, 10, 11).await;
    (
        support::confirmed_booking(pool, student, &slot).await,
        student,
        coach,
    )
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn find_many_returns_only_the_practices_that_exist(pool: PgPool) {
    let repo = PgBookingPracticeRepository::new(pool.clone());
    let student = support::student(&pool).await;
    let coach = support::coach(&pool).await;
    let first = support::confirmed_booking(
        &pool,
        student,
        &support::open_slot(&pool, coach, 10, 11).await,
    )
    .await;
    let second = support::confirmed_booking(
        &pool,
        student,
        &support::open_slot(&pool, coach, 20, 21).await,
    )
    .await;
    let without = support::confirmed_booking(
        &pool,
        student,
        &support::open_slot(&pool, coach, 30, 31).await,
    )
    .await;
    let saved = write(&repo, &first, coach, "素振りを 50 回", 12)
        .await
        .unwrap();
    let also_saved = write(&repo, &second, coach, "壁打ち\n10 分", 22)
        .await
        .unwrap();
    let missing = BookingId::from_u128(999_999);

    let found = repo
        .find_many(&BTreeSet::from([
            first.id(),
            second.id(),
            without.id(),
            missing,
        ]))
        .await
        .unwrap();
    assert_eq!(found.len(), 2, "ある分だけ返す");
    assert_eq!(found[&first.id()], saved, "保存した値がそのまま戻る");
    assert_eq!(found[&second.id()], also_saved);
    assert_eq!(
        found[&second.id()].body().as_str(),
        "壁打ち\n10 分",
        "改行は残る"
    );
    assert_eq!(found[&second.id()].done_at(), None);

    // 渡した ID の分だけ
    let only_first = repo.find_many(&BTreeSet::from([first.id()])).await.unwrap();
    assert_eq!(only_first.keys().copied().collect::<Vec<_>>(), [first.id()]);

    assert!(repo.find_many(&BTreeSet::new()).await.unwrap().is_empty());
    assert!(
        repo.find_many(&BTreeSet::from([without.id(), missing]))
            .await
            .unwrap()
            .is_empty()
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn save_body_for_a_missing_booking_is_not_found_without_calling_write(pool: PgPool) {
    let repo = PgBookingPracticeRepository::new(pool.clone());
    let result = repo
        .save_body(BookingId::from_u128(999_999), |_, _| {
            panic!("予約が無いとき write は呼ばない")
        })
        .await;
    assert!(matches!(
        result,
        Err(SaveBookingPracticeError::BookingNotFound)
    ));
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM scheduling.booking_practices")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(total, 0);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn upsert_creates_then_replaces_body_and_updated_at_keeping_created_at_and_done_at(
    pool: PgPool,
) {
    let repo = PgBookingPracticeRepository::new(pool.clone());
    let (booking, student, coach) = booking_with_coach(&pool).await;

    // 作る（done_at は無し）
    let first = write(&repo, &booking, coach, "最初の練習", 12)
        .await
        .unwrap();
    assert_eq!((first.created_at(), first.updated_at()), (at(12), at(12)));
    assert_eq!(first.done_at(), None);
    assert_eq!(rows(&pool, &booking).await, 1);

    // 生徒が記録した
    let done = mark(&repo, &booking, student, true, 20).await.unwrap();
    assert_eq!(done.done_at(), Some(at(20)));

    // 直す。write には今保存されている分が渡り、done_at は残る
    let seen = std::sync::Mutex::new(None);
    let second = repo
        .save_body(booking.id(), |booking, current| {
            *seen.lock().unwrap() = current.cloned();
            BookingPractice::write(booking, coach, current, body("直した練習"), at(30))
        })
        .await
        .unwrap();
    assert_eq!(seen.into_inner().unwrap(), Some(done));
    assert_eq!(second.body().as_str(), "直した練習");
    assert_eq!(
        second.created_at(),
        at(12),
        "created_at は最初に残した時刻のまま"
    );
    assert_eq!(second.updated_at(), at(30));
    assert_eq!(second.done_at(), Some(at(20)), "直しても done_at は残る");

    assert_eq!(
        rows(&pool, &booking).await,
        1,
        "行は 1 つのまま（置き換え）"
    );
    assert_eq!(stored(&repo, &booking).await, Some(second));
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn marking_and_unmarking_change_only_done_at(pool: PgPool) {
    let repo = PgBookingPracticeRepository::new(pool.clone());
    let (booking, student, coach) = booking_with_coach(&pool).await;
    let saved = write(&repo, &booking, coach, "素振り", 12).await.unwrap();

    let done = mark(&repo, &booking, student, true, 20).await.unwrap();
    assert_eq!(done.done_at(), Some(at(20)));
    assert_eq!(done.body(), saved.body(), "記録は body に触れない");
    assert_eq!(done.created_at(), saved.created_at());
    assert_eq!(
        done.updated_at(),
        saved.updated_at(),
        "記録は updated_at に触れない"
    );
    assert_eq!(stored(&repo, &booking).await, Some(done.clone()));

    // もう一度記録しても最初の時刻のまま
    let again = mark(&repo, &booking, student, true, 99).await.unwrap();
    assert_eq!(again.done_at(), Some(at(20)));

    // 取り消し。body は変わらない
    let cleared = mark(&repo, &booking, student, false, 30).await.unwrap();
    assert_eq!(cleared.done_at(), None);
    assert_eq!(cleared.body(), saved.body());
    assert_eq!(stored(&repo, &booking).await, Some(cleared.clone()));
    // 未記録への取り消しは何も変えない
    assert_eq!(
        mark(&repo, &booking, student, false, 31).await.unwrap(),
        cleared
    );
    assert_eq!(rows(&pool, &booking).await, 1);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn save_done_without_a_practice_is_practice_not_found_and_a_missing_booking_is_booking_not_found(
    pool: PgPool,
) {
    let repo = PgBookingPracticeRepository::new(pool.clone());
    let (booking, student, _coach) = booking_with_coach(&pool).await;

    for done in [true, false] {
        let result = repo
            .save_done(booking.id(), |_, current| {
                assert!(current.is_none(), "練習が無いときは None を渡す");
                Err(MarkBookingPracticeError::PracticeNotFound)
            })
            .await;
        assert!(
            matches!(result, Err(MarkBookingPracticeError::PracticeNotFound)),
            "done={done}"
        );
        assert!(matches!(
            mark(&repo, &booking, student, done, 20).await,
            Err(MarkBookingPracticeError::PracticeNotFound)
        ));
    }
    assert_eq!(rows(&pool, &booking).await, 0, "記録は練習の行を作らない");

    let result = repo
        .save_done(BookingId::from_u128(999_999), |_, _| {
            panic!("予約が無いとき change は呼ばない")
        })
        .await;
    assert!(matches!(
        result,
        Err(MarkBookingPracticeError::BookingNotFound)
    ));
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn rejected_changes_leave_the_stored_practice_unchanged(pool: PgPool) {
    let repo = PgBookingPracticeRepository::new(pool.clone());
    let (booking, student, coach) = booking_with_coach(&pool).await;

    // 未記入のまま断られたら行は作らない（他のコーチ・開始前）
    let other = AccountId::from_u128(987_654);
    assert!(matches!(
        write(&repo, &booking, other, "他人の練習", 12).await,
        Err(SaveBookingPracticeError::Rejected(
            BookingPracticeError::NotOwnSlot
        ))
    ));
    assert!(matches!(
        write(&repo, &booking, coach, "開始前の練習", 9).await,
        Err(SaveBookingPracticeError::Rejected(
            BookingPracticeError::NotStarted
        ))
    ));
    assert_eq!(rows(&pool, &booking).await, 0);

    // 残した後に、開始前の時刻・他の生徒の記録で断られても前のまま
    let saved = write(&repo, &booking, coach, "前の練習", 12).await.unwrap();
    assert!(matches!(
        write(&repo, &booking, coach, "開始前の練習", 9).await,
        Err(SaveBookingPracticeError::Rejected(
            BookingPracticeError::NotStarted
        ))
    ));
    assert!(matches!(
        mark(&repo, &booking, other, true, 20).await,
        Err(MarkBookingPracticeError::Rejected(
            BookingPracticeError::NotOwnBooking
        ))
    ));
    assert_eq!(stored(&repo, &booking).await, Some(saved));
    let _ = student;
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn cancelled_booking_cannot_be_written_or_marked_but_keeps_its_practice(pool: PgPool) {
    let repo = PgBookingPracticeRepository::new(pool.clone());
    let bookings = PgBookingRepository::new(pool.clone());
    let (booking, student, coach) = booking_with_coach(&pool).await;
    let saved = write(&repo, &booking, coach, "キャンセル前の練習", 12)
        .await
        .unwrap();

    bookings
        .update(booking.id(), |booking, slot| {
            booking.cancel(student, slot, at(3), true, None).map(|_| ())
        })
        .await
        .unwrap();

    // save_body / save_done は予約の今の状態（キャンセル済み）を渡す
    assert!(matches!(
        write(&repo, &booking, coach, "キャンセル後の練習", 13).await,
        Err(SaveBookingPracticeError::Rejected(
            BookingPracticeError::BookingCancelled
        ))
    ));
    assert!(matches!(
        mark(&repo, &booking, student, true, 14).await,
        Err(MarkBookingPracticeError::Rejected(
            BookingPracticeError::BookingCancelled
        ))
    ));
    assert_eq!(
        stored(&repo, &booking).await,
        Some(saved),
        "練習は消えず、変わらない"
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn marking_without_a_practice_checks_the_booking_before_practice_not_found(pool: PgPool) {
    let repo = PgBookingPracticeRepository::new(pool.clone());
    let bookings = PgBookingRepository::new(pool.clone());
    let (booking, student, _coach) = booking_with_coach(&pool).await;
    let other = AccountId::from_u128(987_654);

    // 練習の無いほかの生徒の予約 → NotOwnBooking
    for done in [true, false] {
        assert!(matches!(
            mark(&repo, &booking, other, done, 20).await,
            Err(MarkBookingPracticeError::Rejected(
                BookingPracticeError::NotOwnBooking
            ))
        ));
    }

    bookings
        .update(booking.id(), |booking, slot| {
            booking.cancel(student, slot, at(3), true, None).map(|_| ())
        })
        .await
        .unwrap();

    // 練習の無いキャンセル済み → BookingCancelled（PracticeNotFound ではない）
    for done in [true, false] {
        assert!(matches!(
            mark(&repo, &booking, student, done, 20).await,
            Err(MarkBookingPracticeError::Rejected(
                BookingPracticeError::BookingCancelled
            ))
        ));
        // ほかの生徒ならキャンセル済みでも NotOwnBooking が先
        assert!(matches!(
            mark(&repo, &booking, other, done, 20).await,
            Err(MarkBookingPracticeError::Rejected(
                BookingPracticeError::NotOwnBooking
            ))
        ));
    }
    assert_eq!(rows(&pool, &booking).await, 0, "記録は練習の行を作らない");
}
