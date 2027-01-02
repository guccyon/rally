use std::time::{Duration, SystemTime};

use crate::identity::AccountId;

use super::{Booking, BookingId, BookingLatenessError, BookingStatus, LatenessMinutes};

/// 知らせられるのは開始のこの時間前から。
const NOTIFIABLE_BEFORE_START: Duration = Duration::from_secs(2 * 60 * 60);

/// 予約 1 件に、生徒が任意で付ける「遅れの知らせ」（用語 `booking_lateness`）。予約（[`Booking`]）とは別の集約で、
/// 予約に 0 か 1 つ。知らせ直しは置き換える（後勝ち）。取り消したら消す（履歴は持たない）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookingLateness {
    booking_id: BookingId,
    minutes: LatenessMinutes,
    notified_at: SystemTime,
}

impl BookingLateness {
    /// 知らせられる時間の始まり（この時刻ちょうど以降）。確定した予約なら開始の 2 時間前、それ以外は `None`。
    pub fn notifiable_from(booking: &Booking) -> Option<SystemTime> {
        (booking.status() == BookingStatus::Confirmed)
            .then(|| booking.starts_at() - NOTIFIABLE_BEFORE_START)
    }

    /// 知らせられる・取り消せる時間の終わり（この時刻より前）。確定した予約なら開始時刻、それ以外は `None`。
    pub fn notifiable_until(booking: &Booking) -> Option<SystemTime> {
        (booking.status() == BookingStatus::Confirmed).then(|| booking.starts_at())
    }

    /// 生徒 `student_id` が `booking` に遅れを知らせる。
    /// 断る順は [`BookingLatenessError::NotOwner`] → [`BookingLatenessError::InvalidBookingState`]
    /// → [`BookingLatenessError::AlreadyStarted`] → [`BookingLatenessError::NotYetNotifiable`]。
    pub fn notify(
        booking: &Booking,
        student_id: AccountId,
        minutes: LatenessMinutes,
        now: SystemTime,
    ) -> Result<Self, BookingLatenessError> {
        if booking.student_id() != student_id {
            return Err(BookingLatenessError::NotOwner);
        }
        if booking.status() != BookingStatus::Confirmed {
            return Err(BookingLatenessError::InvalidBookingState);
        }
        if now >= booking.starts_at() {
            return Err(BookingLatenessError::AlreadyStarted);
        }
        if now < booking.starts_at() - NOTIFIABLE_BEFORE_START {
            return Err(BookingLatenessError::NotYetNotifiable);
        }
        Ok(Self {
            booking_id: booking.id(),
            minutes,
            notified_at: now,
        })
    }

    /// 生徒 `student_id` が取り消せるか。確定待ちは `Ok`、キャンセル済みは
    /// [`BookingLatenessError::InvalidBookingState`]、開始時刻ちょうど以降は [`BookingLatenessError::AlreadyStarted`]。
    pub fn ensure_withdrawable(
        booking: &Booking,
        student_id: AccountId,
        now: SystemTime,
    ) -> Result<(), BookingLatenessError> {
        if booking.student_id() != student_id {
            return Err(BookingLatenessError::NotOwner);
        }
        if booking.status() == BookingStatus::Cancelled {
            return Err(BookingLatenessError::InvalidBookingState);
        }
        if now >= booking.starts_at() {
            return Err(BookingLatenessError::AlreadyStarted);
        }
        Ok(())
    }

    /// 保存先から戻す（規則は確かめない）。
    pub const fn restore(
        booking_id: BookingId,
        minutes: LatenessMinutes,
        notified_at: SystemTime,
    ) -> Self {
        Self {
            booking_id,
            minutes,
            notified_at,
        }
    }

    pub const fn booking_id(&self) -> BookingId {
        self.booking_id
    }

    pub const fn minutes(&self) -> LatenessMinutes {
        self.minutes
    }

    pub const fn notified_at(&self) -> SystemTime {
        self.notified_at
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use crate::{
        catalog::Sport,
        identity::AccountId,
        scheduling::{BookingStatus, Slot, SlotId, SlotSeats, SlotStatus},
    };

    use super::*;

    const STUDENT: AccountId = AccountId::from_u128(1);
    const OTHER_STUDENT: AccountId = AccountId::from_u128(2);
    const COACH: AccountId = AccountId::from_u128(7);
    const BOOKING: BookingId = BookingId::from_u128(100);

    fn secs(s: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(s)
    }

    /// 開始（10 時）。2 時間前は 8 時。
    const START: u64 = 10 * 3600;
    const TWO_HOURS: u64 = 2 * 3600;

    fn minutes(m: u32) -> LatenessMinutes {
        LatenessMinutes::new(m).unwrap()
    }

    /// 10 時開始のレッスンの予約（`STUDENT` のもの）。
    fn booking(status: BookingStatus) -> Booking {
        let slot = Slot::restore(
            SlotId::from_u128(1),
            COACH,
            Sport::Tennis,
            secs(START),
            secs(START + 3600),
            SlotStatus::Open,
            SlotSeats::default(),
        )
        .unwrap();
        Booking::restore(
            BOOKING,
            STUDENT,
            &slot,
            false,
            status,
            secs(0),
            (status == BookingStatus::Confirmed).then(|| secs(1)),
            (status == BookingStatus::Cancelled).then(|| secs(3)),
        )
    }

    #[test]
    fn notifiable_window_exists_only_for_confirmed() {
        let confirmed = booking(BookingStatus::Confirmed);
        assert_eq!(
            BookingLateness::notifiable_from(&confirmed),
            Some(secs(START - TWO_HOURS))
        );
        assert_eq!(
            BookingLateness::notifiable_until(&confirmed),
            Some(secs(START))
        );
        for status in [BookingStatus::Pending, BookingStatus::Cancelled] {
            let b = booking(status);
            assert_eq!(BookingLateness::notifiable_from(&b), None, "{status:?}");
            assert_eq!(BookingLateness::notifiable_until(&b), None, "{status:?}");
        }
    }

    #[test]
    fn notify_succeeds_exactly_two_hours_before_and_until_the_last_second() {
        let b = booking(BookingStatus::Confirmed);
        for now in [START - TWO_HOURS, START - 3600, START - 1] {
            let l = BookingLateness::notify(&b, STUDENT, minutes(15), secs(now))
                .unwrap_or_else(|e| panic!("now={now}: {e:?}"));
            assert_eq!(l.booking_id(), BOOKING);
            assert_eq!(l.minutes(), minutes(15));
            assert_eq!(l.notified_at(), secs(now), "知らせた時刻は now");
        }
    }

    #[test]
    fn notify_one_second_before_the_window_is_not_yet_notifiable() {
        let b = booking(BookingStatus::Confirmed);
        for now in [0, START - TWO_HOURS - 1] {
            assert_eq!(
                BookingLateness::notify(&b, STUDENT, minutes(5), secs(now)),
                Err(BookingLatenessError::NotYetNotifiable),
                "now={now}"
            );
        }
    }

    #[test]
    fn notify_at_the_start_and_after_is_already_started() {
        let b = booking(BookingStatus::Confirmed);
        for now in [START, START + 1, START + 100_000] {
            assert_eq!(
                BookingLateness::notify(&b, STUDENT, minutes(30), secs(now)),
                Err(BookingLatenessError::AlreadyStarted),
                "now={now}"
            );
        }
    }

    #[test]
    fn notify_rejects_pending_and_cancelled_as_invalid_state() {
        for status in [BookingStatus::Pending, BookingStatus::Cancelled] {
            let b = booking(status);
            assert_eq!(
                BookingLateness::notify(&b, STUDENT, minutes(10), secs(START - 3600)),
                Err(BookingLatenessError::InvalidBookingState),
                "{status:?}"
            );
        }
    }

    #[test]
    fn notify_checks_owner_then_state_then_started_then_too_early() {
        // 本人でなければ、ほかがすべて断る条件でも NotOwner
        for status in [
            BookingStatus::Pending,
            BookingStatus::Confirmed,
            BookingStatus::Cancelled,
        ] {
            for now in [0, START - 3600, START, START + 1] {
                assert_eq!(
                    BookingLateness::notify(&booking(status), OTHER_STUDENT, minutes(5), secs(now)),
                    Err(BookingLatenessError::NotOwner),
                    "{status:?} now={now}"
                );
            }
        }
        // 状態が開始後・2 時間前より前より先
        for status in [BookingStatus::Pending, BookingStatus::Cancelled] {
            for now in [0, START, START + 1] {
                assert_eq!(
                    BookingLateness::notify(&booking(status), STUDENT, minutes(5), secs(now)),
                    Err(BookingLatenessError::InvalidBookingState),
                    "{status:?} now={now}"
                );
            }
        }
    }

    #[test]
    fn ensure_withdrawable_allows_pending_and_confirmed_before_the_start() {
        for status in [BookingStatus::Pending, BookingStatus::Confirmed] {
            let b = booking(status);
            // 2 時間前より前でも、開始時刻の 1 秒前までは取り消せる
            for now in [0, START - TWO_HOURS - 1, START - 1] {
                assert_eq!(
                    BookingLateness::ensure_withdrawable(&b, STUDENT, secs(now)),
                    Ok(()),
                    "{status:?} now={now}"
                );
            }
        }
    }

    #[test]
    fn ensure_withdrawable_rejects_cancelled_as_invalid_state() {
        assert_eq!(
            BookingLateness::ensure_withdrawable(
                &booking(BookingStatus::Cancelled),
                STUDENT,
                secs(START - 3600)
            ),
            Err(BookingLatenessError::InvalidBookingState)
        );
    }

    #[test]
    fn ensure_withdrawable_is_already_started_at_the_start_and_after() {
        for status in [BookingStatus::Pending, BookingStatus::Confirmed] {
            for now in [START, START + 1] {
                assert_eq!(
                    BookingLateness::ensure_withdrawable(&booking(status), STUDENT, secs(now)),
                    Err(BookingLatenessError::AlreadyStarted),
                    "{status:?} now={now}"
                );
            }
        }
    }

    #[test]
    fn ensure_withdrawable_checks_owner_then_state_then_started() {
        for status in [
            BookingStatus::Pending,
            BookingStatus::Confirmed,
            BookingStatus::Cancelled,
        ] {
            assert_eq!(
                BookingLateness::ensure_withdrawable(
                    &booking(status),
                    OTHER_STUDENT,
                    secs(START + 1)
                ),
                Err(BookingLatenessError::NotOwner),
                "{status:?}"
            );
        }
        // キャンセル済みで開始後 → 状態が先
        assert_eq!(
            BookingLateness::ensure_withdrawable(
                &booking(BookingStatus::Cancelled),
                STUDENT,
                secs(START + 1)
            ),
            Err(BookingLatenessError::InvalidBookingState)
        );
    }

    #[test]
    fn restore_keeps_values_without_checking_rules() {
        let l = BookingLateness::restore(BOOKING, minutes(20), secs(5));
        assert_eq!(
            (l.booking_id(), l.minutes().get(), l.notified_at()),
            (BOOKING, 20, secs(5))
        );
    }
}
