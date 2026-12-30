//! `PgCoachStudentLookup`（scheduling の予約・スロットと async_lesson の動画を読む）の検証。「自分の生徒」は、
//! そのコーチのスロットへの予約（状態を問わない: キャンセル済み・確定待ちだけでもよい）か、そのコーチに送った動画の
//! 生徒で、ほかのコーチの生徒はならないこと。直近の接点はスロットの開始と動画を送った時刻のうち遅いほう。
//! `lessons_around` はキャンセル済みを除き、`now` と同じ開始は次になること。
//!
//! Postgres が要るので既定では走らない（`#[ignore]`）。`DATABASE_URL` を設定して
//! `cargo test -p infra -- --include-ignored` で走らせる。

use crate::support;

use application::{
    async_lesson::VideoRepository,
    matching::{CoachStudentContact, CoachStudentLookup},
    scheduling::BookingRepository,
};
use domain::{
    async_lesson::Video,
    catalog::Sport,
    identity::AccountId,
    scheduling::{Booking, Slot},
};
use infra::{PgBookingRepository, PgCoachStudentLookup, PgVideoRepository};
use sqlx::PgPool;
use support::at;

/// `student` が `slot` を予約しただけの（確定していない）予約。
async fn pending_booking(pool: &PgPool, student: AccountId, slot: &Slot) -> Booking {
    let bookings = PgBookingRepository::new(pool.clone());
    let id = bookings.next_id();
    bookings
        .reserve(slot.id(), student, |slot, existing| {
            Booking::reserve(id, student, false, slot, existing, at(0))
        })
        .await
        .unwrap()
}

async fn cancel(pool: &PgPool, student: AccountId, booking: &Booking) {
    PgBookingRepository::new(pool.clone())
        .update(booking.id(), |booking, slot| {
            booking.cancel(student, slot, at(2), true, None).map(|_| ())
        })
        .await
        .unwrap();
}

/// `student` が `coach` に、`submitted_at` 時に動画を送った。
async fn send_video(pool: &PgPool, student: AccountId, coach: AccountId, submitted_at: u64) {
    let videos = PgVideoRepository::new(pool.clone());
    let video = Video::submit(
        videos.next_video_id(),
        student,
        coach,
        Sport::Tennis,
        at(submitted_at),
    );
    videos.insert(video).await.unwrap();
}

fn contact(student: AccountId, last: u64) -> CoachStudentContact {
    CoachStudentContact {
        student_id: student,
        last_contact_at: at(last),
    }
}

fn sorted(mut contacts: Vec<CoachStudentContact>) -> Vec<CoachStudentContact> {
    contacts.sort_by_key(|c| c.student_id);
    contacts
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn students_with_any_booking_or_a_video_are_the_coachs_students(pool: PgPool) {
    let lookup = PgCoachStudentLookup::new(pool.clone());
    let coach = support::coach(&pool).await;
    let (confirmed, pending, cancelled, video_only, stranger) = (
        support::student(&pool).await,
        support::student(&pool).await,
        support::student(&pool).await,
        support::student(&pool).await,
        support::student(&pool).await,
    );
    let slot_a = support::open_slot(&pool, coach, 10, 11).await;
    let slot_b = support::open_slot(&pool, coach, 20, 21).await;
    let slot_c = support::open_slot(&pool, coach, 30, 31).await;
    support::confirmed_booking(&pool, confirmed, &slot_a).await;
    pending_booking(&pool, pending, &slot_b).await;
    let booking = pending_booking(&pool, cancelled, &slot_c).await;
    cancel(&pool, cancelled, &booking).await;
    send_video(&pool, video_only, coach, 5).await;

    // ほかのコーチの生徒（このコーチの生徒ではない）
    let other_coach = support::coach(&pool).await;
    let other_slot = support::open_slot(&pool, other_coach, 40, 41).await;
    support::confirmed_booking(&pool, stranger, &other_slot).await;
    send_video(&pool, stranger, other_coach, 6).await;

    for student in [confirmed, pending, cancelled, video_only] {
        assert!(
            lookup.is_student_of(coach, student).await.unwrap(),
            "{student:?} は自分の生徒"
        );
    }
    assert!(
        !lookup.is_student_of(coach, stranger).await.unwrap(),
        "ほかのコーチの生徒はならない"
    );
    assert!(
        !lookup
            .is_student_of(coach, support::student(&pool).await)
            .await
            .unwrap(),
        "何もない生徒はならない"
    );
    assert!(
        !lookup.is_student_of(other_coach, confirmed).await.unwrap(),
        "コーチを入れ替えてもならない"
    );

    assert_eq!(
        sorted(lookup.list_students(coach).await.unwrap()),
        sorted(vec![
            contact(confirmed, 10),
            contact(pending, 20),
            contact(cancelled, 30),
            contact(video_only, 5),
        ]),
        "ほかのコーチの生徒は出ない"
    );
    assert_eq!(
        lookup
            .list_students(support::coach(&pool).await)
            .await
            .unwrap(),
        []
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn last_contact_is_the_later_of_the_slot_start_and_the_video_time(pool: PgPool) {
    let lookup = PgCoachStudentLookup::new(pool.clone());
    let coach = support::coach(&pool).await;
    let (video_later, slot_later, two_slots) = (
        support::student(&pool).await,
        support::student(&pool).await,
        support::student(&pool).await,
    );
    // 動画のほうが遅い（スロットの開始は 10、動画は 50）
    pending_booking(
        &pool,
        video_later,
        &support::open_slot(&pool, coach, 10, 11).await,
    )
    .await;
    send_video(&pool, video_later, coach, 50).await;
    // スロットの開始のほうが遅い（スロットは 70、動画は 3）
    pending_booking(
        &pool,
        slot_later,
        &support::open_slot(&pool, coach, 70, 71).await,
    )
    .await;
    send_video(&pool, slot_later, coach, 3).await;
    // 複数の予約はいちばん遅い開始（キャンセル済みの遅い予約も接点に数える）
    pending_booking(
        &pool,
        two_slots,
        &support::open_slot(&pool, coach, 12, 13).await,
    )
    .await;
    let late = pending_booking(
        &pool,
        two_slots,
        &support::open_slot(&pool, coach, 90, 91).await,
    )
    .await;
    cancel(&pool, two_slots, &late).await;

    assert_eq!(
        sorted(lookup.list_students(coach).await.unwrap()),
        sorted(vec![
            contact(video_later, 50),
            contact(slot_later, 70),
            contact(two_slots, 90),
        ]),
        "生徒ごとに 1 件で、直近の接点は遅いほう"
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn lessons_around_skips_cancelled_and_treats_the_same_start_as_next(pool: PgPool) {
    let lookup = PgCoachStudentLookup::new(pool.clone());
    let (coach, other_coach) = (support::coach(&pool).await, support::coach(&pool).await);
    let student = support::student(&pool).await;
    let other_student = support::student(&pool).await;

    let past_old = pending_booking(
        &pool,
        student,
        &support::open_slot(&pool, coach, 10, 11).await,
    )
    .await;
    let past_last = pending_booking(
        &pool,
        student,
        &support::open_slot(&pool, coach, 20, 21).await,
    )
    .await;
    let past_cancelled = pending_booking(
        &pool,
        student,
        &support::open_slot(&pool, coach, 30, 31).await,
    )
    .await;
    cancel(&pool, student, &past_cancelled).await;
    let at_now = pending_booking(
        &pool,
        student,
        &support::open_slot(&pool, coach, 40, 41).await,
    )
    .await;
    let future_cancelled = pending_booking(
        &pool,
        student,
        &support::open_slot(&pool, coach, 45, 46).await,
    )
    .await;
    cancel(&pool, student, &future_cancelled).await;
    let future = pending_booking(
        &pool,
        student,
        &support::open_slot(&pool, coach, 50, 51).await,
    )
    .await;
    // 別の生徒・別のコーチの予約は混ざらない
    pending_booking(
        &pool,
        other_student,
        &support::open_slot(&pool, coach, 35, 36).await,
    )
    .await;
    pending_booking(
        &pool,
        student,
        &support::open_slot(&pool, other_coach, 41, 42).await,
    )
    .await;

    let (next, previous) = lookup.lessons_around(coach, student, at(40)).await.unwrap();
    let next = next.expect("now と同じ開始は次");
    assert_eq!(
        (next.booking_id, next.starts_at, next.ends_at),
        (at_now.id(), at(40), at(41))
    );
    let previous = previous.expect("前回はキャンセル済みを除く、now より前で最も遅い開始");
    assert_eq!(
        (previous.booking_id, previous.starts_at, previous.ends_at),
        (past_last.id(), at(20), at(21))
    );

    // now を進めると、同じ開始だった予約は前回になり、次はキャンセル済みを飛ばす
    let (next, previous) = lookup.lessons_around(coach, student, at(41)).await.unwrap();
    assert_eq!(next.map(|l| l.booking_id), Some(future.id()));
    assert_eq!(previous.map(|l| l.booking_id), Some(at_now.id()));

    // 最初より前・最後より後
    let (next, previous) = lookup.lessons_around(coach, student, at(5)).await.unwrap();
    assert_eq!(next.map(|l| l.booking_id), Some(past_old.id()));
    assert!(previous.is_none());
    let (next, previous) = lookup.lessons_around(coach, student, at(99)).await.unwrap();
    assert!(next.is_none());
    assert_eq!(previous.map(|l| l.booking_id), Some(future.id()));
}
