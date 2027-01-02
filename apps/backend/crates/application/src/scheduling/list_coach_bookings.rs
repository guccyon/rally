use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
    time::SystemTime,
};

use domain::{
    identity::AccountId,
    live_lesson::{LiveLessonSession, SessionStatus},
    scheduling::{
        Booking, BookingId, BookingPractice, BookingStatus, PreviousPracticeLessons, Slot,
    },
};
use time::Date;

use super::{
    BookingLatenessRepository, BookingLessonGoalRepository, BookingPracticeRepository,
    BookingRepository, CoachBookingList, ListBookingsError, NoBookingLatenesses,
    NoBookingLessonGoals, NoBookingPractices, StudentDisplayNameLookup, calendar_day,
};
use crate::{Unavailable, clock::Clock, live_lesson::LiveLessonSessionRepository};

/// 一覧の練習（予約ごとの練習と、次の回ごとの前回の練習）。
type PracticesOfList = (
    BTreeMap<BookingId, BookingPractice>,
    BTreeMap<BookingId, (BookingId, BookingPractice)>,
);

/// コーチの自分の予約の一覧のユースケース（admin-web の `listMyCoachBookings`。コーチだけが呼ぶ）。
///
/// コーチ `coach_id` のスロットへの予約を、キャンセル済みも含めて予約されたスロットと一緒に読み、スロットの開始時刻の
/// 古い順に並べる（同じ開始時刻は予約の作成の新しい順、それも同じなら予約 ID の順）。日付の `from`・`to` をどちらも
/// 省けば期間で絞らない。どちらかがあれば、本部が見る予約の一覧（[`super::ListBookings`]）と同じ規則（[`calendar_day::period`]）で
/// 期間にし、スロットの開始がその期間に入る予約だけに絞る。一覧に出る生徒の表示名は profile に問い合わせて
/// （[`StudentDisplayNameLookup`]）添える。予約が結び付いた通話中のセッションを live-lesson の保存先から読んで添える
/// （[`LiveLessonSessionRepository::find_by_booking`]。グループレッスンでは結び付いた予約のどれからでも引ける）。
/// セッションを読むのは、確定済みで枠の開始時刻を過ぎた予約だけ（セッションは確定した予約の枠の開始からしか始められない）。
/// 終了したセッション（本部が終わらせたものを含む）は添えない。予約の「やりたいこと」は [`BookingLessonGoalRepository`] から
/// 予約の ID をまとめて 1 回だけ引いて添える（キャンセル済みの予約の分は添えない）。保存先は [`Self::with_lesson_goals`] で
/// 差し替えるまで [`NoBookingLessonGoals`]（何も持たない）。読むだけで何も変えない。
pub struct ListCoachBookings<
    B,
    L,
    D,
    C,
    G = NoBookingLessonGoals,
    P = NoBookingPractices,
    N = NoBookingLatenesses,
> {
    bookings: B,
    sessions: L,
    students: D,
    clock: C,
    lesson_goals: G,
    practices: P,
    latenesses: N,
}

/// コーチの自分の予約の一覧の条件。どれも省ける。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListCoachBookingsQuery {
    /// 期間の始まりの日付（日本時間。含む）
    pub from: Option<Date>,
    /// 期間の終わりの日付（日本時間。含む）
    pub to: Option<Date>,
}

impl<B, L, D, C> ListCoachBookings<B, L, D, C>
where
    B: BookingRepository,
    L: LiveLessonSessionRepository,
    D: StudentDisplayNameLookup,
    C: Clock,
{
    pub fn new(bookings: B, sessions: L, students: D, clock: C) -> Self {
        Self {
            bookings,
            sessions,
            students,
            clock,
            lesson_goals: NoBookingLessonGoals,
            practices: NoBookingPractices,
            latenesses: NoBookingLatenesses,
        }
    }
}

impl<B, L, D, C, G, P, N> ListCoachBookings<B, L, D, C, G, P, N> {
    /// 「やりたいこと」の保存先を `lesson_goals` に差し替える。
    pub fn with_lesson_goals<G2>(
        self,
        lesson_goals: G2,
    ) -> ListCoachBookings<B, L, D, C, G2, P, N> {
        ListCoachBookings {
            bookings: self.bookings,
            sessions: self.sessions,
            students: self.students,
            clock: self.clock,
            lesson_goals,
            practices: self.practices,
            latenesses: self.latenesses,
        }
    }

    /// 「次までの練習」の保存先を `practices` に差し替える。
    pub fn with_practices<P2>(self, practices: P2) -> ListCoachBookings<B, L, D, C, G, P2, N> {
        ListCoachBookings {
            bookings: self.bookings,
            sessions: self.sessions,
            students: self.students,
            clock: self.clock,
            lesson_goals: self.lesson_goals,
            practices,
            latenesses: self.latenesses,
        }
    }

    /// 「遅れの知らせ」の保存先を `latenesses` に差し替える。
    pub fn with_latenesses<N2>(self, latenesses: N2) -> ListCoachBookings<B, L, D, C, G, P, N2> {
        ListCoachBookings {
            bookings: self.bookings,
            sessions: self.sessions,
            students: self.students,
            clock: self.clock,
            lesson_goals: self.lesson_goals,
            practices: self.practices,
            latenesses,
        }
    }
}

impl<B, L, D, C, G, P, N> ListCoachBookings<B, L, D, C, G, P, N>
where
    B: BookingRepository,
    L: LiveLessonSessionRepository,
    D: StudentDisplayNameLookup,
    C: Clock,
    G: BookingLessonGoalRepository,
    P: BookingPracticeRepository,
    N: BookingLatenessRepository,
{
    pub async fn execute(
        &self,
        coach_id: AccountId,
        query: ListCoachBookingsQuery,
    ) -> Result<CoachBookingList, ListBookingsError> {
        let now = self.clock.now();
        let dates = if query.from.is_none() && query.to.is_none() {
            None
        } else {
            Some(calendar_day::period(query.from, query.to, now)?)
        };
        // 前回の回は期間の外にありうるので、期間で絞っても全予約を読んで「前回の回」を選ぶ（items の絞り方は変えない）
        let all = self.bookings.bookings_of_coach(coach_id).await?;
        let mut items = match dates {
            None => all.clone(),
            Some((_, _, period)) => all
                .iter()
                .filter(|(_, slot)| period.includes(slot.starts_at()))
                .cloned()
                .collect(),
        };
        items.sort_by_key(|(booking, slot)| {
            (
                slot.starts_at(),
                Reverse(booking.created_at()),
                booking.id(),
            )
        });
        let student_ids: BTreeSet<AccountId> = items
            .iter()
            .map(|(booking, _)| booking.student_id())
            .collect();
        let students = if student_ids.is_empty() {
            Default::default()
        } else {
            self.students
                .find_student_display_names(&student_ids)
                .await?
        };
        let sessions = self.sessions_in_progress(&items, now).await?;
        let lesson_goal_ids: BTreeSet<BookingId> = items
            .iter()
            .filter(|(booking, _)| booking.status() != BookingStatus::Cancelled)
            .map(|(booking, _)| booking.id())
            .collect();
        let lesson_goals = if lesson_goal_ids.is_empty() {
            BTreeMap::new()
        } else {
            self.lesson_goals.find_many(&lesson_goal_ids).await?
        };
        let (practices, previous_practices) = self.practices_of(&items, &all, now).await?;
        // 前回の回は期間の外にありうるので、開始時刻は全予約から引く
        let previous_practice_starts_at = previous_practices
            .values()
            .filter_map(|(previous, _)| {
                all.iter()
                    .find(|(booking, _)| booking.id() == *previous)
                    .map(|(booking, _)| (*previous, booking.starts_at()))
            })
            .collect();
        let practice_editable_from = items
            .iter()
            .filter_map(|(booking, _)| {
                BookingPractice::editable_from(booking).map(|from| (booking.id(), from))
            })
            .collect();
        let lateness_ids: BTreeSet<BookingId> = items
            .iter()
            .filter(|(booking, _)| booking.status() != BookingStatus::Cancelled)
            .map(|(booking, _)| booking.id())
            .collect();
        let latenesses = if lateness_ids.is_empty() {
            BTreeMap::new()
        } else {
            self.latenesses.find_many(&lateness_ids).await?
        };
        Ok(CoachBookingList {
            from: dates.map(|(from, _, _)| from),
            to: dates.map(|(_, to, _)| to),
            items,
            students,
            sessions,
            lesson_goals,
            practices,
            practice_editable_from,
            previous_practices,
            previous_practice_starts_at,
            latenesses,
        })
    }

    /// 練習を 1 回の読みで引く。読む予約は、`items` のキャンセル済みでない予約と、`items` に入った次の回の前回の回。
    async fn practices_of(
        &self,
        items: &[(Booking, Slot)],
        all: &[(Booking, Slot)],
        now: SystemTime,
    ) -> Result<PracticesOfList, Unavailable> {
        let bookings: Vec<Booking> = all.iter().map(|(booking, _)| booking.clone()).collect();
        let listed: BTreeSet<BookingId> = items.iter().map(|(booking, _)| booking.id()).collect();
        let picked: BTreeMap<BookingId, BookingId> = PreviousPracticeLessons::pick(&bookings, now)
            .into_iter()
            .filter(|(next, _)| listed.contains(next))
            .collect();
        let own: BTreeSet<BookingId> = items
            .iter()
            .filter(|(booking, _)| booking.status() != BookingStatus::Cancelled)
            .map(|(booking, _)| booking.id())
            .collect();
        let ids: BTreeSet<BookingId> = own
            .iter()
            .copied()
            .chain(picked.values().copied())
            .collect();
        if ids.is_empty() {
            return Ok(Default::default());
        }
        let found = self.practices.find_many(&ids).await?;
        let practices = found
            .iter()
            .filter(|(id, _)| own.contains(id))
            .map(|(id, practice)| (*id, practice.clone()))
            .collect();
        let previous_practices = picked
            .into_iter()
            .filter_map(|(next, previous)| {
                found
                    .get(&previous)
                    .map(|practice| (next, (previous, practice.clone())))
            })
            .collect();
        Ok((practices, previous_practices))
    }

    /// `items` の予約のうち、確定済みで枠の開始時刻（`now` まで）を過ぎた予約が結び付いた通話中のセッション（予約 ID
    /// ごと）。グループレッスンのセッションは 1 回読めば、結び付いた予約のうち一覧のものすべてに入れる（読み直さない）。
    async fn sessions_in_progress(
        &self,
        items: &[(Booking, Slot)],
        now: SystemTime,
    ) -> Result<BTreeMap<BookingId, LiveLessonSession>, Unavailable> {
        let started: BTreeSet<BookingId> = items
            .iter()
            .filter(|(booking, slot)| {
                booking.status() == BookingStatus::Confirmed && slot.starts_at() <= now
            })
            .map(|(booking, _)| booking.id())
            .collect();
        let mut asked = BTreeSet::new();
        let mut sessions = BTreeMap::new();
        for booking_id in &started {
            if !asked.insert(*booking_id) {
                continue;
            }
            let Some(session) = self.sessions.find_by_booking(*booking_id).await? else {
                continue;
            };
            let linked: Vec<BookingId> = session
                .bookings()
                .iter()
                .map(|linked| linked.booking_id())
                .chain([*booking_id])
                .filter(|linked| started.contains(linked))
                .collect();
            asked.extend(linked.iter().copied());
            if session.status() != SessionStatus::InProgress {
                continue;
            }
            for linked in linked {
                sessions.insert(linked, session.clone());
            }
        }
        Ok(sessions)
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeMap,
        sync::{Arc, Mutex},
        time::{Duration, SystemTime},
    };

    use domain::{
        catalog::Sport,
        live_lesson::{SessionBooking, SessionId},
        profile::DisplayName,
        scheduling::{
            BookingLateness, BookingLatenessError, BookingLessonGoal, BookingLessonGoalBody,
            BookingLessonGoalError, BookingPractice, BookingPracticeBody, BookingPracticeError,
            LatenessMinutes, SchedulingError, SlotCapacity, SlotId, SlotSeats, SlotStatus,
        },
    };
    use time::Month;

    use super::*;
    use crate::{
        Unavailable,
        in_memory::{
            FixedClock, InMemoryBookingRepository, InMemoryLiveLessonSessionRepository,
            InMemorySlotRepository,
        },
        scheduling::{
            BookingLatenessRepository, BookingLessonGoalRepository, BookingPracticeRepository,
            BookingRepository, ChangeBookingLatenessError, MarkBookingPracticeError,
            SaveBookingLessonGoalError, SaveBookingPracticeError,
        },
    };

    const STUDENT: AccountId = AccountId::from_u128(1);
    const OTHER_STUDENT: AccountId = AccountId::from_u128(2);
    const COACH: AccountId = AccountId::from_u128(7);
    const OTHER_COACH: AccountId = AccountId::from_u128(8);

    fn at(hour: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(hour * 3600)
    }

    fn date(day: u8) -> Date {
        Date::from_calendar_date(2026, Month::November, day).unwrap()
    }

    /// 2026 年 11 月 `day` 日の日本時間 0 時から `hour` 時間後（の UNIX 紀元からの時間数）
    fn hour_of(day: u8, hour: u64) -> u64 {
        calendar_day::start(date(day))
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs()
            / 3600
            + hour
    }

    /// 今は 2026 年 11 月 2 日の日本時間 12 時
    fn clock() -> FixedClock {
        FixedClock(at(hour_of(2, 12)))
    }

    fn slot(id: u128, coach: AccountId, hour: u64) -> Slot {
        Slot::restore(
            SlotId::from_u128(id),
            coach,
            Sport::Tennis,
            at(hour),
            at(hour + 1),
            SlotStatus::Open,
            domain::scheduling::SlotSeats::default(),
        )
        .unwrap()
    }

    fn name() -> DisplayName {
        DisplayName::new("あおき").unwrap()
    }

    /// `STUDENT` の表示名だけを知っていて（`OTHER_STUDENT` は引けない）、問い合わせた ID を記録する。
    #[derive(Clone, Default)]
    struct RecordingLookup {
        asked: Arc<Mutex<Vec<BTreeSet<AccountId>>>>,
    }

    impl StudentDisplayNameLookup for RecordingLookup {
        async fn find_student_display_names(
            &self,
            student_ids: &BTreeSet<AccountId>,
        ) -> Result<BTreeMap<AccountId, DisplayName>, Unavailable> {
            self.asked.lock().unwrap().push(student_ids.clone());
            Ok(student_ids
                .iter()
                .filter(|id| **id == STUDENT)
                .map(|id| (*id, name()))
                .collect())
        }
    }

    async fn book(
        bookings: &InMemoryBookingRepository,
        student: AccountId,
        slot: u128,
        created_hour: u64,
    ) -> Booking {
        bookings
            .reserve(SlotId::from_u128(slot), student, |slot, existing| {
                Booking::reserve(
                    bookings.next_id(),
                    student,
                    false,
                    slot,
                    existing,
                    at(created_hour),
                )
            })
            .await
            .unwrap()
    }

    fn ids(list: &CoachBookingList) -> Vec<(u128, BookingStatus)> {
        list.items
            .iter()
            .map(|(booking, slot)| (slot.id().as_u128(), booking.status()))
            .collect()
    }

    #[tokio::test]
    async fn lists_bookings_of_own_slots_including_cancelled_ones_oldest_slot_first() {
        let slots = InMemorySlotRepository::with_slots([
            slot(1, COACH, 40),
            slot(2, COACH, 20),
            slot(3, COACH, 30),
            slot(4, OTHER_COACH, 10),
        ]);
        let bookings = InMemoryBookingRepository::new(slots);
        book(&bookings, STUDENT, 1, 0).await;
        let cancelled = book(&bookings, OTHER_STUDENT, 3, 1).await;
        bookings
            .update(cancelled.id(), |booking, slot| {
                booking
                    .cancel(OTHER_STUDENT, slot, at(2), true, None)
                    .map(|_| ())
            })
            .await
            .unwrap();
        // キャンセルされた枠を取り直した予約は、キャンセル済みより前に出る
        book(&bookings, STUDENT, 3, 3).await;
        book(&bookings, OTHER_STUDENT, 2, 4).await;
        // 別のコーチの枠への予約は出ない
        book(&bookings, STUDENT, 4, 5).await;

        let lookup = RecordingLookup::default();
        let list = ListCoachBookings::new(
            bookings,
            InMemoryLiveLessonSessionRepository::default(),
            lookup.clone(),
            clock(),
        )
        .execute(COACH, ListCoachBookingsQuery::default())
        .await
        .unwrap();
        assert_eq!(
            ids(&list),
            [
                (2, BookingStatus::Pending),
                (3, BookingStatus::Pending),
                (3, BookingStatus::Cancelled),
                (1, BookingStatus::Pending),
            ]
        );
        assert!(
            list.items
                .iter()
                .all(|(booking, slot)| booking.coach_id() == COACH
                    && slot.coach_id() == COACH
                    && booking.slot_id() == slot.id())
        );
        assert_eq!(
            list.students,
            BTreeMap::from([(STUDENT, name())]),
            "表示名が引けない生徒（OTHER_STUDENT）は含まない"
        );
        assert_eq!(
            *lookup.asked.lock().unwrap(),
            [BTreeSet::from([STUDENT, OTHER_STUDENT])],
            "一覧の生徒を重ねずに 1 回で問い合わせる"
        );
    }

    #[tokio::test]
    async fn coach_without_bookings_gets_an_empty_list_without_asking_for_display_names() {
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([
            slot(1, COACH, 10),
            slot(2, OTHER_COACH, 10),
        ]));
        book(&bookings, STUDENT, 2, 0).await;
        let lookup = RecordingLookup::default();
        let list = ListCoachBookings::new(
            bookings,
            InMemoryLiveLessonSessionRepository::default(),
            lookup.clone(),
            clock(),
        )
        .execute(COACH, ListCoachBookingsQuery::default())
        .await
        .unwrap();
        assert!(list.items.is_empty());
        assert!(list.students.is_empty());
        assert!(lookup.asked.lock().unwrap().is_empty());
    }

    /// `COACH` の枠を 11 月 1 日 23 時・2 日 0 時・8 日 23 時・9 日 0 時・20 日 10 時（日本時間）に置き、どれも予約する。
    /// 別のコーチの 3 日の枠への予約も 1 件ある。
    async fn bookings_around_next_week() -> InMemoryBookingRepository {
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([
            slot(1, COACH, hour_of(1, 23)),
            slot(2, COACH, hour_of(2, 0)),
            slot(3, COACH, hour_of(8, 23)),
            slot(4, COACH, hour_of(9, 0)),
            slot(5, COACH, hour_of(20, 10)),
            slot(6, OTHER_COACH, hour_of(3, 10)),
        ]));
        for id in 1..=6 {
            book(&bookings, STUDENT, id, 0).await;
        }
        bookings
    }

    async fn slot_ids(query: ListCoachBookingsQuery) -> Result<Vec<u128>, ListBookingsError> {
        let list = ListCoachBookings::new(
            bookings_around_next_week().await,
            InMemoryLiveLessonSessionRepository::default(),
            RecordingLookup::default(),
            clock(),
        )
        .execute(COACH, query)
        .await?;
        Ok(list
            .items
            .iter()
            .map(|(_, slot)| slot.id().as_u128())
            .collect())
    }

    #[tokio::test]
    async fn without_dates_lists_every_booking_as_before() {
        let list = ListCoachBookings::new(
            bookings_around_next_week().await,
            InMemoryLiveLessonSessionRepository::default(),
            RecordingLookup::default(),
            clock(),
        )
        .execute(COACH, ListCoachBookingsQuery::default())
        .await
        .unwrap();
        assert_eq!(
            list.items
                .iter()
                .map(|(_, slot)| slot.id().as_u128())
                .collect::<Vec<_>>(),
            [1, 2, 3, 4, 5]
        );
        assert_eq!((list.from, list.to), (None, None), "期間で絞らない");
    }

    #[tokio::test]
    async fn dates_narrow_to_bookings_whose_slot_starts_within_them_in_japan_time() {
        // 1 日 23 時と 9 日 0 時（日本時間）の枠は入らない。別のコーチの枠も出ない
        assert_eq!(slot_ids(query_from_to(2, 8)).await.unwrap(), [2, 3]);
        let list = ListCoachBookings::new(
            bookings_around_next_week().await,
            InMemoryLiveLessonSessionRepository::default(),
            RecordingLookup::default(),
            clock(),
        )
        .execute(COACH, query_from_to(2, 8))
        .await
        .unwrap();
        assert_eq!((list.from, list.to), (Some(date(2)), Some(date(8))));
    }

    fn query_from_to(from: u8, to: u8) -> ListCoachBookingsQuery {
        ListCoachBookingsQuery {
            from: Some(date(from)),
            to: Some(date(to)),
        }
    }

    #[tokio::test]
    async fn omitted_from_or_to_follow_the_same_rule_as_list_bookings() {
        // to だけなら from は今日（2 日）
        let to_only = ListCoachBookingsQuery {
            from: None,
            to: Some(date(9)),
        };
        assert_eq!(slot_ids(to_only).await.unwrap(), [2, 3, 4]);
        // from だけなら to は from から 7 日目（9 日から 15 日）
        let from_only = ListCoachBookingsQuery {
            from: Some(date(9)),
            to: None,
        };
        let list = ListCoachBookings::new(
            bookings_around_next_week().await,
            InMemoryLiveLessonSessionRepository::default(),
            RecordingLookup::default(),
            clock(),
        )
        .execute(COACH, from_only)
        .await
        .unwrap();
        assert_eq!((list.from, list.to), (Some(date(9)), Some(date(15))));
        assert_eq!(
            list.items
                .iter()
                .map(|(_, slot)| slot.id().as_u128())
                .collect::<Vec<_>>(),
            [4]
        );
    }

    #[tokio::test]
    async fn rejects_dates_that_break_the_period_rule() {
        assert!(matches!(
            slot_ids(query_from_to(8, 2)).await,
            Err(ListBookingsError::Invalid(
                SchedulingError::BookingPeriodEndsBeforeItStarts
            ))
        ));
        assert!(matches!(
            slot_ids(ListCoachBookingsQuery {
                from: None,
                to: Some(date(1)),
            })
            .await,
            Err(ListBookingsError::Invalid(
                SchedulingError::BookingPeriodEndsBeforeItStarts
            ))
        ));
        let too_long = ListCoachBookingsQuery {
            from: Some(date(1)),
            to: Some(Date::from_calendar_date(2026, Month::December, 2).unwrap()),
        };
        assert!(matches!(
            slot_ids(too_long).await,
            Err(ListBookingsError::Invalid(
                SchedulingError::BookingPeriodTooLong { max_days: 31 }
            ))
        ));
    }

    const THIRD_STUDENT: AccountId = AccountId::from_u128(3);
    const HEADQUARTERS: AccountId = AccountId::from_u128(9);

    /// 定員 `capacity` の `COACH` の枠 `id`（`hour` 時に始まる）
    fn group_slot(id: u128, hour: u64, capacity: i64) -> Slot {
        Slot::restore(
            SlotId::from_u128(id),
            COACH,
            Sport::Tennis,
            at(hour),
            at(hour + 1),
            SlotStatus::Open,
            SlotSeats::vacant(SlotCapacity::new(capacity).unwrap()),
        )
        .unwrap()
    }

    async fn confirmed(
        bookings: &InMemoryBookingRepository,
        student: AccountId,
        slot: u128,
    ) -> Booking {
        let booking = book(bookings, student, slot, 0).await;
        bookings
            .update(booking.id(), |booking, slot| {
                booking.confirm(student, slot, at(1))
            })
            .await
            .unwrap()
    }

    /// `first` で開始し、`others` も結び付いた、`hour` 時に始まった通話中のセッション `id`
    fn session(id: u128, first: &Booking, others: &[&Booking], hour: u64) -> LiveLessonSession {
        LiveLessonSession::restore(
            SessionId::from_u128(id),
            first.id(),
            first.student_id(),
            COACH,
            others
                .iter()
                .map(|other| SessionBooking::new(other.id(), other.student_id()))
                .collect(),
            at(hour),
            None,
        )
        .unwrap()
    }

    /// 問い合わせた予約を記録する、セッションの保存先
    #[derive(Clone)]
    struct RecordingSessions {
        inner: InMemoryLiveLessonSessionRepository,
        asked: Arc<Mutex<Vec<BookingId>>>,
    }

    impl RecordingSessions {
        fn with_sessions(sessions: impl IntoIterator<Item = LiveLessonSession>) -> Self {
            Self {
                inner: InMemoryLiveLessonSessionRepository::with_sessions(sessions),
                asked: Arc::default(),
            }
        }
    }

    impl LiveLessonSessionRepository for RecordingSessions {
        fn next_id(&self) -> SessionId {
            self.inner.next_id()
        }

        async fn find(
            &self,
            session_id: SessionId,
        ) -> Result<Option<LiveLessonSession>, Unavailable> {
            self.inner.find(session_id).await
        }

        async fn find_by_booking(
            &self,
            booking_id: BookingId,
        ) -> Result<Option<LiveLessonSession>, Unavailable> {
            self.asked.lock().unwrap().push(booking_id);
            self.inner.find_by_booking(booking_id).await
        }

        async fn find_in_progress_started_at_or_before(
            &self,
            started_at_or_before: SystemTime,
            coach_id: Option<AccountId>,
            student_id: Option<AccountId>,
        ) -> Result<Vec<LiveLessonSession>, Unavailable> {
            self.inner
                .find_in_progress_started_at_or_before(started_at_or_before, coach_id, student_id)
                .await
        }

        async fn find_started_between(
            &self,
            starts_at: SystemTime,
            ends_at: SystemTime,
            coach_id: Option<AccountId>,
            student_id: Option<AccountId>,
        ) -> Result<Vec<LiveLessonSession>, Unavailable> {
            self.inner
                .find_started_between(starts_at, ends_at, coach_id, student_id)
                .await
        }

        async fn insert(
            &self,
            session: LiveLessonSession,
        ) -> Result<(), crate::live_lesson::InsertSessionError> {
            self.inner.insert(session).await
        }

        async fn update<F>(
            &self,
            session_id: SessionId,
            update: F,
        ) -> Result<LiveLessonSession, crate::live_lesson::UpdateSessionError>
        where
            F: FnOnce(&mut LiveLessonSession) -> Result<(), domain::DomainError> + Send,
        {
            self.inner.update(session_id, update).await
        }
    }

    async fn list_with(
        bookings: InMemoryBookingRepository,
        sessions: RecordingSessions,
    ) -> CoachBookingList {
        ListCoachBookings::new(bookings, sessions, RecordingLookup::default(), clock())
            .execute(COACH, ListCoachBookingsQuery::default())
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn bookings_in_a_call_carry_the_session_in_progress_and_others_do_not() {
        let now = hour_of(2, 12);
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([
            slot(1, COACH, now - 1),
            slot(2, COACH, now - 3),
            slot(3, COACH, now - 2),
        ]));
        let in_call = confirmed(&bookings, STUDENT, 1).await;
        let ended = confirmed(&bookings, STUDENT, 2).await;
        let without_session = confirmed(&bookings, OTHER_STUDENT, 3).await;
        let mut ended_by_headquarters = session(11, &ended, &[], now - 3);
        ended_by_headquarters
            .end_by_headquarters(HEADQUARTERS, at(now - 2))
            .unwrap();
        let sessions = RecordingSessions::with_sessions([
            session(10, &in_call, &[], now - 1),
            ended_by_headquarters,
        ]);

        let list = list_with(bookings, sessions).await;
        assert_eq!(list.sessions.len(), 1, "通話中のセッションの予約だけに載る");
        let session = &list.sessions[&in_call.id()];
        assert_eq!(session.id(), SessionId::from_u128(10));
        assert_eq!(session.status(), SessionStatus::InProgress);
        assert_eq!(session.started_at(), at(now - 1));
        assert!(
            !list.sessions.contains_key(&ended.id()),
            "本部が終わらせたセッションは終了扱いで載らない"
        );
        assert!(!list.sessions.contains_key(&without_session.id()));
    }

    #[tokio::test]
    async fn every_booking_linked_to_a_group_session_carries_it_with_a_single_lookup() {
        let now = hour_of(2, 12);
        let bookings =
            InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([group_slot(
                1,
                now - 1,
                3,
            )]));
        let first = confirmed(&bookings, STUDENT, 1).await;
        let second = confirmed(&bookings, OTHER_STUDENT, 1).await;
        let third = confirmed(&bookings, THIRD_STUDENT, 1).await;
        // 2 人目の予約で開始したセッション（3 人目の予約は結び付いた予約の 2 番目以降）
        let sessions =
            RecordingSessions::with_sessions([session(10, &second, &[&first, &third], now - 1)]);

        let list = list_with(bookings, sessions.clone()).await;
        for booking in [&first, &second, &third] {
            assert_eq!(
                list.sessions.get(&booking.id()).map(LiveLessonSession::id),
                Some(SessionId::from_u128(10)),
                "結び付いた予約のどれにも同じセッションが載る"
            );
        }
        assert_eq!(
            sessions.asked.lock().unwrap().len(),
            1,
            "結び付いた予約のセッションは読み直さない"
        );
    }

    #[tokio::test]
    async fn sessions_are_not_looked_up_for_unconfirmed_or_not_yet_started_bookings() {
        let now = hour_of(2, 12);
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([
            slot(1, COACH, now - 1),
            slot(2, COACH, now + 1),
            slot(3, COACH, now),
        ]));
        book(&bookings, STUDENT, 1, 0).await;
        confirmed(&bookings, STUDENT, 2).await;
        let starting_now = confirmed(&bookings, OTHER_STUDENT, 3).await;
        let sessions = RecordingSessions::with_sessions([]);

        let list = list_with(bookings, sessions.clone()).await;
        assert!(list.sessions.is_empty());
        assert_eq!(
            *sessions.asked.lock().unwrap(),
            [starting_now.id()],
            "確定済みで枠の開始時刻（ちょうどを含む）を過ぎた予約だけ問い合わせる"
        );
    }

    /// 「やりたいこと」の保存先の代わり。持っている分から、渡された ID の分だけ返し、`find_many` の呼び出しを記録する。
    #[derive(Clone, Default)]
    struct RecordingGoals {
        goals: BTreeMap<BookingId, BookingLessonGoal>,
        asked: Arc<Mutex<Vec<BTreeSet<BookingId>>>>,
    }

    impl BookingLessonGoalRepository for RecordingGoals {
        async fn find_many(
            &self,
            booking_ids: &BTreeSet<BookingId>,
        ) -> Result<BTreeMap<BookingId, BookingLessonGoal>, Unavailable> {
            self.asked.lock().unwrap().push(booking_ids.clone());
            Ok(self
                .goals
                .iter()
                .filter(|(id, _)| booking_ids.contains(id))
                .map(|(id, goal)| (*id, goal.clone()))
                .collect())
        }

        async fn save<F>(
            &self,
            _booking_id: BookingId,
            _write: F,
        ) -> Result<BookingLessonGoal, SaveBookingLessonGoalError>
        where
            F: FnOnce(
                    &Booking,
                    Option<&BookingLessonGoal>,
                ) -> Result<BookingLessonGoal, BookingLessonGoalError>
                + Send,
        {
            unreachable!("一覧は保存しない")
        }
    }

    fn goal_of(booking: &Booking, text: &str) -> BookingLessonGoal {
        BookingLessonGoal::restore(
            booking.id(),
            BookingLessonGoalBody::parse(text).unwrap(),
            at(1),
            at(1),
        )
    }

    #[tokio::test]
    async fn lesson_goals_carry_own_bookings_only_skipping_cancelled_ones_and_read_once() {
        let now = hour_of(2, 12);
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([
            slot(1, COACH, now + 10),
            slot(2, COACH, now + 20),
            slot(3, COACH, now - 5),
            slot(4, COACH, now + 30),
            slot(5, OTHER_COACH, now + 10),
        ]));
        let upcoming = book(&bookings, STUDENT, 1, 0).await;
        let cancelled = book(&bookings, STUDENT, 2, 0).await;
        bookings
            .update(cancelled.id(), |booking, slot| {
                booking
                    .cancel(STUDENT, slot, at(now), true, None)
                    .map(|_| ())
            })
            .await
            .unwrap();
        // 開始後の予約も読める
        let started = book(&bookings, OTHER_STUDENT, 3, 0).await;
        let without_goal = book(&bookings, OTHER_STUDENT, 4, 0).await;
        // 別のコーチの予約の分は一覧に出ない
        let of_other_coach = book(&bookings, STUDENT, 5, 0).await;
        let goals = RecordingGoals {
            goals: [&upcoming, &cancelled, &started, &of_other_coach]
                .into_iter()
                .map(|b| (b.id(), goal_of(b, "バックハンドを直したい")))
                .collect(),
            ..Default::default()
        };
        let asked = goals.asked.clone();

        let list = ListCoachBookings::new(
            bookings,
            InMemoryLiveLessonSessionRepository::default(),
            RecordingLookup::default(),
            clock(),
        )
        .with_lesson_goals(goals)
        .execute(COACH, ListCoachBookingsQuery::default())
        .await
        .unwrap();

        assert_eq!(
            list.lesson_goals.keys().copied().collect::<BTreeSet<_>>(),
            BTreeSet::from([upcoming.id(), started.id()]),
            "キャンセル済み・別のコーチの予約・未記入の予約は入らない"
        );
        assert!(!list.lesson_goals.contains_key(&without_goal.id()));
        assert_eq!(
            list.lesson_goals[&upcoming.id()].body().as_str(),
            "バックハンドを直したい"
        );
        let asked = asked.lock().unwrap();
        assert_eq!(asked.len(), 1, "find_many は 1 回だけ");
        assert!(!asked[0].contains(&of_other_coach.id()));
    }

    #[tokio::test]
    async fn coach_without_bookings_gets_no_lesson_goals() {
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([slot(
            1, COACH, 10,
        )]));
        let list = ListCoachBookings::new(
            bookings,
            InMemoryLiveLessonSessionRepository::default(),
            RecordingLookup::default(),
            clock(),
        )
        .with_lesson_goals(RecordingGoals::default())
        .execute(COACH, ListCoachBookingsQuery::default())
        .await
        .unwrap();
        assert!(list.lesson_goals.is_empty());
    }
    /// 「次までの練習」の保存先の代わり。持っている分から、渡された ID の分だけ返し、`find_many` の呼び出しを記録する。
    #[derive(Clone, Default)]
    struct RecordingPractices {
        practices: BTreeMap<BookingId, BookingPractice>,
        asked: Arc<Mutex<Vec<BTreeSet<BookingId>>>>,
    }

    impl BookingPracticeRepository for RecordingPractices {
        async fn find_many(
            &self,
            booking_ids: &BTreeSet<BookingId>,
        ) -> Result<BTreeMap<BookingId, BookingPractice>, Unavailable> {
            self.asked.lock().unwrap().push(booking_ids.clone());
            Ok(self
                .practices
                .iter()
                .filter(|(id, _)| booking_ids.contains(id))
                .map(|(id, practice)| (*id, practice.clone()))
                .collect())
        }

        async fn save_body<F>(
            &self,
            _booking_id: BookingId,
            _write: F,
        ) -> Result<BookingPractice, SaveBookingPracticeError>
        where
            F: FnOnce(
                    &Booking,
                    Option<&BookingPractice>,
                ) -> Result<BookingPractice, BookingPracticeError>
                + Send,
        {
            unreachable!("一覧は保存しない")
        }

        async fn save_done<F>(
            &self,
            _booking_id: BookingId,
            _change: F,
        ) -> Result<BookingPractice, MarkBookingPracticeError>
        where
            F: FnOnce(
                    &Booking,
                    Option<&BookingPractice>,
                ) -> Result<BookingPractice, MarkBookingPracticeError>
                + Send,
        {
            unreachable!("一覧は保存しない")
        }
    }

    fn practice_of(booking: &Booking, text: &str) -> BookingPractice {
        BookingPractice::restore(
            booking.id(),
            BookingPracticeBody::parse(text).unwrap(),
            at(1),
            at(2),
            None,
        )
    }

    fn practices_of(items: &[(&Booking, &str)]) -> RecordingPractices {
        RecordingPractices {
            practices: items
                .iter()
                .map(|(b, text)| (b.id(), practice_of(b, text)))
                .collect(),
            ..Default::default()
        }
    }

    /// `now` 時（`hour_of(2, 12)`）に、`bookings` を `practices` つきでコーチ `COACH` が読む。
    async fn list_with_practices(
        bookings: InMemoryBookingRepository,
        practices: RecordingPractices,
        query: ListCoachBookingsQuery,
    ) -> CoachBookingList {
        ListCoachBookings::new(
            bookings,
            InMemoryLiveLessonSessionRepository::default(),
            RecordingLookup::default(),
            clock(),
        )
        .with_practices(practices)
        .execute(COACH, query)
        .await
        .unwrap()
    }

    async fn cancel(bookings: &InMemoryBookingRepository, booking: &Booking, hour: u64) {
        bookings
            .update(booking.id(), |booking, slot| {
                booking
                    .cancel(booking.student_id(), slot, at(hour), true, None)
                    .map(|_| ())
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn practices_and_editable_from_skip_cancelled_bookings_and_the_previous_practice_goes_to_the_next_lesson()
     {
        let now = hour_of(2, 12);
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([
            slot(1, COACH, now - 30),
            slot(2, COACH, now + 20),
            slot(3, COACH, now + 30),
            slot(4, COACH, now + 40),
            slot(5, OTHER_COACH, now - 10),
        ]));
        let previous = book(&bookings, STUDENT, 1, 0).await;
        let next = book(&bookings, STUDENT, 2, 0).await;
        let later = book(&bookings, STUDENT, 3, 0).await;
        let cancelled = book(&bookings, STUDENT, 4, 0).await;
        cancel(&bookings, &cancelled, now).await;
        // 別のコーチの予約の練習は、この一覧のどこにも出ない
        let of_other_coach = book(&bookings, STUDENT, 5, 0).await;
        let practices = practices_of(&[
            (&previous, "ラリーを 20 回続ける"),
            (&cancelled, "消えた予約の練習"),
            (&of_other_coach, "別のコーチの練習"),
        ]);
        let asked = practices.asked.clone();

        let list =
            list_with_practices(bookings, practices, ListCoachBookingsQuery::default()).await;

        assert_eq!(
            list.practices.keys().copied().collect::<BTreeSet<_>>(),
            BTreeSet::from([previous.id()]),
            "キャンセル済み・別のコーチの予約の練習は載せない"
        );
        let (previous_id, practice) = &list.previous_practices[&next.id()];
        assert_eq!(*previous_id, previous.id());
        assert_eq!(practice.body().as_str(), "ラリーを 20 回続ける");
        assert_eq!(list.previous_practices.len(), 1, "その先の回には載らない");
        assert!(!list.previous_practices.contains_key(&later.id()));
        assert_eq!(
            list.practice_editable_from,
            BTreeMap::from([
                (previous.id(), at(now - 30)),
                (next.id(), at(now + 20)),
                (later.id(), at(now + 30)),
            ]),
            "残せる境目は開始時刻。キャンセル済みは入らない。練習が無くても入る"
        );
        assert_eq!(asked.lock().unwrap().len(), 1, "find_many は 1 回だけ");
    }

    #[tokio::test]
    async fn previous_practice_is_not_shown_when_the_previous_lesson_has_none() {
        let now = hour_of(2, 12);
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([
            slot(1, COACH, now - 50),
            slot(2, COACH, now - 10),
            slot(3, COACH, now + 20),
        ]));
        let older = book(&bookings, STUDENT, 1, 0).await;
        let _previous = book(&bookings, STUDENT, 2, 0).await;
        let _next = book(&bookings, STUDENT, 3, 0).await;

        let list = list_with_practices(
            bookings,
            practices_of(&[(&older, "古い練習")]),
            ListCoachBookingsQuery::default(),
        )
        .await;

        assert!(list.previous_practices.is_empty());
    }

    #[tokio::test]
    async fn a_lesson_cancelled_after_its_start_is_skipped_for_the_previous_practice() {
        let now = hour_of(2, 12);
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([
            slot(1, COACH, now - 50),
            slot(2, COACH, now - 10),
            slot(3, COACH, now + 20),
        ]));
        let earlier = book(&bookings, STUDENT, 1, 0).await;
        let cancelled_after_start = book(&bookings, STUDENT, 2, 0).await;
        let next = book(&bookings, STUDENT, 3, 0).await;
        cancel(&bookings, &cancelled_after_start, now - 5).await;

        let list = list_with_practices(
            bookings,
            practices_of(&[
                (&earlier, "先々回の練習"),
                (&cancelled_after_start, "消えた回"),
            ]),
            ListCoachBookingsQuery::default(),
        )
        .await;

        assert_eq!(list.previous_practices[&next.id()].0, earlier.id());
        assert!(!list.practices.contains_key(&cancelled_after_start.id()));
    }

    #[tokio::test]
    async fn the_previous_lesson_outside_the_period_is_still_used_but_items_stay_narrowed() {
        // 今は 11/2 日本時間 12 時。前回の回は 11/1 の 10 時、次の回は 11/9 の 10 時。期間は 11/9 だけ
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([
            slot(1, COACH, hour_of(1, 10)),
            slot(2, COACH, hour_of(9, 10)),
        ]));
        let previous = book(&bookings, STUDENT, 1, 0).await;
        let next = book(&bookings, STUDENT, 2, 0).await;
        let query = ListCoachBookingsQuery {
            from: Some(date(9)),
            to: Some(date(9)),
        };

        let list = list_with_practices(
            bookings,
            practices_of(&[(&previous, "期間の外の練習")]),
            query,
        )
        .await;

        assert_eq!(
            ids(&list),
            [(2, BookingStatus::Pending)],
            "items は期間で絞ったまま"
        );
        let (previous_id, practice) = &list.previous_practices[&next.id()];
        assert_eq!(*previous_id, previous.id());
        assert_eq!(practice.body().as_str(), "期間の外の練習");
    }

    #[tokio::test]
    async fn coach_without_bookings_gets_no_practices() {
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([slot(
            1, COACH, 10,
        )]));
        let list = list_with_practices(
            bookings,
            RecordingPractices::default(),
            ListCoachBookingsQuery::default(),
        )
        .await;
        assert!(list.practices.is_empty());
        assert!(list.previous_practices.is_empty());
        assert!(list.practice_editable_from.is_empty());
    }

    /// 「遅れの知らせ」の保存先の代わり。持っている分から、渡された ID の分だけ返し、`find_many` の呼び出しを記録する。
    #[derive(Clone, Default)]
    struct RecordingLatenesses {
        latenesses: BTreeMap<BookingId, BookingLateness>,
        asked: Arc<Mutex<Vec<BTreeSet<BookingId>>>>,
    }

    impl BookingLatenessRepository for RecordingLatenesses {
        async fn find_many(
            &self,
            booking_ids: &BTreeSet<BookingId>,
        ) -> Result<BTreeMap<BookingId, BookingLateness>, Unavailable> {
            self.asked.lock().unwrap().push(booking_ids.clone());
            Ok(self
                .latenesses
                .iter()
                .filter(|(id, _)| booking_ids.contains(id))
                .map(|(id, lateness)| (*id, lateness.clone()))
                .collect())
        }

        async fn save<F>(
            &self,
            _booking_id: BookingId,
            _notify: F,
        ) -> Result<BookingLateness, ChangeBookingLatenessError>
        where
            F: FnOnce(&Booking) -> Result<BookingLateness, BookingLatenessError> + Send,
        {
            unreachable!("一覧は保存しない")
        }

        async fn withdraw<F>(
            &self,
            _booking_id: BookingId,
            _check: F,
        ) -> Result<(), ChangeBookingLatenessError>
        where
            F: FnOnce(&Booking) -> Result<(), BookingLatenessError> + Send,
        {
            unreachable!("一覧は保存しない")
        }
    }

    fn latenesses_of(items: &[(&Booking, u32)]) -> RecordingLatenesses {
        RecordingLatenesses {
            latenesses: items
                .iter()
                .map(|(b, minutes)| {
                    (
                        b.id(),
                        BookingLateness::restore(
                            b.id(),
                            LatenessMinutes::new(*minutes).unwrap(),
                            at(1),
                        ),
                    )
                })
                .collect(),
            ..Default::default()
        }
    }

    /// 予約を確定する（確定済みにするための試験の準備）。
    async fn confirm(bookings: &InMemoryBookingRepository, booking: &Booking, hour: u64) {
        bookings
            .update(booking.id(), |booking, slot| {
                booking.confirm(booking.student_id(), slot, at(hour))
            })
            .await
            .unwrap();
    }

    /// `now`（`hour_of(2, 12)`）に、`bookings` を `latenesses` つきでコーチ `COACH` が読む。
    async fn list_with_latenesses(
        bookings: InMemoryBookingRepository,
        latenesses: RecordingLatenesses,
    ) -> CoachBookingList {
        ListCoachBookings::new(
            bookings,
            InMemoryLiveLessonSessionRepository::default(),
            RecordingLookup::default(),
            clock(),
        )
        .with_latenesses(latenesses)
        .execute(COACH, ListCoachBookingsQuery::default())
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn latenesses_are_listed_including_after_the_start_and_skip_cancelled_and_other_coaches_bookings()
     {
        let now = hour_of(2, 12);
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([
            slot(1, COACH, now - 1),
            slot(2, COACH, now + 20),
            slot(3, COACH, now + 30),
            slot(4, COACH, now + 40),
            slot(5, OTHER_COACH, now + 20),
        ]));
        // 1: もう始まっている・知らせあり、2: これから・知らせあり、3: 知らせなし、4: キャンセル済み（行が残っている）、5: 別のコーチ
        let started = book(&bookings, STUDENT, 1, 0).await;
        let upcoming = book(&bookings, STUDENT, 2, 0).await;
        let quiet = book(&bookings, STUDENT, 3, 0).await;
        let cancelled = book(&bookings, STUDENT, 4, 0).await;
        let of_other_coach = book(&bookings, STUDENT, 5, 0).await;
        for booking in [&started, &upcoming, &quiet, &cancelled] {
            confirm(&bookings, booking, 1).await;
        }
        cancel(&bookings, &cancelled, now).await;
        let latenesses = latenesses_of(&[
            (&started, 10),
            (&upcoming, 20),
            (&cancelled, 30),
            (&of_other_coach, 5),
        ]);
        let asked = latenesses.asked.clone();

        let list = list_with_latenesses(bookings, latenesses).await;

        assert_eq!(
            list.latenesses.keys().copied().collect::<BTreeSet<_>>(),
            BTreeSet::from([started.id(), upcoming.id()]),
            "開始後の予約も載る。知らせの無い予約・キャンセル済み（行が残っていても）・別のコーチの予約は載せない（I-9）"
        );
        assert_eq!(list.latenesses[&upcoming.id()].minutes().get(), 20);
        assert!(!list.latenesses.contains_key(&quiet.id()));
        assert_eq!(asked.lock().unwrap().len(), 1, "find_many は 1 回だけ");
    }

    #[tokio::test]
    async fn coach_without_bookings_gets_no_latenesses() {
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([slot(
            1, COACH, 10,
        )]));
        let list = list_with_latenesses(bookings, RecordingLatenesses::default()).await;
        assert!(list.latenesses.is_empty());
    }

    #[tokio::test]
    async fn the_default_repository_yields_no_latenesses() {
        let now = hour_of(2, 12);
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([slot(
            1,
            COACH,
            now + 5,
        )]));
        let booking = book(&bookings, STUDENT, 1, 0).await;
        confirm(&bookings, &booking, 1).await;

        let list = ListCoachBookings::new(
            bookings,
            InMemoryLiveLessonSessionRepository::default(),
            RecordingLookup::default(),
            clock(),
        )
        .execute(COACH, ListCoachBookingsQuery::default())
        .await
        .unwrap();

        assert_eq!(ids(&list), [(1, BookingStatus::Confirmed)]);
        assert!(list.latenesses.is_empty());
    }
}
