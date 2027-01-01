// 受け入れの試験（実装より先に書いた。本体の `BookingPractice` は実装の担当が、倣う先の `booking_lesson_goal.rs` の向きを
// 逆にした形でこの試験の上に足す。設計書 §4.3）。期待する振る舞い:
// - `editable_from`: キャンセル済みは `None`、ほかは予約の開始時刻。`is_writable` は `now >= editable_from`（開始ちょうどは書ける）
// - `write` の判定順は NotOwnSlot → BookingCancelled → NotStarted
// - 直しても `created_at`・`done_at` は残り、`body`・`updated_at` だけ変わる
// - `mark_done` は記録済みなら `done_at` を変えない、`unmark_done` は未記録なら何も変えない（冪等）。
//   本人の予約でなければ NotOwnBooking、キャンセル済みは BookingCancelled（本人確認が先）
// - 想定する形: `BookingPractice::restore(booking_id, body, created_at, updated_at, done_at: Option<SystemTime>)`、
//   読む口 `booking_id()`・`body()`・`created_at()`・`updated_at()`・`done_at()`。

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use crate::{
        catalog::Sport,
        identity::AccountId,
        scheduling::{
            Booking, BookingId, BookingPracticeBody, BookingPracticeError, BookingStatus, Slot,
            SlotId, SlotSeats, SlotStatus,
        },
    };

    use super::*;

    const STUDENT: AccountId = AccountId::from_u128(1);
    const OTHER_STUDENT: AccountId = AccountId::from_u128(2);
    const COACH: AccountId = AccountId::from_u128(7);
    const OTHER_COACH: AccountId = AccountId::from_u128(8);

    fn at(hour: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(hour * 3600)
    }

    /// 10 時開始のレッスンの予約（`STUDENT` のもの、コーチは `COACH`）。
    fn booking(status: BookingStatus) -> Booking {
        let slot = Slot::restore(
            SlotId::from_u128(1),
            COACH,
            Sport::Tennis,
            at(10),
            at(11),
            SlotStatus::Open,
            SlotSeats::default(),
        )
        .unwrap();
        Booking::restore(
            BookingId::from_u128(100),
            STUDENT,
            &slot,
            false,
            status,
            at(0),
            None,
            (status == BookingStatus::Cancelled).then(|| at(3)),
        )
    }

    fn body(text: &str) -> BookingPracticeBody {
        BookingPracticeBody::parse(text).unwrap()
    }

    fn practice(done_at: Option<SystemTime>) -> BookingPractice {
        BookingPractice::restore(
            BookingId::from_u128(100),
            body("前の練習"),
            at(11),
            at(12),
            done_at,
        )
    }

    #[test]
    fn editable_from_is_the_start_unless_cancelled() {
        for status in [BookingStatus::Pending, BookingStatus::Confirmed] {
            assert_eq!(
                BookingPractice::editable_from(&booking(status)),
                Some(at(10))
            );
        }
        assert_eq!(
            BookingPractice::editable_from(&booking(BookingStatus::Cancelled)),
            None
        );
    }

    #[test]
    fn is_writable_from_the_start_inclusive() {
        let booking = booking(BookingStatus::Confirmed);
        assert!(!BookingPractice::is_writable(&booking, at(0)));
        assert!(!BookingPractice::is_writable(
            &booking,
            at(10) - Duration::from_nanos(1)
        ));
        // 開始時刻ちょうどから書ける（やりたいことと向きが逆）
        assert!(BookingPractice::is_writable(&booking, at(10)));
        assert!(BookingPractice::is_writable(&booking, at(500)));
        // キャンセル済みは開始後でも書けない
        assert!(!BookingPractice::is_writable(
            &self::booking(BookingStatus::Cancelled),
            at(12)
        ));
        // 確定待ちのまま開始を過ぎた予約も書ける（設計書 R-3）
        assert!(BookingPractice::is_writable(
            &self::booking(BookingStatus::Pending),
            at(12)
        ));
    }

    #[test]
    fn first_write_sets_both_times_to_now_and_no_done_at() {
        let p = BookingPractice::write(
            &booking(BookingStatus::Confirmed),
            COACH,
            None,
            body("素振りを 50 回"),
            at(12),
        )
        .unwrap();
        assert_eq!(p.booking_id(), BookingId::from_u128(100));
        assert_eq!(p.body().as_str(), "素振りを 50 回");
        assert_eq!((p.created_at(), p.updated_at()), (at(12), at(12)));
        assert_eq!(p.done_at(), None);
    }

    #[test]
    fn write_at_the_exact_start_is_accepted_and_just_before_is_not_started() {
        let booking = booking(BookingStatus::Confirmed);
        assert!(BookingPractice::write(&booking, COACH, None, body("a"), at(10)).is_ok());
        assert_eq!(
            BookingPractice::write(
                &booking,
                COACH,
                None,
                body("a"),
                at(10) - Duration::from_nanos(1)
            ),
            Err(BookingPracticeError::NotStarted)
        );
        assert_eq!(
            BookingPractice::write(&booking, COACH, None, body("a"), at(1)),
            Err(BookingPracticeError::NotStarted)
        );
    }

    #[test]
    fn rewrite_keeps_created_at_and_done_at_and_replaces_body_and_updated_at() {
        let booking = booking(BookingStatus::Confirmed);
        let done = practice(Some(at(20)));
        let p = BookingPractice::write(&booking, COACH, Some(&done), body("新しい練習"), at(30))
            .unwrap();
        assert_eq!(p.body().as_str(), "新しい練習");
        assert_eq!(
            p.created_at(),
            at(11),
            "created_at は最初に残した時刻のまま"
        );
        assert_eq!(p.updated_at(), at(30));
        assert_eq!(p.done_at(), Some(at(20)), "直しても「やった」は残る");
        // まだのものを直してもまだのまま
        let not_done = practice(None);
        let p =
            BookingPractice::write(&booking, COACH, Some(&not_done), body("x"), at(30)).unwrap();
        assert_eq!(p.done_at(), None);
    }

    #[test]
    fn cancelled_is_rejected_even_before_the_start_and_before_not_started() {
        let booking = booking(BookingStatus::Cancelled);
        for now in [1, 12] {
            assert_eq!(
                BookingPractice::write(&booking, COACH, None, body("a"), at(now)),
                Err(BookingPracticeError::BookingCancelled),
                "now={now}"
            );
        }
    }

    #[test]
    fn another_coach_is_rejected_first_whatever_else_is_wrong() {
        // 自分のスロットでない判定が、キャンセル済み・開始前より先
        for (status, now) in [
            (BookingStatus::Confirmed, 1),
            (BookingStatus::Confirmed, 12),
            (BookingStatus::Cancelled, 1),
            (BookingStatus::Cancelled, 12),
        ] {
            assert_eq!(
                BookingPractice::write(&booking(status), OTHER_COACH, None, body("a"), at(now)),
                Err(BookingPracticeError::NotOwnSlot),
                "{status:?} at {now}"
            );
        }
        // 生徒本人でもコーチでなければ書けない
        assert_eq!(
            BookingPractice::write(
                &booking(BookingStatus::Confirmed),
                STUDENT,
                None,
                body("a"),
                at(12)
            ),
            Err(BookingPracticeError::NotOwnSlot)
        );
    }

    #[test]
    fn mark_done_stamps_now_and_touches_nothing_else() {
        let before = practice(None);
        let after = before
            .mark_done(&booking(BookingStatus::Confirmed), STUDENT, at(40))
            .unwrap();
        assert_eq!(after.done_at(), Some(at(40)));
        assert_eq!(after.body(), before.body());
        assert_eq!(after.created_at(), before.created_at());
        assert_eq!(
            after.updated_at(),
            before.updated_at(),
            "記録は updated_at に触れない"
        );
    }

    #[test]
    fn mark_done_twice_keeps_the_first_done_at() {
        let done = practice(Some(at(40)));
        let again = done
            .mark_done(&booking(BookingStatus::Confirmed), STUDENT, at(99))
            .unwrap();
        assert_eq!(again, done);
    }

    #[test]
    fn unmark_done_clears_and_is_a_noop_when_not_done() {
        let booking = booking(BookingStatus::Confirmed);
        let done = practice(Some(at(40)));
        let cleared = done.unmark_done(&booking, STUDENT).unwrap();
        assert_eq!(cleared.done_at(), None);
        assert_eq!(cleared.body(), done.body());
        assert_eq!(cleared.updated_at(), done.updated_at());
        let not_done = practice(None);
        assert_eq!(not_done.unmark_done(&booking, STUDENT).unwrap(), not_done);
    }

    #[test]
    fn mark_and_unmark_reject_other_students_and_cancelled_bookings() {
        let p = practice(Some(at(40)));
        let confirmed = booking(BookingStatus::Confirmed);
        assert_eq!(
            p.mark_done(&confirmed, OTHER_STUDENT, at(41)),
            Err(BookingPracticeError::NotOwnBooking)
        );
        assert_eq!(
            p.unmark_done(&confirmed, OTHER_STUDENT),
            Err(BookingPracticeError::NotOwnBooking)
        );
        // コーチは記録できない
        assert_eq!(
            p.mark_done(&confirmed, COACH, at(41)),
            Err(BookingPracticeError::NotOwnBooking)
        );
        let cancelled = booking(BookingStatus::Cancelled);
        assert_eq!(
            p.mark_done(&cancelled, STUDENT, at(41)),
            Err(BookingPracticeError::BookingCancelled)
        );
        assert_eq!(
            p.unmark_done(&cancelled, STUDENT),
            Err(BookingPracticeError::BookingCancelled)
        );
        // 本人でない判定が先
        assert_eq!(
            p.mark_done(&cancelled, OTHER_STUDENT, at(41)),
            Err(BookingPracticeError::NotOwnBooking)
        );
    }
}
