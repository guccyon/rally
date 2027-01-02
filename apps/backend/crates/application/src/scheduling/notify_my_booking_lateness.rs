use domain::{
    identity::AccountId,
    scheduling::{BookingId, BookingLateness, LatenessMinutes},
};

use super::{BookingLatenessRepository, ChangeBookingLatenessError};
use crate::clock::Clock;

/// 生徒が自分の予約に遅れを知らせる（知らせ直しは置き換える）ユースケース。規則は domain の [`BookingLateness::notify`]。
pub struct NotifyMyBookingLateness<R, C> {
    latenesses: R,
    clock: C,
}

impl<R, C> NotifyMyBookingLateness<R, C>
where
    R: BookingLatenessRepository,
    C: Clock,
{
    pub fn new(latenesses: R, clock: C) -> Self {
        Self { latenesses, clock }
    }

    pub async fn execute(
        &self,
        student_id: AccountId,
        booking_id: BookingId,
        minutes: LatenessMinutes,
    ) -> Result<BookingLateness, ChangeBookingLatenessError> {
        let now = self.clock.now();
        self.latenesses
            .save(booking_id, |booking| {
                BookingLateness::notify(booking, student_id, minutes, now)
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use domain::{
        catalog::Sport,
        scheduling::{
            Booking, BookingId, BookingLatenessError, BookingStatus, Slot, SlotId, SlotSeats,
            SlotStatus,
        },
    };

    use super::*;
    use crate::{
        in_memory::{
            FixedClock, InMemoryBookingLatenessRepository, InMemoryBookingRepository,
            InMemorySlotRepository,
        },
        scheduling::BookingRepository,
    };

    const STUDENT: AccountId = AccountId::from_u128(1);
    const OTHER_STUDENT: AccountId = AccountId::from_u128(2);
    const COACH: AccountId = AccountId::from_u128(7);
    /// 開始は 10 時（秒で 36000）。
    const START: u64 = 10 * 3600;
    const SLOT: SlotId = SlotId::from_u128(1);

    fn secs(s: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(s)
    }

    fn minutes(m: u32) -> LatenessMinutes {
        LatenessMinutes::new(m).unwrap()
    }

    /// 10 時開始の枠に `STUDENT` が予約し、`status` にした予約。
    async fn seeded(status: BookingStatus) -> (InMemoryBookingRepository, Booking) {
        let slot = Slot::restore(
            SLOT,
            COACH,
            Sport::Tennis,
            secs(START),
            secs(START + 3600),
            SlotStatus::Open,
            SlotSeats::default(),
        )
        .unwrap();
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([slot]));
        let booking = bookings
            .reserve(SLOT, STUDENT, |slot, existing| {
                Booking::reserve(
                    BookingId::from_u128(100),
                    STUDENT,
                    false,
                    slot,
                    existing,
                    secs(0),
                )
            })
            .await
            .unwrap();
        let booking = match status {
            BookingStatus::Pending => booking,
            BookingStatus::Confirmed | BookingStatus::Cancelled => {
                let confirmed = bookings
                    .update(booking.id(), |b, slot| b.confirm(STUDENT, slot, secs(1)))
                    .await
                    .unwrap();
                if status == BookingStatus::Cancelled {
                    bookings
                        .update(booking.id(), |b, slot| {
                            b.cancel(STUDENT, slot, secs(2), true, None).map(|_| ())
                        })
                        .await
                        .unwrap()
                } else {
                    confirmed
                }
            }
        };
        (bookings, booking)
    }

    fn use_case(
        bookings: &InMemoryBookingRepository,
        now: u64,
    ) -> (
        NotifyMyBookingLateness<InMemoryBookingLatenessRepository, FixedClock>,
        InMemoryBookingLatenessRepository,
    ) {
        let repo = InMemoryBookingLatenessRepository::new(bookings.clone());
        (
            NotifyMyBookingLateness::new(repo.clone(), FixedClock(secs(now))),
            repo,
        )
    }

    async fn stored(
        repo: &InMemoryBookingLatenessRepository,
        booking: &Booking,
    ) -> Option<BookingLateness> {
        repo.find_many(&std::collections::BTreeSet::from([booking.id()]))
            .await
            .unwrap()
            .remove(&booking.id())
    }

    #[tokio::test]
    async fn notifies_a_confirmed_booking_and_stamps_now() {
        let (bookings, booking) = seeded(BookingStatus::Confirmed).await;
        let (u, repo) = use_case(&bookings, START - 3600);
        let l = u.execute(STUDENT, booking.id(), minutes(15)).await.unwrap();
        assert_eq!(
            (l.booking_id(), l.minutes(), l.notified_at()),
            (booking.id(), minutes(15), secs(START - 3600))
        );
        assert_eq!(stored(&repo, &booking).await, Some(l));
    }

    #[tokio::test]
    async fn a_second_notice_replaces_the_first_last_write_wins() {
        let (bookings, booking) = seeded(BookingStatus::Confirmed).await;
        let (first, repo) = use_case(&bookings, START - 3600);
        first
            .execute(STUDENT, booking.id(), minutes(30))
            .await
            .unwrap();
        let second = NotifyMyBookingLateness::new(repo.clone(), FixedClock(secs(START - 600)));
        let l = second
            .execute(STUDENT, booking.id(), minutes(5))
            .await
            .unwrap();
        let kept = stored(&repo, &booking).await.unwrap();
        assert_eq!(kept, l);
        assert_eq!(
            (kept.minutes(), kept.notified_at()),
            (minutes(5), secs(START - 600))
        );
        let all = repo
            .find_many(&std::collections::BTreeSet::from([booking.id()]))
            .await
            .unwrap();
        assert_eq!(all.len(), 1, "予約 1 件に 1 つ");
    }

    #[tokio::test]
    async fn exactly_two_hours_before_passes_and_one_second_earlier_is_rejected() {
        let (bookings, booking) = seeded(BookingStatus::Confirmed).await;
        let (u, repo) = use_case(&bookings, START - 7200);
        assert!(u.execute(STUDENT, booking.id(), minutes(10)).await.is_ok());
        let (early, repo2) = use_case(&bookings, START - 7201);
        let result = early.execute(STUDENT, booking.id(), minutes(10)).await;
        assert!(
            matches!(
                result,
                Err(ChangeBookingLatenessError::Rejected(
                    BookingLatenessError::NotYetNotifiable
                ))
            ),
            "{result:?}"
        );
        assert_eq!(
            stored(&repo, &booking).await.map(|l| l.minutes()),
            Some(minutes(10))
        );
        // 別の保存先（置き換えていない）には何も残らない
        assert!(stored(&repo2, &booking).await.is_none());
    }

    #[tokio::test]
    async fn the_start_and_after_is_rejected_but_one_second_before_passes() {
        let (bookings, booking) = seeded(BookingStatus::Confirmed).await;
        let (ok, _) = use_case(&bookings, START - 1);
        assert!(ok.execute(STUDENT, booking.id(), minutes(20)).await.is_ok());
        for now in [START, START + 1] {
            let (late, repo) = use_case(&bookings, now);
            let result = late.execute(STUDENT, booking.id(), minutes(20)).await;
            assert!(
                matches!(
                    result,
                    Err(ChangeBookingLatenessError::Rejected(
                        BookingLatenessError::AlreadyStarted
                    ))
                ),
                "now={now}: {result:?}"
            );
            assert!(stored(&repo, &booking).await.is_none(), "now={now}");
        }
    }

    #[tokio::test]
    async fn domain_rejections_come_back_as_rejected_and_save_nothing() {
        for (status, who, expected) in [
            (
                BookingStatus::Confirmed,
                OTHER_STUDENT,
                BookingLatenessError::NotOwner,
            ),
            (
                BookingStatus::Pending,
                STUDENT,
                BookingLatenessError::InvalidBookingState,
            ),
            (
                BookingStatus::Cancelled,
                STUDENT,
                BookingLatenessError::InvalidBookingState,
            ),
        ] {
            let (bookings, booking) = seeded(status).await;
            let (u, repo) = use_case(&bookings, START - 3600);
            let result = u.execute(who, booking.id(), minutes(10)).await;
            assert!(
                matches!(&result, Err(ChangeBookingLatenessError::Rejected(e)) if *e == expected),
                "{status:?}: {result:?}"
            );
            assert!(stored(&repo, &booking).await.is_none(), "{status:?}");
        }
    }

    #[tokio::test]
    async fn unknown_booking_is_booking_not_found() {
        let (bookings, _) = seeded(BookingStatus::Confirmed).await;
        let (u, _) = use_case(&bookings, START - 3600);
        let result = u
            .execute(STUDENT, BookingId::from_u128(999), minutes(10))
            .await;
        assert!(
            matches!(result, Err(ChangeBookingLatenessError::BookingNotFound)),
            "{result:?}"
        );
    }
}
