use domain::{
    identity::AccountId,
    scheduling::{BookingId, BookingLateness},
};

use super::{BookingLatenessRepository, ChangeBookingLatenessError};
use crate::clock::Clock;

/// 生徒が自分の予約の遅れの知らせを取り消すユースケース。冪等（知らせが無くても成功）。規則は
/// domain の [`domain::scheduling::BookingLateness::ensure_withdrawable`]。
pub struct WithdrawMyBookingLateness<R, C> {
    latenesses: R,
    clock: C,
}

impl<R, C> WithdrawMyBookingLateness<R, C>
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
    ) -> Result<(), ChangeBookingLatenessError> {
        let now = self.clock.now();
        self.latenesses
            .withdraw(booking_id, |booking| {
                BookingLateness::ensure_withdrawable(booking, student_id, now)
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeSet,
        time::{Duration, SystemTime},
    };

    use domain::{
        catalog::Sport,
        scheduling::{
            Booking, BookingLatenessError, BookingStatus, LatenessMinutes, Slot, SlotId, SlotSeats,
            SlotStatus,
        },
    };

    use super::*;
    use crate::{
        in_memory::{
            FixedClock, InMemoryBookingLatenessRepository, InMemoryBookingRepository,
            InMemorySlotRepository,
        },
        scheduling::{BookingRepository, NotifyMyBookingLateness},
    };

    const STUDENT: AccountId = AccountId::from_u128(1);
    const OTHER_STUDENT: AccountId = AccountId::from_u128(2);
    const COACH: AccountId = AccountId::from_u128(7);
    const START: u64 = 10 * 3600;
    const SLOT: SlotId = SlotId::from_u128(1);

    fn secs(s: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(s)
    }

    /// 10 時開始の枠に `STUDENT` が予約し、`status` にした予約。知らせは、取り消しの前に
    /// 「開始の 1 時間前」に 15 分で付けておく（`notified` が真のとき。キャンセル済みは知らせた後にキャンセルした形）。
    async fn seeded(
        status: BookingStatus,
        notified: bool,
    ) -> (
        InMemoryBookingRepository,
        InMemoryBookingLatenessRepository,
        Booking,
    ) {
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
        let repo = InMemoryBookingLatenessRepository::new(bookings.clone());
        let mut booking = bookings
            .reserve(SLOT, STUDENT, |slot, existing| {
                Booking::reserve(
                    domain::scheduling::BookingId::from_u128(100),
                    STUDENT,
                    false,
                    slot,
                    existing,
                    secs(0),
                )
            })
            .await
            .unwrap();
        if status != BookingStatus::Pending {
            booking = bookings
                .update(booking.id(), |b, slot| b.confirm(STUDENT, slot, secs(1)))
                .await
                .unwrap();
        }
        if notified {
            NotifyMyBookingLateness::new(repo.clone(), FixedClock(secs(START - 3600)))
                .execute(STUDENT, booking.id(), LatenessMinutes::new(15).unwrap())
                .await
                .unwrap();
        }
        if status == BookingStatus::Cancelled {
            booking = bookings
                .update(booking.id(), |b, slot| {
                    b.cancel(STUDENT, slot, secs(2), true, None).map(|_| ())
                })
                .await
                .unwrap();
        }
        (bookings, repo, booking)
    }

    fn use_case(
        repo: &InMemoryBookingLatenessRepository,
        now: u64,
    ) -> WithdrawMyBookingLateness<InMemoryBookingLatenessRepository, FixedClock> {
        WithdrawMyBookingLateness::new(repo.clone(), FixedClock(secs(now)))
    }

    async fn exists(repo: &InMemoryBookingLatenessRepository, booking: &Booking) -> bool {
        !repo
            .find_many(&BTreeSet::from([booking.id()]))
            .await
            .unwrap()
            .is_empty()
    }

    #[tokio::test]
    async fn withdrawing_removes_the_notice() {
        let (_, repo, booking) = seeded(BookingStatus::Confirmed, true).await;
        assert!(exists(&repo, &booking).await);
        use_case(&repo, START - 1800)
            .execute(STUDENT, booking.id())
            .await
            .unwrap();
        assert!(!exists(&repo, &booking).await);
    }

    #[tokio::test]
    async fn withdrawing_is_idempotent_even_without_a_notice() {
        let (_, repo, booking) = seeded(BookingStatus::Confirmed, false).await;
        let u = use_case(&repo, START - 1800);
        assert!(u.execute(STUDENT, booking.id()).await.is_ok());
        assert!(u.execute(STUDENT, booking.id()).await.is_ok());
        let (_, repo, booking) = seeded(BookingStatus::Confirmed, true).await;
        let u = use_case(&repo, START - 1800);
        u.execute(STUDENT, booking.id()).await.unwrap();
        assert!(
            u.execute(STUDENT, booking.id()).await.is_ok(),
            "2 回目も成功"
        );
    }

    #[tokio::test]
    async fn one_second_before_the_start_passes_and_the_start_is_rejected() {
        let (_, repo, booking) = seeded(BookingStatus::Confirmed, true).await;
        let result = use_case(&repo, START).execute(STUDENT, booking.id()).await;
        assert!(
            matches!(
                result,
                Err(ChangeBookingLatenessError::Rejected(
                    BookingLatenessError::AlreadyStarted
                ))
            ),
            "{result:?}"
        );
        assert!(exists(&repo, &booking).await, "断ったら消さない");
        assert!(
            use_case(&repo, START - 1)
                .execute(STUDENT, booking.id())
                .await
                .is_ok()
        );
        assert!(!exists(&repo, &booking).await);
    }

    #[tokio::test]
    async fn domain_rejections_come_back_as_rejected_and_keep_the_notice() {
        let (_, repo, booking) = seeded(BookingStatus::Confirmed, true).await;
        let result = use_case(&repo, START - 1800)
            .execute(OTHER_STUDENT, booking.id())
            .await;
        assert!(
            matches!(
                result,
                Err(ChangeBookingLatenessError::Rejected(
                    BookingLatenessError::NotOwner
                ))
            ),
            "{result:?}"
        );
        assert!(exists(&repo, &booking).await);

        let (_, repo, booking) = seeded(BookingStatus::Cancelled, true).await;
        let result = use_case(&repo, START - 1800)
            .execute(STUDENT, booking.id())
            .await;
        assert!(
            matches!(
                result,
                Err(ChangeBookingLatenessError::Rejected(
                    BookingLatenessError::InvalidBookingState
                ))
            ),
            "{result:?}"
        );
        assert!(exists(&repo, &booking).await);
    }

    #[tokio::test]
    async fn pending_booking_can_be_withdrawn() {
        let (_, repo, booking) = seeded(BookingStatus::Pending, false).await;
        assert!(
            use_case(&repo, START - 1800)
                .execute(STUDENT, booking.id())
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn unknown_booking_is_booking_not_found() {
        let (_, repo, _) = seeded(BookingStatus::Confirmed, false).await;
        let result = use_case(&repo, START - 1800)
            .execute(STUDENT, domain::scheduling::BookingId::from_u128(999))
            .await;
        assert!(
            matches!(result, Err(ChangeBookingLatenessError::BookingNotFound)),
            "{result:?}"
        );
    }
}
