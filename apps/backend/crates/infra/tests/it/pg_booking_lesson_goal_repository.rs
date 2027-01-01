//! `PgBookingLessonGoalRepository`（`scheduling.booking_lesson_goals`）の検証。期待する振る舞い:
//! `find_many` は渡した予約 ID のうち「やりたいこと」のある分だけを返す（無い分・空の指定は空）・
//! `save` は予約が無ければ `write` を呼ばず `BookingNotFound`・`write` が断ったら `Rejected` で行を作らない・
//! 2 回目の保存は 1 行のまま本文と `updated_at` を置き換え `created_at` は変えない（upsert）・
//! キャンセル済みの予約には書けない。
//!
//! Postgres が要るので既定では走らない（`#[ignore]`）。`DATABASE_URL` を設定して
//! `cargo test -p infra -- --include-ignored` で走らせる。入力はすべてこの中の固定の値。

use std::collections::BTreeSet;

use crate::support;

use application::scheduling::{
    BookingLessonGoalRepository, BookingRepository, SaveBookingLessonGoalError, booking_id_uuid,
};
use domain::{
    identity::AccountId,
    scheduling::{
        Booking, BookingId, BookingLessonGoal, BookingLessonGoalBody, BookingLessonGoalError,
    },
};
use infra::{PgBookingLessonGoalRepository, PgBookingRepository};
use sqlx::PgPool;
use support::at;

fn body(text: &str) -> BookingLessonGoalBody {
    BookingLessonGoalBody::parse(text).unwrap()
}

/// `student` が書く（domain の規則のとおり）。
async fn write(
    repo: &PgBookingLessonGoalRepository,
    booking: &Booking,
    student: AccountId,
    text: &str,
    now_hour: u64,
) -> Result<BookingLessonGoal, SaveBookingLessonGoalError> {
    let body = body(text);
    repo.save(booking.id(), move |booking, previous| {
        BookingLessonGoal::write(booking, student, previous, body, at(now_hour))
    })
    .await
}

async fn rows(pool: &PgPool, booking: &Booking) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM scheduling.booking_lesson_goals WHERE booking_id = $1")
        .bind(booking_id_uuid::to_uuid(booking.id()))
        .fetch_one(pool)
        .await
        .unwrap()
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn find_many_returns_only_the_goals_that_exist(pool: PgPool) {
    let repo = PgBookingLessonGoalRepository::new(pool.clone());
    let student = support::student(&pool).await;
    let coach = support::coach(&pool).await;
    let with_goal = support::confirmed_booking(
        &pool,
        student,
        &support::open_slot(&pool, coach, 10, 11).await,
    )
    .await;
    let also_with_goal = support::confirmed_booking(
        &pool,
        student,
        &support::open_slot(&pool, coach, 20, 21).await,
    )
    .await;
    let without_goal = support::confirmed_booking(
        &pool,
        student,
        &support::open_slot(&pool, coach, 30, 31).await,
    )
    .await;
    let saved = write(&repo, &with_goal, student, "サーブを見てほしい", 2)
        .await
        .unwrap();
    let also_saved = write(
        &repo,
        &also_with_goal,
        student,
        "バックハンド\nを直したい",
        3,
    )
    .await
    .unwrap();
    let missing = BookingId::from_u128(999_999);

    let found = repo
        .find_many(&BTreeSet::from([
            with_goal.id(),
            also_with_goal.id(),
            without_goal.id(),
            missing,
        ]))
        .await
        .unwrap();
    assert_eq!(found.len(), 2, "ある分だけ返す");
    assert_eq!(found[&with_goal.id()], saved, "保存した値がそのまま戻る");
    assert_eq!(found[&also_with_goal.id()], also_saved);
    assert_eq!(
        found[&also_with_goal.id()].body().as_str(),
        "バックハンド\nを直したい",
        "改行は残る"
    );

    // 渡した ID の分だけ（渡さなかった予約の分は返さない）
    let only_first = repo
        .find_many(&BTreeSet::from([with_goal.id()]))
        .await
        .unwrap();
    assert_eq!(
        only_first.keys().copied().collect::<Vec<_>>(),
        [with_goal.id()]
    );

    assert!(repo.find_many(&BTreeSet::new()).await.unwrap().is_empty());
    assert!(
        repo.find_many(&BTreeSet::from([without_goal.id(), missing]))
            .await
            .unwrap()
            .is_empty()
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn save_for_a_missing_booking_is_not_found_without_calling_write(pool: PgPool) {
    let repo = PgBookingLessonGoalRepository::new(pool.clone());
    let result = repo
        .save(BookingId::from_u128(999_999), |_, _| {
            panic!("予約が無いとき write は呼ばない")
        })
        .await;
    assert!(matches!(
        result,
        Err(SaveBookingLessonGoalError::BookingNotFound)
    ));
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM scheduling.booking_lesson_goals")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(total, 0);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn second_save_upserts_one_row_keeping_created_at(pool: PgPool) {
    let repo = PgBookingLessonGoalRepository::new(pool.clone());
    let booking = support::new_confirmed_booking(&pool).await;
    let student = booking.student_id();

    let first = write(&repo, &booking, student, "最初の本文", 2)
        .await
        .unwrap();
    assert_eq!((first.created_at(), first.updated_at()), (at(2), at(2)));
    assert_eq!(rows(&pool, &booking).await, 1);

    // 2 回目の write には、今保存されている分が渡る
    let seen = std::sync::Mutex::new(None);
    let second = repo
        .save(booking.id(), |booking, previous| {
            *seen.lock().unwrap() = previous.cloned();
            BookingLessonGoal::write(booking, student, previous, body("書き直した本文"), at(4))
        })
        .await
        .unwrap();
    assert_eq!(seen.into_inner().unwrap(), Some(first));
    assert_eq!(second.body().as_str(), "書き直した本文");
    assert_eq!(
        second.created_at(),
        at(2),
        "created_at は最初に書いた時刻のまま"
    );
    assert_eq!(second.updated_at(), at(4));

    assert_eq!(
        rows(&pool, &booking).await,
        1,
        "行は 1 つのまま（置き換え）"
    );
    let stored = repo
        .find_many(&BTreeSet::from([booking.id()]))
        .await
        .unwrap();
    assert_eq!(stored[&booking.id()], second);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn rejected_write_leaves_the_stored_goal_unchanged(pool: PgPool) {
    let repo = PgBookingLessonGoalRepository::new(pool.clone());
    let booking = support::new_confirmed_booking(&pool).await;
    let student = booking.student_id();

    // 未記入のまま断られたら行は作らない
    let other = AccountId::from_u128(987_654);
    let result = write(&repo, &booking, other, "他人の本文", 2).await;
    assert!(matches!(
        result,
        Err(SaveBookingLessonGoalError::Rejected(
            BookingLessonGoalError::NotOwnBooking
        ))
    ));
    assert_eq!(rows(&pool, &booking).await, 0);

    // 書いた後に、開始ちょうど（10 時）で書こうとして断られたら前のまま
    let saved = write(&repo, &booking, student, "前の本文", 2)
        .await
        .unwrap();
    let result = write(&repo, &booking, student, "開始後の本文", 10).await;
    assert!(matches!(
        result,
        Err(SaveBookingLessonGoalError::Rejected(
            BookingLessonGoalError::LessonStarted
        ))
    ));
    let stored = repo
        .find_many(&BTreeSet::from([booking.id()]))
        .await
        .unwrap();
    assert_eq!(stored[&booking.id()], saved);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn cancelled_booking_cannot_be_written_but_keeps_its_goal(pool: PgPool) {
    let repo = PgBookingLessonGoalRepository::new(pool.clone());
    let bookings = PgBookingRepository::new(pool.clone());
    let booking = support::new_confirmed_booking(&pool).await;
    let student = booking.student_id();
    write(&repo, &booking, student, "キャンセル前の本文", 2)
        .await
        .unwrap();

    bookings
        .update(booking.id(), |booking, slot| {
            booking.cancel(student, slot, at(3), true, None).map(|_| ())
        })
        .await
        .unwrap();

    // save は予約の今の状態（キャンセル済み）を write に渡す
    let result = write(&repo, &booking, student, "キャンセル後の本文", 4).await;
    assert!(matches!(
        result,
        Err(SaveBookingLessonGoalError::Rejected(
            BookingLessonGoalError::BookingCancelled
        ))
    ));
    let stored = repo
        .find_many(&BTreeSet::from([booking.id()]))
        .await
        .unwrap();
    assert_eq!(stored[&booking.id()].body().as_str(), "キャンセル前の本文");
}
