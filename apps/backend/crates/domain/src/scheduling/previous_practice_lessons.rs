use std::{collections::BTreeMap, time::SystemTime};

use crate::identity::AccountId;

use super::{Booking, BookingId, BookingStatus};

/// コーチの一覧と生徒の一覧が「前回の練習を出す次の回」と「その前回の回」を決める 1 か所（ADR 0024 決定 3）。練習の有無は見ない。
///
/// (生徒, コーチ) ごとに、次の回 = キャンセル済みでなく開始前（`now < starts_at`）の一番早い 1 件、
/// 前回の回 = キャンセル済みでなく開始後（`now >= starts_at`）で次の回より前に始まる一番遅い 1 件。
/// キャンセル済みは開始の前後を問わずどちらにもならない。確定待ちのまま開始を過ぎた回は前回の候補になる。
/// 同じ開始時刻は、作成の新しい方、次に予約 ID の大きい方を前回にする。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreviousPracticeLessons;

impl PreviousPracticeLessons {
    /// `bookings` から、次の回の予約 ID → 前回の回の予約 ID を返す。前回の回が無い次の回は載せない。
    pub fn pick(bookings: &[Booking], now: SystemTime) -> BTreeMap<BookingId, BookingId> {
        let mut pairs: BTreeMap<(AccountId, AccountId), Vec<&Booking>> = BTreeMap::new();
        for booking in bookings
            .iter()
            .filter(|b| b.status() != BookingStatus::Cancelled)
        {
            pairs
                .entry((booking.student_id(), booking.coach_id()))
                .or_default()
                .push(booking);
        }
        fn key(b: &&&Booking) -> (SystemTime, SystemTime, BookingId) {
            (b.starts_at(), b.created_at(), b.id())
        }
        pairs
            .into_values()
            .filter_map(|group| {
                let next = group
                    .iter()
                    .filter(|b| now < b.starts_at())
                    .min_by_key(key)?;
                // 開始後の回は必ず次の回（開始前）より前に始まるので、次の回との前後は比べない
                let previous = group
                    .iter()
                    .filter(|b| now >= b.starts_at())
                    .max_by_key(key)?;
                Some((next.id(), previous.id()))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeMap,
        time::{Duration, SystemTime},
    };

    use crate::{
        catalog::Sport,
        identity::AccountId,
        scheduling::{Booking, BookingId, BookingStatus, Slot, SlotId, SlotSeats, SlotStatus},
    };

    use super::*;

    const STUDENT: AccountId = AccountId::from_u128(1);
    const OTHER_STUDENT: AccountId = AccountId::from_u128(2);
    const COACH: AccountId = AccountId::from_u128(7);
    const OTHER_COACH: AccountId = AccountId::from_u128(8);

    /// 10 時を「今」にする（`at(h)` は h 時間目。10 より前は開始後、後は開始前）。
    const NOW_HOUR: u64 = 10;

    fn at(hour: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(hour * 3600)
    }

    fn now() -> SystemTime {
        at(NOW_HOUR)
    }

    /// 予約 `id`（ID は `id`、枠の ID も `id`）。`start` 時に始まる。`created` 時に作られた。
    fn booking_at(
        id: u128,
        student: AccountId,
        coach: AccountId,
        start: u64,
        status: BookingStatus,
        created: u64,
    ) -> Booking {
        let slot = Slot::restore(
            SlotId::from_u128(id),
            coach,
            Sport::Tennis,
            at(start),
            at(start + 1),
            SlotStatus::Open,
            SlotSeats::default(),
        )
        .unwrap();
        Booking::restore(
            BookingId::from_u128(id),
            student,
            &slot,
            false,
            status,
            at(created),
            None,
            (status == BookingStatus::Cancelled).then(|| at(created + 1)),
        )
    }

    fn b(id: u128, start: u64, status: BookingStatus) -> Booking {
        booking_at(id, STUDENT, COACH, start, status, 0)
    }

    fn id(n: u128) -> BookingId {
        BookingId::from_u128(n)
    }

    fn pick(bookings: &[Booking]) -> BTreeMap<BookingId, BookingId> {
        PreviousPracticeLessons::pick(bookings, now())
    }

    #[test]
    fn only_the_next_lesson_gets_the_previous_one() {
        // 開始後 1・2、開始前 3・4。次の回は 3 だけで、前回は 2（4 には付けない）
        let bookings = [
            b(1, 2, BookingStatus::Confirmed),
            b(2, 5, BookingStatus::Confirmed),
            b(3, 20, BookingStatus::Confirmed),
            b(4, 30, BookingStatus::Confirmed),
        ];
        assert_eq!(pick(&bookings), BTreeMap::from([(id(3), id(2))]));
    }

    #[test]
    fn input_order_does_not_matter() {
        let bookings = [
            b(4, 30, BookingStatus::Confirmed),
            b(2, 5, BookingStatus::Confirmed),
            b(3, 20, BookingStatus::Confirmed),
            b(1, 2, BookingStatus::Confirmed),
        ];
        assert_eq!(pick(&bookings), BTreeMap::from([(id(3), id(2))]));
    }

    #[test]
    fn a_lesson_with_another_coach_in_between_still_uses_the_same_coachs_previous() {
        // 生徒は コーチ A(2時)→ コーチ B(6時) → コーチ A(20時)。A の次の回の前回は A の 2 時で、B の 6 時ではない
        let bookings = [
            booking_at(1, STUDENT, COACH, 2, BookingStatus::Confirmed, 0),
            booking_at(2, STUDENT, OTHER_COACH, 6, BookingStatus::Confirmed, 0),
            booking_at(3, STUDENT, COACH, 20, BookingStatus::Confirmed, 0),
        ];
        assert_eq!(pick(&bookings), BTreeMap::from([(id(3), id(1))]));
    }

    #[test]
    fn each_student_coach_pair_is_picked_independently() {
        let bookings = [
            booking_at(1, STUDENT, COACH, 2, BookingStatus::Confirmed, 0),
            booking_at(2, STUDENT, COACH, 20, BookingStatus::Confirmed, 0),
            booking_at(3, STUDENT, OTHER_COACH, 3, BookingStatus::Confirmed, 0),
            booking_at(4, STUDENT, OTHER_COACH, 21, BookingStatus::Confirmed, 0),
            booking_at(5, OTHER_STUDENT, COACH, 4, BookingStatus::Confirmed, 0),
            booking_at(6, OTHER_STUDENT, COACH, 22, BookingStatus::Confirmed, 0),
        ];
        assert_eq!(
            pick(&bookings),
            BTreeMap::from([(id(2), id(1)), (id(4), id(3)), (id(6), id(5))])
        );
    }

    #[test]
    fn a_lesson_cancelled_after_its_start_is_skipped_for_the_one_before() {
        // 開始後にキャンセルされた 2 を飛ばし、その前のキャンセル済みでない 1 が前回の回
        let bookings = [
            b(1, 2, BookingStatus::Confirmed),
            b(2, 6, BookingStatus::Cancelled),
            b(3, 20, BookingStatus::Confirmed),
        ];
        assert_eq!(pick(&bookings), BTreeMap::from([(id(3), id(1))]));
    }

    #[test]
    fn a_lesson_cancelled_before_its_start_is_skipped_too() {
        let bookings = [
            b(1, 2, BookingStatus::Confirmed),
            b(2, 20, BookingStatus::Cancelled),
            b(3, 30, BookingStatus::Confirmed),
        ];
        // 20 時の回はキャンセル済みなので次の回は 30 時の 3。前回は 1
        assert_eq!(pick(&bookings), BTreeMap::from([(id(3), id(1))]));
    }

    #[test]
    fn pending_lessons_after_their_start_are_candidates() {
        // 確定待ちのまま開始を過ぎた回も前回の回（設計書 R-3）
        let bookings = [
            b(1, 2, BookingStatus::Confirmed),
            b(2, 6, BookingStatus::Pending),
            b(3, 20, BookingStatus::Confirmed),
        ];
        assert_eq!(pick(&bookings), BTreeMap::from([(id(3), id(2))]));
        // 開始前の確定待ちは次の回になれる
        let bookings = [
            b(1, 2, BookingStatus::Confirmed),
            b(3, 20, BookingStatus::Pending),
        ];
        assert_eq!(pick(&bookings), BTreeMap::from([(id(3), id(1))]));
    }

    #[test]
    fn no_previous_lesson_means_no_entry() {
        // 初めての予約（前回の回が無い）
        assert!(pick(&[b(1, 20, BookingStatus::Confirmed)]).is_empty());
        // 開始後の回だけ（次の回が無い）
        assert!(pick(&[b(1, 2, BookingStatus::Confirmed)]).is_empty());
        // 前の回が全部キャンセル済み
        assert!(
            pick(&[
                b(1, 2, BookingStatus::Cancelled),
                b(2, 6, BookingStatus::Cancelled),
                b(3, 20, BookingStatus::Confirmed),
            ])
            .is_empty()
        );
        // 別のコーチの回しか前に無い
        assert!(
            pick(&[
                booking_at(1, STUDENT, OTHER_COACH, 2, BookingStatus::Confirmed, 0),
                booking_at(3, STUDENT, COACH, 20, BookingStatus::Confirmed, 0),
            ])
            .is_empty()
        );
        assert!(pick(&[]).is_empty());
    }

    #[test]
    fn the_start_exactly_now_counts_as_started() {
        // now ちょうどに始まる回は開始後（前回の候補）。now の次の時刻の回が次の回
        let bookings = [
            b(1, NOW_HOUR, BookingStatus::Confirmed),
            b(2, NOW_HOUR + 1, BookingStatus::Confirmed),
        ];
        assert_eq!(pick(&bookings), BTreeMap::from([(id(2), id(1))]));
    }

    #[test]
    fn same_start_time_prefers_the_newer_created_then_the_booking_id() {
        // 同じ開始時刻の 2 件（別の枠）。作成の新しい方が前回
        let bookings = [
            booking_at(1, STUDENT, COACH, 5, BookingStatus::Confirmed, 1),
            booking_at(2, STUDENT, COACH, 5, BookingStatus::Confirmed, 3),
            booking_at(9, STUDENT, COACH, 20, BookingStatus::Confirmed, 0),
        ];
        assert_eq!(pick(&bookings), BTreeMap::from([(id(9), id(2))]));
        // 作成も同じなら予約 ID が大きい方（`BookingId` の順で最後の 1 件）
        let bookings = [
            booking_at(1, STUDENT, COACH, 5, BookingStatus::Confirmed, 1),
            booking_at(2, STUDENT, COACH, 5, BookingStatus::Confirmed, 1),
            booking_at(9, STUDENT, COACH, 20, BookingStatus::Confirmed, 0),
        ];
        assert_eq!(pick(&bookings), BTreeMap::from([(id(9), id(2))]));
    }
}
