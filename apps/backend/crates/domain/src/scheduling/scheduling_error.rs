use std::fmt;

use super::{BookingStatus, SlotId, SlotStatus};
use crate::catalog::Sport;

/// scheduling（予約と枠）の不変条件の違反。枠・定員・席・コーチのカレンダー・予約の生成と操作と、枠へのレッスン
/// メニューの結びつけと、コーチによる枠の取り下げと、本部が見る予約の一覧の期間と、コーチの受付の停止・再開（停止の理由の長さを含む）と、
/// コーチのお休み（一言の長さを含む）で返す。
///
/// 表示名など複数のコンテキストが共有する値の違反は [`crate::DomainError`] に置く。予約の確定で entitlement が
/// 「枠が残っていない」と答えたときの拒否は [`Self::LiveLessonQuotaExceeded`]（受講権の枠を使うときの違反は
/// [`crate::entitlement::EntitlementError::LiveLessonQuotaExceeded`]）。利用者に見せる文言と HTTP の状態は境界
/// （interface）が変種から決める。[`fmt::Display`] はデバッグ用。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchedulingError {
    /// スロットの開始が終了より前でない
    SlotEndsBeforeItStarts,
    /// 公開する枠の開始が現在時刻以前（過去かちょうど現在）
    SlotStartsInThePast,
    /// 公開する枠の開始が、公開する時刻から 366 日（1 年）より先（年の打ち間違いで、何年も先の枠が残るのを防ぐ）
    SlotStartsTooFarAhead,
    /// 同じコーチの時間を占める枠（`existing`）と期間が重なる
    SlotOverlaps { existing: SlotId },
    /// 別のコーチの枠をコーチのカレンダーに入れようとした、または別のコーチの枠を取り下げようとした
    SlotOfAnotherCoach,
    /// スロットが公開中（`Open`）でないので、予約・確定・取り下げできない（`status` は今の状態）
    SlotNotOpen { status: SlotStatus },
    /// スロットの定員が `min`〜`max` の整数でない
    SlotCapacityOutOfRange { min: u8, max: u8 },
    /// スロットに確定した予約が入っていない（または閉じた枠な）ので、確定した予約のキャンセルで席を空けられない
    /// （`status` は今の状態）
    SlotNotBooked { status: SlotStatus },
    /// スロットに残りの席がない（有効な予約が定員に達している。定員 1 なら二重予約）
    SlotAlreadyBooked,
    /// スロットの有効な予約（未確定か確定）の数 `active` が定員 `capacity` を超える
    SlotSeatsOverCapacity { capacity: u8, active: u32 },
    /// スロットの状態と席が合わない（予約済み（`Booked`）なら確定した予約が定員ちょうど、公開中（`Open`）なら
    /// 定員未満。`status` は渡した状態）
    SlotStatusMismatchesSeats { status: SlotStatus },
    /// その生徒はそのスロットに有効な予約をすでに持っている（同じ生徒が同じ枠を 2 回は予約できない）
    SlotAlreadyBookedByStudent,
    /// 体験予約はその生徒の初回の予約だけ（キャンセルされていない予約がすでにあるか、完了したレッスンがある）
    TrialAlreadyUsed,
    /// 月額契約の前の生徒（ビデオ通話の暦月の枠を持たない）は、体験を使った後は通常の予約もできない（体験を使い終えた
    /// 生徒が通常の予約で無料のビデオ通話を受け続けないため。[`super::Booking::is_regular_booking_available`]）
    LiveLessonNotEntitled,
    /// 予約が確定前（`Pending`）でない（`status` は今の状態）
    BookingNotPending { status: BookingStatus },
    /// 予約はすでにキャンセルしてある
    BookingAlreadyCancelled,
    /// 予約した生徒でない
    BookingOfAnotherStudent,
    /// 予約したスロットと別のスロットを渡した
    BookingOfAnotherSlot,
    /// 予約の確定で、entitlement がビデオ通話の暦月の枠が残っていないと答えた（scheduling の拒否。不変条件 1）
    LiveLessonQuotaExceeded,
    /// 別のコーチのレッスンメニューは枠に結びつけられない（枠に結びつけるのは枠のコーチ自身のメニューだけ）
    LessonMenuOfAnotherCoach,
    /// 公開中でないレッスンメニューは枠に結びつけられない
    LessonMenuNotPublished,
    /// 同期レッスンでない（非同期の）レッスンメニューは枠に結びつけられない
    LessonMenuNotLive,
    /// レッスンメニューのスポーツ（`menu`）が枠のスポーツ（`slot`）と違う
    LessonMenuSportMismatch { menu: Sport, slot: Sport },
    /// 枠の長さがレッスンメニューの 1 回の時間（`minutes` 分）と違う
    SlotLengthMismatchesLessonMenu { minutes: u8 },
    /// スロットに有効な予約（未確定か確定。`active` 件）が入っているので取り下げられない
    SlotHasActiveBookings { active: u32 },
    /// スロットはもう始まっている（開始時刻を過ぎた）ので取り下げられない
    SlotAlreadyStarted,
    /// 予約の一覧の期間の終わりが始まりより後でない（終わりの日付が始まりの日付より前）
    BookingPeriodEndsBeforeItStarts,
    /// 予約の一覧の期間が `max_days` 日より長い
    BookingPeriodTooLong { max_days: u16 },
    /// コーチの受付はすでに止めてある（停止中のコーチの受付は止められない）
    CoachAlreadySuspended,
    /// コーチの受付は止めていない（受付中のコーチの受付は再開できない）
    CoachNotSuspended,
    /// コーチの受付が止まっているので、そのコーチの枠に新しい予約はできない
    CoachNotAcceptingBookings,
    /// コーチの受付を止める理由が `max` 文字より長い
    CoachSuspensionReasonTooLong { max: usize },
    /// コーチのお休みの期間の始まりが今より後でない（始まりの日は明日以降）
    CoachLeaveStartsTooSoon,
    /// 同じコーチの期間の重なるお休みがもうある
    CoachLeaveOverlaps,
    /// 期間の有効な予約が、本部が確かめたあとに変わった（増えた・減った）
    CoachLeavePreviewOutdated,
    /// コーチのお休みで生徒に添える一言が `max` 文字より長い
    CoachLeaveNoteTooLong { max: usize },
    /// 毎週のまとめ公開の週数が `min`〜`max` の整数でない
    SeriesWeeksOutOfRange { min: u8, max: u8 },
    /// 毎週のまとめ公開の 1 回の枠の長さが 7 日以上（次の週の回と重なる長さ）
    SeriesSlotTooLong,
    /// 公開しない週に、並びの回の開始時刻でない時刻がある
    ExcludedOccurrenceNotInSeries,
    /// 公開しない週が並びの全部の回を指している（公開する回がない）
    NothingToPublish,
}

impl fmt::Display for SchedulingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

impl std::error::Error for SchedulingError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_is_the_debug_form() {
        assert_eq!(
            SchedulingError::SlotAlreadyBooked.to_string(),
            "SlotAlreadyBooked"
        );
        assert_eq!(
            SchedulingError::SlotCapacityOutOfRange { min: 1, max: 6 }.to_string(),
            "SlotCapacityOutOfRange { min: 1, max: 6 }"
        );
    }
}
