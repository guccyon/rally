use std::time::{Duration, SystemTime};

use super::{SchedulingError, SlotCapacity, SlotId, SlotSeats, SlotStatus};
use crate::{
    catalog::Sport,
    catalog::{LessonFormat, LessonMenu, LessonMenuId},
    identity::{Account, AccountId},
    profile::CoachSportFilter,
};

/// 公開する枠の開始の上限（公開する時刻から 366 日）。閏年をまたいでも「ちょうど 1 年先」を含められるよう、
/// 365 日でなく 366 日にする。
const MAX_START_AHEAD: Duration = Duration::from_secs(366 * 24 * 60 * 60);

/// スロット（glossary の slot）。コーチが公開する予約枠で、開始は終了より前。
///
/// 期間は開始を含み終了を含まない（`[starts_at, ends_at)`）。前の枠の終了と次の枠の開始が
/// 同じ時刻なら重ならない。
///
/// 定員（[`SlotCapacity`]。1〜6）までの有効な予約（未確定か確定）を受ける。確定した予約が定員に達すると
/// [`SlotStatus::Booked`] になり、キャンセルで空きができると [`SlotStatus::Open`] に戻る。定員 1 の枠は
/// マンツーマン（予約の確定で埋まり、確定した予約のキャンセルで公開中に戻る）。
///
/// コーチは、予約の入っていない・まだ始まっていない公開中の自分の枠を取り下げられる（[`Slot::withdraw`]。
/// [`SlotStatus::Closed`] にする）。
///
/// 任意でコーチのレッスンメニュー（catalog の [`LessonMenu`]）に結びつく（[`Slot::with_lesson_menu`]）。持つのは
/// メニューの ID だけで、メニューの中身（名前・時間）の持ち主は catalog。結びつけるのは公開のときだけ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    id: SlotId,
    coach_id: AccountId,
    sport: Sport,
    starts_at: SystemTime,
    ends_at: SystemTime,
    status: SlotStatus,
    seats: SlotSeats,
    lesson_menu_id: Option<LessonMenuId>,
}

impl Slot {
    /// 公開する枠を作る（状態は [`SlotStatus::Open`]、予約はない）。開始が終了より前でなければ
    /// [`SchedulingError::SlotEndsBeforeItStarts`]。同じコーチの枠との重なりは [`super::CoachCalendar`] が判定する。
    pub fn publish(
        id: SlotId,
        coach_id: AccountId,
        sport: Sport,
        starts_at: SystemTime,
        ends_at: SystemTime,
        capacity: SlotCapacity,
    ) -> Result<Self, SchedulingError> {
        Self::restore(
            id,
            coach_id,
            sport,
            starts_at,
            ends_at,
            SlotStatus::Open,
            SlotSeats::vacant(capacity),
        )
    }

    /// 公開する枠の開始が、時刻 `now` より後かを確かめる。開始が `now` 以前（過去か、ちょうど現在）なら
    /// [`SchedulingError::SlotStartsInThePast`]（どの一覧にも出ず、予約もできない枠になるため）。公開のときだけ呼ぶ
    /// （保存した枠を読み戻す [`Slot::restore`] は、始まった枠も読めなければならないので確かめない）。
    pub fn ensure_starts_after(&self, now: SystemTime) -> Result<(), SchedulingError> {
        if self.starts_at <= now {
            return Err(SchedulingError::SlotStartsInThePast);
        }
        Ok(())
    }

    /// 公開する枠の開始が、時刻 `now` から [`MAX_START_AHEAD`]（366 日）以内かを確かめる。それより先なら
    /// [`SchedulingError::SlotStartsTooFarAhead`]（ちょうど 366 日先は公開できる）。公開のときだけ呼ぶ
    /// （[`Slot::restore`] は保存した枠を読み戻すだけなので確かめない）。
    pub fn ensure_starts_within(&self, now: SystemTime) -> Result<(), SchedulingError> {
        if self.starts_at > now + MAX_START_AHEAD {
            return Err(SchedulingError::SlotStartsTooFarAhead);
        }
        Ok(())
    }

    /// 保存した枠を読み戻す（状態を問わない）。開始と終了の検証は [`Slot::publish`] と同じ。
    /// `seats` は保存先が予約の行から数えた席（[`SlotSeats::restore`]）。状態と席が合わなければ
    /// [`SchedulingError::SlotStatusMismatchesSeats`]（予約済みなら確定した予約が定員ちょうど、公開中なら定員未満。
    /// 閉じた枠は問わない）。
    pub fn restore(
        id: SlotId,
        coach_id: AccountId,
        sport: Sport,
        starts_at: SystemTime,
        ends_at: SystemTime,
        status: SlotStatus,
        seats: SlotSeats,
    ) -> Result<Self, SchedulingError> {
        if starts_at >= ends_at {
            return Err(SchedulingError::SlotEndsBeforeItStarts);
        }
        let consistent = match status {
            SlotStatus::Open => !seats.is_fully_confirmed(),
            SlotStatus::Booked => seats.is_fully_confirmed(),
            SlotStatus::Closed => true,
        };
        if !consistent {
            return Err(SchedulingError::SlotStatusMismatchesSeats { status });
        }
        Ok(Self {
            id,
            coach_id,
            sport,
            starts_at,
            ends_at,
            status,
            seats,
            lesson_menu_id: None,
        })
    }

    /// 公開する枠（[`Slot::publish`] で作った枠）をレッスンメニュー `menu` に結びつける。
    ///
    /// 結びつけられるのは、枠のコーチ自身の・公開中の・同期のメニューで、スポーツが枠と同じで、1 回の時間が枠の長さと
    /// 同じもの。違えば順に [`SchedulingError::LessonMenuOfAnotherCoach`]・[`SchedulingError::LessonMenuNotPublished`]・
    /// [`SchedulingError::LessonMenuNotLive`]・[`SchedulingError::LessonMenuSportMismatch`]・
    /// [`SchedulingError::SlotLengthMismatchesLessonMenu`]。
    pub fn with_lesson_menu(mut self, menu: &LessonMenu) -> Result<Self, SchedulingError> {
        if menu.coach_id() != self.coach_id {
            return Err(SchedulingError::LessonMenuOfAnotherCoach);
        }
        if !menu.is_published() {
            return Err(SchedulingError::LessonMenuNotPublished);
        }
        let LessonFormat::Live(duration) = menu.format() else {
            return Err(SchedulingError::LessonMenuNotLive);
        };
        if menu.sport() != self.sport {
            return Err(SchedulingError::LessonMenuSportMismatch {
                menu: menu.sport(),
                slot: self.sport,
            });
        }
        let minutes = Duration::from_secs(u64::from(duration.minutes()) * 60);
        if self.ends_at.duration_since(self.starts_at).ok() != Some(minutes) {
            return Err(SchedulingError::SlotLengthMismatchesLessonMenu {
                minutes: duration.minutes(),
            });
        }
        self.lesson_menu_id = Some(menu.id());
        Ok(self)
    }

    /// 保存先から読んだ枠に、結びついていたレッスンメニューの ID を戻す（保存先の実装用。結びつけたときに
    /// [`Slot::with_lesson_menu`] で確かめているので、ここでは確かめない）。
    pub const fn with_restored_lesson_menu(mut self, lesson_menu_id: Option<LessonMenuId>) -> Self {
        self.lesson_menu_id = lesson_menu_id;
        self
    }

    pub const fn id(&self) -> SlotId {
        self.id
    }

    pub const fn coach_id(&self) -> AccountId {
        self.coach_id
    }

    /// 需給を絞るコーチの指定に当てはまるか。指定があればその ID が枠のコーチのときだけ、なければどの枠も当てはまる。
    /// コーチでない ID・ない ID はどの枠にも当てはまらない（数は 0 になる。予約の一覧の
    /// [`Booking::matches_coach`](super::Booking::matches_coach) と同じ扱い）。予約枠の需給が使う。
    pub fn matches_coach(&self, coach_id: Option<AccountId>) -> bool {
        coach_id.is_none_or(|coach_id| self.coach_id == coach_id)
    }

    /// 需給を絞るレッスンメニューの指定に当てはまるか。指定があれば枠に結びついたメニュー（[`Self::lesson_menu_id`]）が
    /// それと同じときだけ、なければどの枠も当てはまる。メニューのない枠・ないメニューの ID はどの枠にも当てはまらない
    /// （数は 0 になる。予約の一覧の [`Booking::matches_lesson_menu`](super::Booking::matches_lesson_menu) と同じ扱い）。
    /// 予約枠の需給が使う。
    pub fn matches_lesson_menu(&self, lesson_menu_id: Option<LessonMenuId>) -> bool {
        lesson_menu_id.is_none_or(|id| self.lesson_menu_id == Some(id))
    }

    /// 需給を絞る競技の指定に当てはまるか。枠のコーチのアカウント `coach`（引けなければ `None`）の提供スポーツで決め
    /// （判定は [`CoachSportFilter`] の 1 か所。枠そのもののスポーツ [`Self::sport`] では決めない）、指定がなければ
    /// どの枠も当てはまる。指定があるときは、`coach` が枠のコーチのアカウントで競技を提供するときだけ当てはまる
    /// （アカウントが引けない枠は当てはまらない）。予約枠の需給が使う。
    pub fn matches_coach_sport(&self, sport: CoachSportFilter, coach: Option<&Account>) -> bool {
        sport.sport().is_none()
            || coach.is_some_and(|coach| coach.id() == self.coach_id && sport.matches(coach))
    }

    pub const fn sport(&self) -> Sport {
        self.sport
    }

    pub const fn starts_at(&self) -> SystemTime {
        self.starts_at
    }

    pub const fn ends_at(&self) -> SystemTime {
        self.ends_at
    }

    pub const fn status(&self) -> SlotStatus {
        self.status
    }

    pub const fn capacity(&self) -> SlotCapacity {
        self.seats.capacity()
    }

    /// 結びついたレッスンメニュー。なければ `None`。
    pub const fn lesson_menu_id(&self) -> Option<LessonMenuId> {
        self.lesson_menu_id
    }

    /// 定員と有効な予約の数。
    pub const fn seats(&self) -> SlotSeats {
        self.seats
    }

    /// 残りの席（定員 − 有効な予約の数）。
    pub const fn remaining_seats(&self) -> u32 {
        self.seats.remaining()
    }

    /// 予約を受けられるか。公開中でなければ [`SchedulingError::SlotNotOpen`]、残りの席がなければ
    /// [`SchedulingError::SlotAlreadyBooked`]（満席）。何も変えない。
    pub fn ensure_seat_available(&self) -> Result<(), SchedulingError> {
        if self.status != SlotStatus::Open {
            return Err(SchedulingError::SlotNotOpen {
                status: self.status,
            });
        }
        if self.remaining_seats() == 0 {
            return Err(SchedulingError::SlotAlreadyBooked);
        }
        Ok(())
    }

    /// 未確定の予約で席を 1 つ押さえる（状態は変えない）。受けられなければ [`Slot::ensure_seat_available`] の
    /// エラーで、何も変えない。予約の作成（[`super::Booking::reserve`]）から呼ぶ。
    pub(super) fn hold(&mut self) -> Result<(), SchedulingError> {
        self.ensure_seat_available()?;
        self.seats.hold();
        Ok(())
    }

    /// 予約の確定で席を確定に移す。確定した予約が定員に達したら [`SlotStatus::Open`] → [`SlotStatus::Booked`]。
    /// 公開中でなければ [`SchedulingError::SlotNotOpen`] で、何も変えない。予約の確定（[`super::Booking::confirm`]）から呼ぶ。
    pub(super) fn book(&mut self) -> Result<(), SchedulingError> {
        if self.status != SlotStatus::Open {
            return Err(SchedulingError::SlotNotOpen {
                status: self.status,
            });
        }
        self.seats.confirm();
        if self.seats.is_fully_confirmed() {
            self.status = SlotStatus::Booked;
        }
        Ok(())
    }

    /// 未確定の予約のキャンセルで押さえた席を空ける（状態は変えない）。予約のキャンセル
    /// （[`super::Booking::cancel`]）から呼ぶ。
    pub(super) fn release_hold(&mut self) {
        self.seats.release_pending();
    }

    /// 確定した予約のキャンセルで席を空ける。予約済み（[`SlotStatus::Booked`]）なら公開中に戻す。
    /// 確定した予約が入っていない（または閉じた枠）なら [`SchedulingError::SlotNotBooked`] で、何も変えない。
    /// 予約のキャンセル（[`super::Booking::cancel`]）から呼ぶ。
    pub(super) fn release(&mut self) -> Result<(), SchedulingError> {
        if self.seats.confirmed() == 0 || self.status == SlotStatus::Closed {
            return Err(SchedulingError::SlotNotBooked {
                status: self.status,
            });
        }
        self.seats.release_confirmed();
        self.status = SlotStatus::Open;
        Ok(())
    }

    /// コーチ `coach_id` が、時刻 `now` に枠を取り下げる（[`SlotStatus::Open`] → [`SlotStatus::Closed`]。閉じた枠は
    /// 時間を占めないので、同じ時間に新しい枠を公開できる）。
    ///
    /// 取り下げられるのは、自分の・公開中の・有効な予約（未確定か確定）が 1 件もない・まだ始まっていない（`now` が
    /// 開始より前の）枠だけ。違えば順に [`SchedulingError::SlotOfAnotherCoach`]・[`SchedulingError::SlotNotOpen`]
    /// （すでに閉じた枠）・[`SchedulingError::SlotHasActiveBookings`]（予約済みの枠も）・[`SchedulingError::SlotAlreadyStarted`]
    /// で、何も変えない。キャンセルした予約しかない枠は取り下げられる。
    pub fn withdraw(
        &mut self,
        coach_id: AccountId,
        now: SystemTime,
    ) -> Result<(), SchedulingError> {
        if coach_id != self.coach_id {
            return Err(SchedulingError::SlotOfAnotherCoach);
        }
        if self.status == SlotStatus::Closed {
            return Err(SchedulingError::SlotNotOpen {
                status: self.status,
            });
        }
        let active = self.seats.active();
        if active > 0 {
            return Err(SchedulingError::SlotHasActiveBookings { active });
        }
        if now >= self.starts_at {
            return Err(SchedulingError::SlotAlreadyStarted);
        }
        self.status = SlotStatus::Closed;
        Ok(())
    }

    /// 期間が重なるか（コーチ・状態は見ない）。
    pub fn overlaps(&self, other: &Slot) -> bool {
        self.starts_at < other.ends_at && other.starts_at < self.ends_at
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn at(hour: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(hour * 3600)
    }

    fn slot_with_capacity(id: u128, from: u64, to: u64, capacity: i64) -> Slot {
        Slot::publish(
            SlotId::from_u128(id),
            AccountId::from_u128(1),
            Sport::Tennis,
            at(from),
            at(to),
            SlotCapacity::new(capacity).unwrap(),
        )
        .unwrap()
    }

    fn slot(id: u128, from: u64, to: u64) -> Slot {
        slot_with_capacity(id, from, to, 1)
    }

    #[test]
    fn matches_coach_only_the_coach_of_the_slot_or_any_without_a_coach() {
        let mut slot = slot(1, 10, 11);
        assert!(slot.matches_coach(None), "指定がなければどのコーチの枠も");
        assert!(slot.matches_coach(Some(AccountId::from_u128(1))));
        // 別のコーチ・ない ID には当てはまらない
        assert!(!slot.matches_coach(Some(AccountId::from_u128(99))));
        // 閉じた枠でも枠のコーチは変わらない
        slot.withdraw(AccountId::from_u128(1), at(0)).unwrap();
        assert_eq!(slot.status(), SlotStatus::Closed);
        assert!(slot.matches_coach(Some(AccountId::from_u128(1))));
        assert!(!slot.matches_coach(Some(AccountId::from_u128(99))));
    }

    fn account(id: u128, role: crate::identity::Role, sports: &[Sport]) -> Account {
        Account::new(
            AccountId::from_u128(id),
            crate::identity::Email::new(format!("user{id}@example.com")).unwrap(),
            crate::profile::DisplayName::new("たろう").unwrap(),
            role,
            sports.iter().copied(),
            SystemTime::UNIX_EPOCH,
        )
        .unwrap()
    }

    #[test]
    fn matches_coach_sport_by_the_sports_the_coach_offers() {
        use crate::identity::Role;
        // 枠はテニスだが、コーチはテニスとサッカーを提供する
        let slot = slot(1, 10, 11);
        let coach = account(1, Role::Coach, &[Sport::Tennis, Sport::Soccer]);
        let filter = |sport| CoachSportFilter::new(Some(sport));
        assert!(slot.matches_coach_sport(filter(Sport::Tennis), Some(&coach)));
        assert!(
            slot.matches_coach_sport(filter(Sport::Soccer), Some(&coach)),
            "枠のスポーツでなくコーチの提供スポーツで決める"
        );
        assert!(!slot.matches_coach_sport(filter(Sport::Golf), Some(&coach)));
        // アカウントが引けない枠・枠のコーチでないアカウント・コーチでないアカウントは当てはまらない
        assert!(!slot.matches_coach_sport(filter(Sport::Tennis), None));
        let other = account(2, Role::Coach, &[Sport::Tennis]);
        assert!(!slot.matches_coach_sport(filter(Sport::Tennis), Some(&other)));
        let student = account(1, Role::Student, &[Sport::Tennis]);
        assert!(!slot.matches_coach_sport(filter(Sport::Tennis), Some(&student)));
    }

    #[test]
    fn matches_coach_sport_without_a_sport_is_every_slot() {
        let slot = slot(1, 10, 11);
        assert!(slot.matches_coach_sport(CoachSportFilter::default(), None));
        let coach = account(1, crate::identity::Role::Coach, &[Sport::Golf]);
        assert!(slot.matches_coach_sport(CoachSportFilter::default(), Some(&coach)));
    }

    #[test]
    fn published_slot_is_open_and_vacant() {
        let slot = slot(1, 10, 11);
        assert_eq!(slot.status(), SlotStatus::Open);
        assert_eq!(slot.capacity(), SlotCapacity::ONE);
        assert_eq!(slot.remaining_seats(), 1);
        assert_eq!((slot.starts_at(), slot.ends_at()), (at(10), at(11)));

        let group = slot_with_capacity(2, 10, 11, 3);
        assert_eq!(group.capacity().value(), 3);
        assert_eq!(group.remaining_seats(), 3);
    }

    #[test]
    fn slot_must_start_before_it_ends() {
        for (from, to) in [(10, 10), (11, 10)] {
            assert_eq!(
                Slot::publish(
                    SlotId::from_u128(1),
                    AccountId::from_u128(1),
                    Sport::Tennis,
                    at(from),
                    at(to),
                    SlotCapacity::ONE,
                ),
                Err(SchedulingError::SlotEndsBeforeItStarts)
            );
        }
    }

    #[test]
    fn slot_must_start_after_now_to_be_published() {
        let slot = slot(1, 10, 11);
        assert_eq!(slot.ensure_starts_after(at(9)), Ok(()));
        assert_eq!(
            slot.ensure_starts_after(at(10) - Duration::from_nanos(1)),
            Ok(())
        );
        for now in [at(10), at(11), at(100)] {
            assert_eq!(
                slot.ensure_starts_after(now),
                Err(SchedulingError::SlotStartsInThePast)
            );
        }
    }

    /// 366 日（1 年のうるう日を含む長さ）の時間数。
    const YEAR_HOURS: u64 = 366 * 24;

    #[test]
    fn slot_must_start_within_366_days_of_now_to_be_published() {
        // 開始 = now + 366 日ちょうどは公開できる。1 ナノ秒でも先なら先すぎる
        let now = at(10);
        let slot = slot(1, 10 + YEAR_HOURS, 11 + YEAR_HOURS);
        assert_eq!(slot.ensure_starts_within(now), Ok(()));
        assert_eq!(
            slot.ensure_starts_within(now - Duration::from_nanos(1)),
            Err(SchedulingError::SlotStartsTooFarAhead)
        );
        // 近い開始と、何年も先の開始（年の打ち間違い）
        assert_eq!(slot_ok_within(10 + 1, now), Ok(()));
        assert_eq!(
            slot_ok_within(10 + 24 * 365 * 5, now),
            Err(SchedulingError::SlotStartsTooFarAhead)
        );
    }

    fn slot_ok_within(from: u64, now: SystemTime) -> Result<(), SchedulingError> {
        slot(1, from, from + 1).ensure_starts_within(now)
    }

    #[test]
    fn booking_fills_only_an_open_slot() {
        let mut slot = slot(1, 10, 11);
        slot.hold().unwrap();
        slot.book().unwrap();
        assert_eq!(slot.status(), SlotStatus::Booked);
        assert_eq!(
            slot.book(),
            Err(SchedulingError::SlotNotOpen {
                status: SlotStatus::Booked
            })
        );
        assert_eq!(slot.status(), SlotStatus::Booked);
        assert_eq!(slot.seats().confirmed(), 1);
    }

    #[test]
    fn releasing_reopens_only_a_slot_with_a_confirmed_booking() {
        let mut slot = slot(1, 10, 11);
        assert_eq!(
            slot.release(),
            Err(SchedulingError::SlotNotBooked {
                status: SlotStatus::Open
            })
        );
        slot.hold().unwrap();
        slot.book().unwrap();
        slot.release().unwrap();
        assert_eq!(slot.status(), SlotStatus::Open);
        assert_eq!(slot.remaining_seats(), 1);
    }

    #[test]
    fn holds_seats_up_to_the_capacity_and_rejects_when_full() {
        let mut slot = slot_with_capacity(1, 10, 11, 3);
        for remaining in [2, 1, 0] {
            slot.hold().unwrap();
            assert_eq!(slot.remaining_seats(), remaining);
        }
        // 未確定の予約で席が埋まっても、確定するまでは公開中
        assert_eq!(slot.status(), SlotStatus::Open);
        let before = slot.clone();
        assert_eq!(slot.hold(), Err(SchedulingError::SlotAlreadyBooked));
        assert_eq!(slot, before);
    }

    #[test]
    fn slot_is_booked_when_confirmed_bookings_reach_the_capacity() {
        let mut slot = slot_with_capacity(1, 10, 11, 3);
        for _ in 0..3 {
            slot.hold().unwrap();
        }
        slot.book().unwrap();
        slot.book().unwrap();
        assert_eq!(slot.status(), SlotStatus::Open, "確定 2 / 定員 3");
        slot.book().unwrap();
        assert_eq!(slot.status(), SlotStatus::Booked);
        assert_eq!(slot.seats().confirmed(), 3);
    }

    #[test]
    fn cancelling_frees_a_seat_and_reopens_the_slot() {
        let mut slot = slot_with_capacity(1, 10, 11, 2);
        slot.hold().unwrap();
        slot.hold().unwrap();
        slot.book().unwrap();
        slot.book().unwrap();
        assert_eq!(slot.status(), SlotStatus::Booked);

        slot.release().unwrap();
        assert_eq!(slot.status(), SlotStatus::Open);
        assert_eq!(slot.remaining_seats(), 1);
        // 空いた席はまた予約できる
        slot.hold().unwrap();
        assert_eq!(slot.remaining_seats(), 0);
        // 未確定の予約のキャンセルでも席が空く（状態は変えない）
        slot.release_hold();
        assert_eq!(slot.remaining_seats(), 1);
        assert_eq!(slot.status(), SlotStatus::Open);
    }

    #[test]
    fn closed_slot_takes_no_bookings_and_cannot_be_released() {
        let mut closed = Slot::restore(
            SlotId::from_u128(1),
            AccountId::from_u128(1),
            Sport::Tennis,
            at(10),
            at(11),
            SlotStatus::Closed,
            SlotSeats::restore(SlotCapacity::ONE, 0, 1).unwrap(),
        )
        .unwrap();
        let before = closed.clone();
        assert_eq!(
            closed.hold(),
            Err(SchedulingError::SlotNotOpen {
                status: SlotStatus::Closed
            })
        );
        assert_eq!(
            closed.release(),
            Err(SchedulingError::SlotNotBooked {
                status: SlotStatus::Closed
            })
        );
        assert_eq!(closed, before);
    }

    #[test]
    fn restored_status_must_match_the_seats() {
        let restore = |status, pending, confirmed| {
            Slot::restore(
                SlotId::from_u128(1),
                AccountId::from_u128(1),
                Sport::Tennis,
                at(10),
                at(11),
                status,
                SlotSeats::restore(SlotCapacity::new(2).unwrap(), pending, confirmed).unwrap(),
            )
        };
        for (status, pending, confirmed) in [
            (SlotStatus::Open, 0, 0),
            (SlotStatus::Open, 2, 0),
            (SlotStatus::Open, 1, 1),
            (SlotStatus::Booked, 0, 2),
            (SlotStatus::Closed, 0, 0),
            (SlotStatus::Closed, 0, 2),
        ] {
            let slot = restore(status, pending, confirmed).unwrap();
            assert_eq!(slot.status(), status);
        }
        for (status, pending, confirmed) in [
            (SlotStatus::Open, 0, 2),
            (SlotStatus::Booked, 0, 0),
            (SlotStatus::Booked, 1, 1),
        ] {
            assert_eq!(
                restore(status, pending, confirmed),
                Err(SchedulingError::SlotStatusMismatchesSeats { status }),
                "{status:?} {pending}/{confirmed}"
            );
        }
    }

    #[test]
    fn coach_withdraws_an_open_slot_without_bookings_before_it_starts() {
        let mut open = slot_with_capacity(1, 10, 11, 3);
        open.withdraw(AccountId::from_u128(1), at(9)).unwrap();
        assert_eq!(open.status(), SlotStatus::Closed);
        assert_eq!(open.remaining_seats(), 3);
        assert!(!open.status().occupies_time());

        // 開始の直前（1 ナノ秒前）まで取り下げられる
        let mut just_before = slot(2, 10, 11);
        just_before
            .withdraw(AccountId::from_u128(1), at(10) - Duration::from_nanos(1))
            .unwrap();
        assert_eq!(just_before.status(), SlotStatus::Closed);
    }

    #[test]
    fn slot_whose_bookings_were_all_cancelled_can_be_withdrawn() {
        let mut slot = slot_with_capacity(1, 10, 11, 2);
        slot.hold().unwrap();
        slot.hold().unwrap();
        slot.book().unwrap();
        slot.release_hold();
        slot.release().unwrap();
        slot.withdraw(AccountId::from_u128(1), at(9)).unwrap();
        assert_eq!(slot.status(), SlotStatus::Closed);
    }

    #[test]
    fn slot_cannot_be_withdrawn_by_another_coach_with_bookings_once_started_or_closed() {
        let closed = Slot::restore(
            SlotId::from_u128(1),
            AccountId::from_u128(1),
            Sport::Tennis,
            at(10),
            at(11),
            SlotStatus::Closed,
            SlotSeats::vacant(SlotCapacity::ONE),
        )
        .unwrap();
        let mut pending = slot_with_capacity(1, 10, 11, 2);
        pending.hold().unwrap();
        let mut booked = slot(1, 10, 11);
        booked.hold().unwrap();
        booked.book().unwrap();
        for (mut slot, coach, now, expected) in [
            (
                slot(1, 10, 11),
                2,
                at(9),
                SchedulingError::SlotOfAnotherCoach,
            ),
            (
                closed,
                1,
                at(9),
                SchedulingError::SlotNotOpen {
                    status: SlotStatus::Closed,
                },
            ),
            (
                pending,
                1,
                at(9),
                SchedulingError::SlotHasActiveBookings { active: 1 },
            ),
            (
                booked,
                1,
                at(9),
                SchedulingError::SlotHasActiveBookings { active: 1 },
            ),
            // 開始ちょうどと、終わった枠
            (
                slot(1, 10, 11),
                1,
                at(10),
                SchedulingError::SlotAlreadyStarted,
            ),
            (
                slot(1, 10, 11),
                1,
                at(12),
                SchedulingError::SlotAlreadyStarted,
            ),
        ] {
            let before = slot.clone();
            assert_eq!(
                slot.withdraw(AccountId::from_u128(coach), now),
                Err(expected.clone()),
                "{expected:?}"
            );
            assert_eq!(slot, before);
        }
    }

    fn menu(coach: u128, sport: Sport, format: LessonFormat, is_published: bool) -> LessonMenu {
        LessonMenu::restore(
            LessonMenuId::from_u128(50),
            AccountId::from_u128(coach),
            crate::catalog::LessonMenuContent {
                sport,
                format,
                name: crate::catalog::LessonMenuName::new("フォア改善").unwrap(),
                description: crate::catalog::LessonMenuDescription::default(),
            },
            is_published,
            SystemTime::UNIX_EPOCH,
        )
    }

    fn live(minutes: i64) -> LessonFormat {
        LessonFormat::Live(crate::catalog::LessonDuration::from_minutes(minutes).unwrap())
    }

    #[test]
    fn published_slot_has_no_lesson_menu() {
        assert_eq!(slot(1, 10, 11).lesson_menu_id(), None);
    }

    #[test]
    fn slot_is_bound_to_a_published_live_menu_of_its_coach_sport_and_length() {
        let bound = slot(1, 10, 11)
            .with_lesson_menu(&menu(1, Sport::Tennis, live(60), true))
            .unwrap();
        assert_eq!(bound.lesson_menu_id(), Some(LessonMenuId::from_u128(50)));
        assert_eq!(bound.status(), SlotStatus::Open);
        assert_eq!(bound.remaining_seats(), 1);

        // 90 分の枠と 90 分のメニュー
        let ninety = Slot::publish(
            SlotId::from_u128(2),
            AccountId::from_u128(1),
            Sport::Tennis,
            at(10),
            at(10) + Duration::from_secs(90 * 60),
            SlotCapacity::ONE,
        )
        .unwrap()
        .with_lesson_menu(&menu(1, Sport::Tennis, live(90), true))
        .unwrap();
        assert_eq!(ninety.lesson_menu_id(), Some(LessonMenuId::from_u128(50)));
    }

    #[test]
    fn menu_that_does_not_fit_the_slot_is_rejected() {
        for (menu, expected) in [
            (
                menu(2, Sport::Tennis, live(60), true),
                SchedulingError::LessonMenuOfAnotherCoach,
            ),
            (
                menu(1, Sport::Tennis, live(60), false),
                SchedulingError::LessonMenuNotPublished,
            ),
            (
                menu(1, Sport::Tennis, LessonFormat::Async, true),
                SchedulingError::LessonMenuNotLive,
            ),
            (
                menu(1, Sport::Swimming, live(60), true),
                SchedulingError::LessonMenuSportMismatch {
                    menu: Sport::Swimming,
                    slot: Sport::Tennis,
                },
            ),
            (
                menu(1, Sport::Tennis, live(45), true),
                SchedulingError::SlotLengthMismatchesLessonMenu { minutes: 45 },
            ),
            (
                menu(1, Sport::Tennis, live(120), true),
                SchedulingError::SlotLengthMismatchesLessonMenu { minutes: 120 },
            ),
        ] {
            assert_eq!(slot(1, 10, 11).with_lesson_menu(&menu), Err(expected));
        }
    }

    #[test]
    fn matches_lesson_menu_only_the_bound_menu_or_any_without_a_menu() {
        let menu = LessonMenuId::from_u128(9);
        let bound = slot(1, 10, 11).with_restored_lesson_menu(Some(menu));
        let unbound = slot(1, 10, 11);
        assert!(bound.matches_lesson_menu(None), "指定がなければどの枠も");
        assert!(unbound.matches_lesson_menu(None), "メニューのない枠も");
        assert!(bound.matches_lesson_menu(Some(menu)));
        assert!(
            !bound.matches_lesson_menu(Some(LessonMenuId::from_u128(10))),
            "別のメニュー（ないメニューの ID）は当てはまらない"
        );
        assert!(
            !unbound.matches_lesson_menu(Some(menu)),
            "メニューのない枠は指定があれば当てはまらない"
        );
    }

    #[test]
    fn restored_lesson_menu_is_kept() {
        let restored = slot(1, 10, 11).with_restored_lesson_menu(Some(LessonMenuId::from_u128(9)));
        assert_eq!(restored.lesson_menu_id(), Some(LessonMenuId::from_u128(9)));
        assert_eq!(
            restored.with_restored_lesson_menu(None).lesson_menu_id(),
            None
        );
    }

    #[test]
    fn overlap_is_half_open() {
        let base = slot(1, 10, 12);
        assert!(base.overlaps(&slot(2, 11, 13)));
        assert!(base.overlaps(&slot(2, 9, 11)));
        assert!(base.overlaps(&slot(2, 10, 12)));
        assert!(base.overlaps(&slot(2, 10, 11)));
        assert!(base.overlaps(&slot(2, 9, 13)));
        // 終了と開始が同じ時刻なら重ならない
        assert!(!base.overlaps(&slot(2, 12, 13)));
        assert!(!base.overlaps(&slot(2, 8, 10)));
    }
}
