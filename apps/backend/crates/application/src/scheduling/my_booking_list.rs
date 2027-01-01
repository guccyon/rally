use std::{collections::BTreeMap, time::SystemTime};

use domain::{
    identity::AccountId,
    scheduling::{Booking, BookingId, BookingLessonGoal, CancellationPreview, Slot},
};

use super::CoachIntroduction;

/// 本人の予約の一覧（[`super::ListMyBookings`] の結果）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MyBookingList {
    /// 予約（状態を問わない）と、予約したスロット。スロットの開始時刻の新しい順で、同じ開始時刻は予約の作成の
    /// 新しい順、それも同じなら予約 ID の順
    pub items: Vec<(Booking, Slot)>,
    /// `items` のコーチの紹介（コーチの ID ごと）。紹介が引けないコーチは含まない
    pub coaches: BTreeMap<AccountId, CoachIntroduction>,
    /// `items` の予約を一覧を読んだ時刻にキャンセルしたらどうなるかの見込み（予約の ID ごと）。キャンセルできない
    /// 予約（キャンセル済み）は含まない
    pub cancellations: BTreeMap<BookingId, CancellationPreview>,
    /// 生徒が今体験予約できるか（キャンセルされていない予約がなく、完了したレッスンもないときだけ true。
    /// [`Booking::is_trial_available`]）
    pub trial_available: bool,
    /// `items` の予約の「やりたいこと」（予約の ID ごと）。キャンセル済みの予約と、書いていない予約は含まない
    pub lesson_goals: BTreeMap<BookingId, BookingLessonGoal>,
    /// `items` の予約のうち、今「やりたいこと」を書ける予約の書ける境目（予約の ID ごと。開始時刻）。
    /// 開始後・開始ちょうど・キャンセル済みの予約は含まない（規則は [`BookingLessonGoal::editable_until`] の 1 か所）
    pub lesson_goal_editable_until: BTreeMap<BookingId, SystemTime>,
}
