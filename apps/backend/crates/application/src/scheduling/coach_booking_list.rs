use std::{collections::BTreeMap, time::SystemTime};

use domain::{
    identity::AccountId,
    live_lesson::LiveLessonSession,
    profile::DisplayName,
    scheduling::{Booking, BookingId, BookingLateness, BookingLessonGoal, BookingPractice, Slot},
};
use time::Date;

/// コーチの自分の予約の一覧（[`super::ListCoachBookings`] の結果）。
#[derive(Debug, Clone, PartialEq)]
pub struct CoachBookingList {
    /// 期間の始まりの日付（日本時間。含む）。日付をどちらも省いて期間で絞らなかったときは `None`
    pub from: Option<Date>,
    /// 期間の終わりの日付（日本時間。含む）。日付をどちらも省いて期間で絞らなかったときは `None`
    pub to: Option<Date>,
    /// コーチのスロットへの予約（状態を問わない。期間があればスロットの開始がその期間に入るものだけ）と、予約された
    /// スロット。スロットの開始時刻の古い順で、同じ開始時刻は予約の作成の新しい順、それも同じなら予約 ID の順
    pub items: Vec<(Booking, Slot)>,
    /// `items` の生徒の表示名（生徒の ID ごと）。表示名が引けない生徒は含まない
    pub students: BTreeMap<AccountId, DisplayName>,
    /// `items` の予約が結び付いた通話中のセッション（予約 ID ごと。グループレッスンでは結び付いた予約のどれにも同じ
    /// セッションが入る）。終了したセッション（本部が終わらせたものを含む）と、セッションのない予約は含まない
    pub sessions: BTreeMap<BookingId, LiveLessonSession>,
    /// `items` の予約の「やりたいこと」（予約の ID ごと）。キャンセル済みの予約と、書いていない予約は含まない
    pub lesson_goals: BTreeMap<BookingId, BookingLessonGoal>,
    /// `items` の予約に残した「次までの練習」（予約の ID ごと）。キャンセル済みの予約と、残していない予約は含まない
    pub practices: BTreeMap<BookingId, BookingPractice>,
    /// `items` の予約のうち、練習を残せる境目（予約の ID ごと。開始時刻ちょうどから）。キャンセル済みの予約は含まない
    /// （規則は [`BookingPractice::editable_from`] の 1 か所）
    pub practice_editable_from: BTreeMap<BookingId, SystemTime>,
    /// 「次の回」の予約に載せる前回の回の練習（次の回の予約 ID → 前回の回の予約 ID と練習）。`items` に入った次の回だけ。
    /// 前回の回が期間の外にあっても載る。選び方は [`domain::scheduling::PreviousPracticeLessons::pick`] の 1 か所
    pub previous_practices: BTreeMap<BookingId, (BookingId, BookingPractice)>,
    /// `previous_practices` の前回の回の開始時刻（前回の回の予約 ID ごと）。前回の回は期間の外にあって `items` に
    /// 無いことがあるので、ここに持つ
    pub previous_practice_starts_at: BTreeMap<BookingId, SystemTime>,
    /// `items` の予約の「遅れの知らせ」（予約の ID ごと。開始後も載る）。キャンセル済みの予約と、知らせていない予約は含まない
    pub latenesses: BTreeMap<BookingId, BookingLateness>,
}
