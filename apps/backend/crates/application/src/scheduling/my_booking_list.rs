use std::{collections::BTreeMap, time::SystemTime};

use domain::{
    identity::AccountId,
    scheduling::{
        Booking, BookingId, BookingLateness, BookingLessonGoal, BookingPractice,
        CancellationPreview, Slot,
    },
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
    /// `items` の予約に付いた「次までの練習」（予約の ID ごと）。キャンセル済みの予約と、残していない予約は含まない
    pub practices: BTreeMap<BookingId, BookingPractice>,
    /// 「次の回」の予約に載せる前回の回の練習（次の回の予約 ID → 前回の回の予約 ID と練習）。選び方は
    /// [`domain::scheduling::PreviousPracticeLessons::pick`] の 1 か所。前回の回に練習が無いときは含まない
    pub previous_practices: BTreeMap<BookingId, (BookingId, BookingPractice)>,
    /// `previous_practices` の前回の回の開始時刻（前回の回の予約 ID ごと）。前回の回は期間の外にあって `items` に
    /// 無いことがあるので、ここに持つ
    pub previous_practice_starts_at: BTreeMap<BookingId, SystemTime>,
    /// `items` の予約の「遅れの知らせ」（予約の ID ごと）。キャンセル済みの予約と、知らせていない予約は含まない
    pub latenesses: BTreeMap<BookingId, BookingLateness>,
    /// `items` の確定済みの予約の、遅れを知らせられる時間（予約の ID ごと。始まり〔開始の 2 時間前〕と終わり〔開始時刻〕）。
    /// 知らせの有無にかかわらず、開始後も含む。確定済みでない予約は含まない（規則は [`BookingLateness`] の 1 か所）
    pub lateness_windows: BTreeMap<BookingId, (SystemTime, SystemTime)>,
}
