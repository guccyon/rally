use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
};

use domain::{
    entitlement::TrialUsage,
    identity::AccountId,
    scheduling::{
        Booking, BookingId, BookingLateness, BookingLessonGoal, BookingPractice, BookingStatus,
        CancellationPolicy, PreviousPracticeLessons, Slot,
    },
};

use super::{
    BookingLatenessRepository, BookingLessonGoalRepository, BookingPracticeRepository,
    BookingRepository, CoachIntroductionLookup, MyBookingList, NoBookingLatenesses,
    NoBookingLessonGoals, NoBookingPractices, QuotaGate,
};
use crate::{Unavailable, clock::Clock, entitlement::TrialUsageLookup};

/// 一覧の練習（予約ごとの練習と、次の回ごとの前回の練習）。
type PracticesOfList = (
    BTreeMap<BookingId, BookingPractice>,
    BTreeMap<BookingId, (BookingId, BookingPractice)>,
);

/// 本人の予約の一覧のユースケース（student-app の `listMyBookings`。生徒だけが呼ぶ）。
///
/// 生徒 `student_id` の予約を、キャンセル済みも含めて予約したスロットと一緒に読み、スロットの開始時刻の新しい順に
/// 並べる（同じ開始時刻は予約の作成の新しい順、それも同じなら予約 ID の順）。一覧に出るコーチの紹介は profile に
/// 問い合わせて（[`CoachIntroductionLookup`]）添える。キャンセルできる予約には、今（[`Clock`]）キャンセルしたら
/// 回数を使うかの見込みを domain の [`CancellationPolicy::preview`] で添える（規則はそこだけ。生徒が通話の枠を
/// 持つかは entitlement に問い合わせる [`QuotaGate::has_live_lesson_quota`]）。一覧の外に、生徒が今体験予約できるか
/// （`createBooking` の体験予約の判定と同じ domain の [`Booking::is_trial_available`]）を添える。キャンセルされていない
/// 予約がなければ、体験の使用状況の照会（[`TrialUsageLookup`]。完了したレッスン・送った動画・月額の受講権）を読む。
/// 予約の「やりたいこと」は [`BookingLessonGoalRepository`] から予約の ID をまとめて 1 回だけ引いて添える
/// （キャンセル済みの予約の分は添えない）。生徒には、今書ける予約の書ける境目（[`BookingLessonGoal::editable_until`]）も添える。
/// 保存先は [`Self::with_lesson_goals`] で差し替えるまで [`NoBookingLessonGoals`]（何も持たない）。
/// 読むだけで何も変えない。
pub struct ListMyBookings<
    B,
    I,
    G,
    T,
    C,
    L = NoBookingLessonGoals,
    P = NoBookingPractices,
    N = NoBookingLatenesses,
> {
    bookings: B,
    coaches: I,
    quota: G,
    trial_usage: T,
    clock: C,
    lesson_goals: L,
    practices: P,
    latenesses: N,
}

impl<B, I, G, T, C> ListMyBookings<B, I, G, T, C>
where
    B: BookingRepository,
    I: CoachIntroductionLookup,
    G: QuotaGate,
    T: TrialUsageLookup,
    C: Clock,
{
    pub fn new(bookings: B, coaches: I, quota: G, trial_usage: T, clock: C) -> Self {
        Self {
            bookings,
            coaches,
            quota,
            trial_usage,
            clock,
            lesson_goals: NoBookingLessonGoals,
            practices: NoBookingPractices,
            latenesses: NoBookingLatenesses,
        }
    }
}

impl<B, I, G, T, C, L, P, N> ListMyBookings<B, I, G, T, C, L, P, N> {
    /// 「やりたいこと」の保存先を `lesson_goals` に差し替える。
    pub fn with_lesson_goals<L2>(
        self,
        lesson_goals: L2,
    ) -> ListMyBookings<B, I, G, T, C, L2, P, N> {
        ListMyBookings {
            bookings: self.bookings,
            coaches: self.coaches,
            quota: self.quota,
            trial_usage: self.trial_usage,
            clock: self.clock,
            lesson_goals,
            practices: self.practices,
            latenesses: self.latenesses,
        }
    }

    /// 「次までの練習」の保存先を `practices` に差し替える。
    pub fn with_practices<P2>(self, practices: P2) -> ListMyBookings<B, I, G, T, C, L, P2, N> {
        ListMyBookings {
            bookings: self.bookings,
            coaches: self.coaches,
            quota: self.quota,
            trial_usage: self.trial_usage,
            clock: self.clock,
            lesson_goals: self.lesson_goals,
            practices,
            latenesses: self.latenesses,
        }
    }

    /// 「遅れの知らせ」の保存先を `latenesses` に差し替える。
    pub fn with_latenesses<N2>(self, latenesses: N2) -> ListMyBookings<B, I, G, T, C, L, P, N2> {
        ListMyBookings {
            bookings: self.bookings,
            coaches: self.coaches,
            quota: self.quota,
            trial_usage: self.trial_usage,
            clock: self.clock,
            lesson_goals: self.lesson_goals,
            practices: self.practices,
            latenesses,
        }
    }
}

impl<B, I, G, T, C, L, P, N> ListMyBookings<B, I, G, T, C, L, P, N>
where
    B: BookingRepository,
    I: CoachIntroductionLookup,
    G: QuotaGate,
    T: TrialUsageLookup,
    C: Clock,
    L: BookingLessonGoalRepository,
    P: BookingPracticeRepository,
    N: BookingLatenessRepository,
{
    pub async fn execute(&self, student_id: AccountId) -> Result<MyBookingList, Unavailable> {
        let now = self.clock.now();
        let mut items = self.bookings.bookings_of_student(student_id).await?;
        items.sort_by_key(|(booking, slot)| {
            (
                Reverse(slot.starts_at()),
                Reverse(booking.created_at()),
                booking.id(),
            )
        });
        let coach_ids: BTreeSet<AccountId> =
            items.iter().map(|(_, slot)| slot.coach_id()).collect();
        let coaches = if coach_ids.is_empty() {
            Default::default()
        } else {
            self.coaches.find_coach_introductions(&coach_ids).await?
        };
        let cancellations = if items
            .iter()
            .any(|(booking, _)| booking.status().is_active())
        {
            let has_live_lesson_quota = self.quota.has_live_lesson_quota(student_id).await?;
            items
                .iter()
                .filter_map(|(booking, _)| {
                    CancellationPolicy::preview(booking, now, has_live_lesson_quota)
                        .map(|preview| (booking.id(), preview))
                })
                .collect()
        } else {
            BTreeMap::new()
        };
        let trial_available = self.trial_available(student_id, &items).await?;
        let lesson_goals = self.lesson_goals_of(&items).await?;
        let lesson_goal_editable_until = items
            .iter()
            .filter(|(booking, _)| BookingLessonGoal::is_writable(booking, now))
            .filter_map(|(booking, _)| {
                BookingLessonGoal::editable_until(booking).map(|until| (booking.id(), until))
            })
            .collect();
        let (practices, previous_practices) = self.practices_of(&items, now).await?;
        let previous_practice_starts_at = previous_starts_at(&items, &previous_practices);
        let latenesses = self.latenesses_of(&items).await?;
        let lateness_windows = items
            .iter()
            .filter_map(|(booking, _)| {
                BookingLateness::notifiable_from(booking)
                    .zip(BookingLateness::notifiable_until(booking))
                    .map(|window| (booking.id(), window))
            })
            .collect();
        Ok(MyBookingList {
            items,
            coaches,
            cancellations,
            trial_available,
            lesson_goals,
            lesson_goal_editable_until,
            practices,
            previous_practices,
            previous_practice_starts_at,
            latenesses,
            lateness_windows,
        })
    }

    /// `items` のキャンセル済みでない予約の「遅れの知らせ」を、保存先から 1 回だけ読む。
    async fn latenesses_of(
        &self,
        items: &[(Booking, Slot)],
    ) -> Result<BTreeMap<BookingId, BookingLateness>, Unavailable> {
        let ids: BTreeSet<BookingId> = items
            .iter()
            .filter(|(booking, _)| booking.status() != BookingStatus::Cancelled)
            .map(|(booking, _)| booking.id())
            .collect();
        if ids.is_empty() {
            return Ok(BTreeMap::new());
        }
        self.latenesses.find_many(&ids).await
    }

    /// 練習を 1 回の読みで引く。読む予約は、キャンセル済みでない予約と、前回の回（[`PreviousPracticeLessons::pick`]）。
    async fn practices_of(
        &self,
        items: &[(Booking, Slot)],
        now: std::time::SystemTime,
    ) -> Result<PracticesOfList, Unavailable> {
        let bookings: Vec<Booking> = items.iter().map(|(booking, _)| booking.clone()).collect();
        let picked = PreviousPracticeLessons::pick(&bookings, now);
        let ids: BTreeSet<BookingId> = items
            .iter()
            .filter(|(booking, _)| booking.status() != BookingStatus::Cancelled)
            .map(|(booking, _)| booking.id())
            .chain(picked.values().copied())
            .collect();
        if ids.is_empty() {
            return Ok(Default::default());
        }
        let found = self.practices.find_many(&ids).await?;
        let practices = items
            .iter()
            .filter(|(booking, _)| booking.status() != BookingStatus::Cancelled)
            .filter_map(|(booking, _)| {
                found
                    .get(&booking.id())
                    .map(|practice| (booking.id(), practice.clone()))
            })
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

    /// `items` のキャンセル済みでない予約の「やりたいこと」を、保存先から 1 回だけ読む。
    async fn lesson_goals_of(
        &self,
        items: &[(Booking, Slot)],
    ) -> Result<BTreeMap<BookingId, BookingLessonGoal>, Unavailable> {
        let ids: BTreeSet<BookingId> = items
            .iter()
            .filter(|(booking, _)| booking.status() != BookingStatus::Cancelled)
            .map(|(booking, _)| booking.id())
            .collect();
        if ids.is_empty() {
            return Ok(BTreeMap::new());
        }
        self.lesson_goals.find_many(&ids).await
    }

    /// 生徒が今体験予約できるか。キャンセルされていない予約があれば体験の使用状況を読まずに false。
    async fn trial_available(
        &self,
        student_id: AccountId,
        items: &[(Booking, Slot)],
    ) -> Result<bool, Unavailable> {
        let bookings = || items.iter().map(|(booking, _)| booking);
        if !Booking::is_trial_available(student_id, bookings(), TrialUsage::default()) {
            return Ok(false);
        }
        let usage = self.trial_usage.find_trial_usage(student_id).await?;
        Ok(Booking::is_trial_available(student_id, bookings(), usage))
    }
}

/// 前回の回の開始時刻（前回の回の予約 ID ごと）。前回の回は `items` のどれか。
fn previous_starts_at(
    items: &[(Booking, Slot)],
    previous_practices: &BTreeMap<BookingId, (BookingId, BookingPractice)>,
) -> BTreeMap<BookingId, std::time::SystemTime> {
    previous_practices
        .values()
        .filter_map(|(previous, _)| {
            items
                .iter()
                .find(|(booking, _)| booking.id() == *previous)
                .map(|(booking, _)| (*previous, booking.starts_at()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::{
        collections::{BTreeMap, BTreeSet},
        sync::{Arc, Mutex},
        time::{Duration, SystemTime},
    };

    use domain::{
        async_lesson::{Video, VideoId},
        catalog::Sport,
        entitlement::{
            Entitlement, EntitlementId, LiveLessonQuota, SubscriptionId, SubscriptionPlan,
            YearMonth,
        },
        lesson::{LessonCompletion, LessonCompletionId, LessonSource},
        live_lesson::SessionId,
        profile::{CoachBio, DisplayName},
        scheduling::{
            Booking, BookingId, BookingLateness, BookingLatenessError, BookingLessonGoal,
            BookingLessonGoalBody, BookingLessonGoalError, BookingPractice, BookingPracticeBody,
            BookingPracticeError, BookingStatus, LatenessMinutes, Slot, SlotId, SlotStatus,
        },
    };

    use super::*;
    use crate::{
        entitlement::{EntitlementQuotaGate, EntitlementTrialUsageLookup},
        in_memory::{
            FixedClock, InMemoryBookingRepository, InMemoryEntitlementRepository,
            InMemoryLessonCompletionRepository, InMemorySlotRepository, InMemoryVideoRepository,
        },
        scheduling::{
            BookingLatenessRepository, BookingLessonGoalRepository, BookingPracticeRepository,
            ChangeBookingLatenessError, CoachIntroduction, MarkBookingPracticeError,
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

    fn introduction() -> CoachIntroduction {
        CoachIntroduction {
            display_name: DisplayName::new("たなか").unwrap(),
            bio: CoachBio::default(),
        }
    }

    /// `COACH` の紹介だけを知っていて（`OTHER_COACH` は紹介が引けない）、問い合わせた ID を記録する。
    #[derive(Clone, Default)]
    struct RecordingLookup {
        asked: Arc<Mutex<Vec<BTreeSet<AccountId>>>>,
    }

    impl CoachIntroductionLookup for RecordingLookup {
        async fn find_coach_introductions(
            &self,
            coach_ids: &BTreeSet<AccountId>,
        ) -> Result<BTreeMap<AccountId, CoachIntroduction>, Unavailable> {
            self.asked.lock().unwrap().push(coach_ids.clone());
            Ok(coach_ids
                .iter()
                .filter(|id| **id == COACH)
                .map(|id| (*id, introduction()))
                .collect())
        }
    }

    type UseCase = ListMyBookings<
        InMemoryBookingRepository,
        RecordingLookup,
        EntitlementQuotaGate<InMemoryEntitlementRepository>,
        EntitlementTrialUsageLookup<
            InMemoryEntitlementRepository,
            InMemoryLessonCompletionRepository,
            InMemoryVideoRepository,
        >,
        FixedClock,
    >;

    /// 受講権のない生徒の一覧を、`now_hour` 時に読むユースケース。
    fn use_case(
        bookings: InMemoryBookingRepository,
        lookup: RecordingLookup,
        now_hour: u64,
    ) -> UseCase {
        use_case_with(bookings, lookup, [], now_hour)
    }

    fn use_case_with(
        bookings: InMemoryBookingRepository,
        lookup: RecordingLookup,
        entitlements: impl IntoIterator<Item = Entitlement>,
        now_hour: u64,
    ) -> UseCase {
        let entitlements = InMemoryEntitlementRepository::with_entitlements(entitlements);
        ListMyBookings::new(
            bookings,
            lookup,
            EntitlementQuotaGate::new(entitlements.clone()),
            EntitlementTrialUsageLookup::new(
                entitlements,
                InMemoryLessonCompletionRepository::default(),
                InMemoryVideoRepository::default(),
            ),
            FixedClock(at(now_hour)),
        )
    }

    /// `STUDENT` の月額（standard）の受講権。
    fn monthly() -> Entitlement {
        Entitlement::monthly(
            EntitlementId::from_u128(100),
            STUDENT,
            Sport::Tennis,
            SubscriptionId::from_u128(200),
            LiveLessonQuota::restore(
                SubscriptionPlan::Standard,
                YearMonth::new(1970, 1).unwrap(),
                [],
            )
            .unwrap(),
        )
        .unwrap()
    }

    /// `STUDENT` のワンショット（ゴルフ）の受講権。
    fn one_shot() -> Entitlement {
        Entitlement::one_shot(EntitlementId::from_u128(101), STUDENT, Sport::Golf, 1).unwrap()
    }

    async fn book(
        bookings: &InMemoryBookingRepository,
        student: AccountId,
        slot: u128,
        created_hour: u64,
    ) -> Booking {
        book_as(bookings, student, slot, created_hour, false).await
    }

    async fn book_as(
        bookings: &InMemoryBookingRepository,
        student: AccountId,
        slot: u128,
        created_hour: u64,
        is_trial: bool,
    ) -> Booking {
        bookings
            .reserve(SlotId::from_u128(slot), student, |slot, existing| {
                Booking::reserve(
                    bookings.next_id(),
                    student,
                    is_trial,
                    slot,
                    existing,
                    at(created_hour),
                )
            })
            .await
            .unwrap()
    }

    async fn cancel(bookings: &InMemoryBookingRepository, booking: &Booking, hour: u64) {
        bookings
            .update(booking.id(), |booking, slot| {
                booking
                    .cancel(STUDENT, slot, at(hour), true, None)
                    .map(|_| ())
            })
            .await
            .unwrap();
    }

    /// 一覧の見込みを（消費するか、境目）に直したもの。見込みは `CancellationPolicy` だけが作るので、値は読んで比べる
    fn previews(list: &MyBookingList) -> BTreeMap<BookingId, (bool, Option<SystemTime>)> {
        list.cancellations
            .iter()
            .map(|(id, preview)| (*id, (preview.consumes_quota(), preview.free_cancel_until())))
            .collect()
    }

    fn preview(consumes_quota: bool, free_cancel_until: Option<u64>) -> (bool, Option<SystemTime>) {
        (consumes_quota, free_cancel_until.map(at))
    }

    fn ids(list: &MyBookingList) -> Vec<(u128, BookingStatus)> {
        list.items
            .iter()
            .map(|(booking, slot)| (slot.id().as_u128(), booking.status()))
            .collect()
    }

    #[tokio::test]
    async fn lists_own_bookings_including_cancelled_ones_newest_slot_first() {
        let slots = InMemorySlotRepository::with_slots([
            slot(1, COACH, 10),
            slot(2, OTHER_COACH, 30),
            slot(3, COACH, 20),
            slot(4, COACH, 40),
        ]);
        let bookings = InMemoryBookingRepository::new(slots);
        book(&bookings, STUDENT, 1, 0).await;
        let cancelled = book(&bookings, STUDENT, 3, 1).await;
        cancel(&bookings, &cancelled, 2).await;
        // キャンセルした枠を取り直した予約は、キャンセル済みより前に出る
        book(&bookings, STUDENT, 3, 3).await;
        book(&bookings, STUDENT, 2, 4).await;
        // 別の生徒の予約は出ない
        book(&bookings, OTHER_STUDENT, 4, 5).await;

        let lookup = RecordingLookup::default();
        let list = use_case(bookings, lookup.clone(), 5)
            .execute(STUDENT)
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
        assert!(list.items.iter().all(
            |(booking, slot)| booking.student_id() == STUDENT && booking.slot_id() == slot.id()
        ));
        assert_eq!(
            list.coaches,
            BTreeMap::from([(COACH, introduction())]),
            "紹介が引けないコーチ（OTHER_COACH）は含まない"
        );
        assert_eq!(
            *lookup.asked.lock().unwrap(),
            [BTreeSet::from([COACH, OTHER_COACH])],
            "一覧のコーチを重ねずに 1 回で問い合わせる"
        );
    }

    #[tokio::test]
    async fn student_without_bookings_gets_an_empty_list_without_asking_for_introductions() {
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([slot(
            1, COACH, 10,
        )]));
        book(&bookings, OTHER_STUDENT, 1, 0).await;
        let lookup = RecordingLookup::default();
        let list = use_case(bookings, lookup.clone(), 5)
            .execute(STUDENT)
            .await
            .unwrap();
        assert!(list.items.is_empty());
        assert!(list.coaches.is_empty());
        assert!(lookup.asked.lock().unwrap().is_empty());
    }

    /// 生徒 `student` が `hour` 時に受け終えた通話のレッスンの完了記録。
    fn completion(id: u128, student: AccountId, hour: u64) -> LessonCompletion {
        LessonCompletion::restore(
            LessonCompletionId::from_u128(id),
            student,
            COACH,
            LessonSource::Live(SessionId::from_u128(id)),
            at(hour),
            true,
        )
    }

    /// 受講権のない生徒の一覧を、完了記録 `completions` のもとで読む。
    async fn trial_available(
        bookings: InMemoryBookingRepository,
        completions: impl IntoIterator<Item = LessonCompletion>,
    ) -> bool {
        trial_available_with(bookings, completions, [], []).await
    }

    /// 生徒の一覧を、完了記録 `completions`・受講権 `entitlements`・送った動画 `videos` のもとで読む。
    async fn trial_available_with(
        bookings: InMemoryBookingRepository,
        completions: impl IntoIterator<Item = LessonCompletion>,
        entitlements: impl IntoIterator<Item = Entitlement>,
        videos: impl IntoIterator<Item = Video>,
    ) -> bool {
        let entitlements = InMemoryEntitlementRepository::with_entitlements(entitlements);
        ListMyBookings::new(
            bookings,
            RecordingLookup::default(),
            EntitlementQuotaGate::new(entitlements.clone()),
            EntitlementTrialUsageLookup::new(
                entitlements,
                InMemoryLessonCompletionRepository::with_completions(completions),
                InMemoryVideoRepository::with_videos(videos),
            ),
            FixedClock(at(5)),
        )
        .execute(STUDENT)
        .await
        .unwrap()
        .trial_available
    }

    #[tokio::test]
    async fn trial_is_not_available_after_a_video_or_with_a_monthly_entitlement() {
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::default());
        let awaiting_review =
            Video::submit(VideoId::from_u128(1), STUDENT, COACH, Sport::Tennis, at(1));
        assert!(
            !trial_available_with(bookings.clone(), [], [], [awaiting_review]).await,
            "添削待ちの動画を送っていれば使用済み"
        );
        assert!(
            !trial_available_with(bookings, [], [monthly()], []).await,
            "月額契約の生徒は体験予約できない"
        );
    }

    #[tokio::test]
    async fn trial_is_available_only_without_active_bookings_and_completed_lessons() {
        let slots = InMemorySlotRepository::with_slots([slot(1, COACH, 10), slot(2, COACH, 20)]);
        let bookings = InMemoryBookingRepository::new(slots);
        assert!(trial_available(bookings.clone(), []).await, "予約がない");
        // 別の生徒の予約・完了記録は関係ない
        book(&bookings, OTHER_STUDENT, 2, 0).await;
        assert!(
            trial_available(bookings.clone(), [completion(9, OTHER_STUDENT, 1)]).await,
            "別の生徒の予約と完了記録"
        );

        let trial = book_as(&bookings, STUDENT, 1, 0, true).await;
        assert!(
            !trial_available(bookings.clone(), []).await,
            "有効な予約がある"
        );

        cancel(&bookings, &trial, 1).await;
        assert!(
            trial_available(bookings.clone(), []).await,
            "受けていない体験予約をキャンセルしただけ"
        );
        assert!(
            !trial_available(bookings, [completion(1, STUDENT, 2)]).await,
            "受け終えた体験予約をキャンセルしても使用済み"
        );
    }

    #[tokio::test]
    async fn trial_is_not_available_with_only_an_async_lesson_completion() {
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([slot(
            1, COACH, 10,
        )]));
        let reviewed = LessonCompletion::restore(
            LessonCompletionId::from_u128(1),
            STUDENT,
            COACH,
            LessonSource::Async(VideoId::from_u128(1)),
            at(2),
            true,
        );
        assert!(
            !trial_available(bookings, [reviewed]).await,
            "予約がなくても、動画の添削を受け終えていれば使用済み"
        );
    }

    #[tokio::test]
    async fn cancellation_preview_switches_at_24_hours_before_start() {
        // 開始は 100 時。境目は 76 時（24 時間前）
        let slots = InMemorySlotRepository::with_slots([slot(1, COACH, 100)]);
        let bookings = InMemoryBookingRepository::new(slots);
        let booking = book(&bookings, STUDENT, 1, 0).await;
        for (now_hour, consumes_quota) in [(75, false), (76, true), (99, true), (101, true)] {
            let list = use_case_with(
                bookings.clone(),
                RecordingLookup::default(),
                [monthly()],
                now_hour,
            )
            .execute(STUDENT)
            .await
            .unwrap();
            assert_eq!(
                previews(&list),
                BTreeMap::from([(booking.id(), preview(consumes_quota, Some(76)))]),
                "{now_hour} 時"
            );
        }
    }

    #[tokio::test]
    async fn preview_matches_the_decision_of_cancelling_at_the_same_time() {
        let slots = InMemorySlotRepository::with_slots([slot(1, COACH, 100)]);
        let bookings = InMemoryBookingRepository::new(slots);
        let booking = book(&bookings, STUDENT, 1, 0).await;
        for now_hour in [75, 76] {
            let list = use_case_with(
                bookings.clone(),
                RecordingLookup::default(),
                [monthly()],
                now_hour,
            )
            .execute(STUDENT)
            .await
            .unwrap();
            assert_eq!(
                list.cancellations[&booking.id()].consumes_quota(),
                CancellationPolicy::decide(&booking, at(now_hour), true).consumes_quota
            );
        }
    }

    #[tokio::test]
    async fn cancelled_bookings_have_no_preview() {
        let slots = InMemorySlotRepository::with_slots([slot(1, COACH, 100), slot(2, COACH, 200)]);
        let bookings = InMemoryBookingRepository::new(slots);
        let cancelled = book(&bookings, STUDENT, 1, 0).await;
        cancel(&bookings, &cancelled, 1).await;
        let active = book(&bookings, STUDENT, 2, 2).await;

        let list = use_case_with(bookings, RecordingLookup::default(), [monthly()], 80)
            .execute(STUDENT)
            .await
            .unwrap();
        assert_eq!(list.items.len(), 2);
        assert_eq!(
            previews(&list),
            BTreeMap::from([(active.id(), preview(false, Some(176)))]),
            "キャンセル済みの予約には見込みを付けない"
        );
    }

    #[tokio::test]
    async fn bookings_of_students_without_the_live_lesson_quota_never_consume() {
        // 開始は 100 時で、読むのは境目（76 時）を過ぎた 90 時
        for (entitlements, is_trial) in [
            // 月額契約の前の体験予約
            (vec![], true),
            // ワンショットの受講権だけ
            (vec![one_shot()], false),
        ] {
            let bookings =
                InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([slot(
                    1, COACH, 100,
                )]));
            let booking = book_as(&bookings, STUDENT, 1, 0, is_trial).await;
            let list = use_case_with(bookings, RecordingLookup::default(), entitlements, 90)
                .execute(STUDENT)
                .await
                .unwrap();
            assert_eq!(
                previews(&list),
                BTreeMap::from([(booking.id(), preview(false, None))]),
                "体験予約 {is_trial}"
            );
        }
    }

    #[tokio::test]
    async fn trial_booking_after_subscribing_never_consumes_the_quota() {
        let slots = InMemorySlotRepository::with_slots([slot(1, COACH, 100)]);
        let bookings = InMemoryBookingRepository::new(slots);
        let trial = book_as(&bookings, STUDENT, 1, 0, true).await;
        let list = use_case_with(bookings, RecordingLookup::default(), [monthly()], 90)
            .execute(STUDENT)
            .await
            .unwrap();
        assert_eq!(
            previews(&list),
            BTreeMap::from([(trial.id(), preview(false, None))]),
            "月額契約の前に作った体験予約は、月額契約の後でも境目を過ぎても回数を使わず、境目もない（#1798）"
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

    /// 一覧に「やりたいこと」を添えるユースケースを `now_hour` 時に読む（受講権のない `STUDENT`）。
    async fn list_with_goals(
        bookings: InMemoryBookingRepository,
        goals: RecordingGoals,
        now_hour: u64,
    ) -> MyBookingList {
        let entitlements = InMemoryEntitlementRepository::with_entitlements([]);
        ListMyBookings::new(
            bookings,
            RecordingLookup::default(),
            EntitlementQuotaGate::new(entitlements.clone()),
            EntitlementTrialUsageLookup::new(
                entitlements,
                InMemoryLessonCompletionRepository::default(),
                InMemoryVideoRepository::default(),
            ),
            FixedClock(at(now_hour)),
        )
        .with_lesson_goals(goals)
        .execute(STUDENT)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn lesson_goals_skip_cancelled_bookings_and_editable_until_skips_started_and_cancelled() {
        // 今は 10 時。枠は 5 時（開始後）・10 時（開始ちょうど）・20 時・30 時（書ける）・40 時（キャンセル済み）・50 時（書けるが未記入）
        let slots = InMemorySlotRepository::with_slots([
            slot(1, COACH, 5),
            slot(2, COACH, 10),
            slot(3, COACH, 20),
            slot(4, COACH, 30),
            slot(5, COACH, 40),
            slot(6, COACH, 50),
        ]);
        let bookings = InMemoryBookingRepository::new(slots);
        let started = book(&bookings, STUDENT, 1, 0).await;
        let exactly_started = book(&bookings, STUDENT, 2, 0).await;
        let upcoming = book(&bookings, STUDENT, 3, 0).await;
        let far = book(&bookings, STUDENT, 4, 0).await;
        let cancelled = book(&bookings, STUDENT, 5, 0).await;
        cancel(&bookings, &cancelled, 1).await;
        let without_goal = book(&bookings, STUDENT, 6, 0).await;
        let goals = RecordingGoals {
            goals: [&started, &exactly_started, &upcoming, &far, &cancelled]
                .into_iter()
                .map(|b| (b.id(), goal_of(b, "サーブを見てほしい")))
                .collect(),
            ..Default::default()
        };
        let asked = goals.asked.clone();

        let list = list_with_goals(bookings, goals, 10).await;

        assert_eq!(
            list.lesson_goals.keys().copied().collect::<BTreeSet<_>>(),
            BTreeSet::from([started.id(), exactly_started.id(), upcoming.id(), far.id()]),
            "キャンセル済みの予約は入らない。開始後の予約の分は入る（読めるだけ）。未記入の予約は入らない"
        );
        assert_eq!(
            list.lesson_goals[&upcoming.id()].body().as_str(),
            "サーブを見てほしい"
        );
        assert_eq!(
            list.lesson_goal_editable_until,
            BTreeMap::from([
                (upcoming.id(), at(20)),
                (far.id(), at(30)),
                (without_goal.id(), at(50)),
            ]),
            "書ける予約は開始時刻（未記入でも）。開始後・開始ちょうど・キャンセル済みは入らない"
        );
        assert_eq!(asked.lock().unwrap().len(), 1, "find_many は 1 回だけ");
    }

    #[tokio::test]
    async fn lesson_goals_are_read_once_for_all_bookings_and_never_for_another_students() {
        let slots = InMemorySlotRepository::with_slots([
            slot(1, COACH, 20),
            slot(2, COACH, 30),
            slot(3, COACH, 40),
        ]);
        let bookings = InMemoryBookingRepository::new(slots);
        let first = book(&bookings, STUDENT, 1, 0).await;
        let second = book(&bookings, STUDENT, 2, 0).await;
        let others = book(&bookings, OTHER_STUDENT, 3, 0).await;
        let goals = RecordingGoals {
            goals: [&first, &others]
                .into_iter()
                .map(|b| (b.id(), goal_of(b, "x")))
                .collect(),
            ..Default::default()
        };
        let asked = goals.asked.clone();

        let list = list_with_goals(bookings, goals, 5).await;

        assert_eq!(
            list.lesson_goals.keys().copied().collect::<Vec<_>>(),
            [first.id()],
            "別の生徒の分は入らない"
        );
        let asked = asked.lock().unwrap();
        assert_eq!(asked.len(), 1, "予約ごとに引かず 1 回で引く");
        assert!(asked[0].contains(&first.id()) && asked[0].contains(&second.id()));
        assert!(!asked[0].contains(&others.id()));
    }

    #[tokio::test]
    async fn student_without_bookings_gets_no_lesson_goals() {
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([slot(
            1, COACH, 10,
        )]));
        let list = list_with_goals(bookings, RecordingGoals::default(), 5).await;
        assert!(list.lesson_goals.is_empty());
        assert!(list.lesson_goal_editable_until.is_empty());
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

    /// 一覧に「次までの練習」を添えるユースケースを `now_hour` 時に読む（受講権のない `STUDENT`）。
    async fn list_with_practices(
        bookings: InMemoryBookingRepository,
        practices: RecordingPractices,
        now_hour: u64,
    ) -> MyBookingList {
        let entitlements = InMemoryEntitlementRepository::with_entitlements([]);
        ListMyBookings::new(
            bookings,
            RecordingLookup::default(),
            EntitlementQuotaGate::new(entitlements.clone()),
            EntitlementTrialUsageLookup::new(
                entitlements,
                InMemoryLessonCompletionRepository::default(),
                InMemoryVideoRepository::default(),
            ),
            FixedClock(at(now_hour)),
        )
        .with_practices(practices)
        .execute(STUDENT)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn previous_practice_goes_to_the_next_lesson_and_practices_skip_cancelled_bookings() {
        // 今は 10 時。5 時（開始後・練習あり）→ 20 時（次の回）→ 30 時。40 時はキャンセル済み（練習が残っている）
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([
            slot(1, COACH, 5),
            slot(2, COACH, 20),
            slot(3, COACH, 30),
            slot(4, COACH, 40),
        ]));
        let previous = book(&bookings, STUDENT, 1, 0).await;
        let next = book(&bookings, STUDENT, 2, 0).await;
        let later = book(&bookings, STUDENT, 3, 0).await;
        let cancelled = book(&bookings, STUDENT, 4, 0).await;
        cancel(&bookings, &cancelled, 1).await;
        let practices = practices_of(&[
            (&previous, "サーブのトスを 10 回"),
            (&cancelled, "消えた予約の練習"),
        ]);
        let asked = practices.asked.clone();

        let list = list_with_practices(bookings, practices, 10).await;

        assert_eq!(
            list.practices.keys().copied().collect::<BTreeSet<_>>(),
            BTreeSet::from([previous.id()]),
            "キャンセル済みの予約の練習は載せない"
        );
        assert_eq!(
            list.previous_practices.keys().copied().collect::<Vec<_>>(),
            [next.id()],
            "前回の練習は次の回にだけ載る（その先の回には載らない）"
        );
        let (previous_id, practice) = &list.previous_practices[&next.id()];
        assert_eq!(*previous_id, previous.id());
        assert_eq!(practice.body().as_str(), "サーブのトスを 10 回");
        assert!(!list.previous_practices.contains_key(&later.id()));
        assert_eq!(asked.lock().unwrap().len(), 1, "find_many は 1 回だけ");
    }

    #[tokio::test]
    async fn previous_practice_is_not_shown_when_the_previous_lesson_has_none_even_if_an_older_one_has()
     {
        // 1 時（練習あり）→ 5 時（練習なし・前回の回）→ 20 時（次の回）。さらに前の回の練習は出さない
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([
            slot(1, COACH, 1),
            slot(2, COACH, 5),
            slot(3, COACH, 20),
        ]));
        let older = book(&bookings, STUDENT, 1, 0).await;
        let _previous = book(&bookings, STUDENT, 2, 0).await;
        let next = book(&bookings, STUDENT, 3, 0).await;

        let list = list_with_practices(bookings, practices_of(&[(&older, "古い練習")]), 10).await;

        assert!(
            list.previous_practices.is_empty(),
            "{:?}",
            list.previous_practices
        );
        assert!(!list.previous_practices.contains_key(&next.id()));
        assert!(
            list.practices.contains_key(&older.id()),
            "自分の予約の練習そのものは載る"
        );
    }

    #[tokio::test]
    async fn a_lesson_cancelled_after_its_start_is_skipped_and_the_one_before_it_is_used() {
        // 3 時（練習あり）→ 6 時（開始後にキャンセル・練習あり）→ 20 時（次の回）
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([
            slot(1, COACH, 3),
            slot(2, COACH, 6),
            slot(3, COACH, 20),
        ]));
        let earlier = book(&bookings, STUDENT, 1, 0).await;
        let cancelled_after_start = book(&bookings, STUDENT, 2, 0).await;
        let next = book(&bookings, STUDENT, 3, 0).await;
        cancel(&bookings, &cancelled_after_start, 8).await;

        let list = list_with_practices(
            bookings,
            practices_of(&[
                (&earlier, "三時間目の練習"),
                (&cancelled_after_start, "消えた回"),
            ]),
            10,
        )
        .await;

        let (previous_id, practice) = &list.previous_practices[&next.id()];
        assert_eq!(*previous_id, earlier.id(), "キャンセル済みの回を飛ばす");
        assert_eq!(practice.body().as_str(), "三時間目の練習");
        assert!(!list.practices.contains_key(&cancelled_after_start.id()));
    }

    #[tokio::test]
    async fn previous_practice_is_of_the_same_coach_only() {
        // 別のコーチとの開始後の回（練習あり）は、この生徒の次の回（COACH）の前回にならない
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([
            slot(1, OTHER_COACH, 5),
            slot(2, COACH, 20),
        ]));
        let with_other_coach = book(&bookings, STUDENT, 1, 0).await;
        let _next = book(&bookings, STUDENT, 2, 0).await;

        let list = list_with_practices(
            bookings,
            practices_of(&[(&with_other_coach, "別のコーチの練習")]),
            10,
        )
        .await;

        assert!(list.previous_practices.is_empty());
    }

    #[tokio::test]
    async fn student_without_bookings_gets_no_practices() {
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([slot(
            1, COACH, 10,
        )]));
        let list = list_with_practices(bookings, RecordingPractices::default(), 5).await;
        assert!(list.practices.is_empty());
        assert!(list.previous_practices.is_empty());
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

    fn lateness_of(booking: &Booking, minutes: u32, notified_hour: u64) -> BookingLateness {
        BookingLateness::restore(
            booking.id(),
            LatenessMinutes::new(minutes).unwrap(),
            at(notified_hour),
        )
    }

    fn latenesses_of(items: &[(&Booking, u32)]) -> RecordingLatenesses {
        RecordingLatenesses {
            latenesses: items
                .iter()
                .map(|(b, minutes)| (b.id(), lateness_of(b, *minutes, 1)))
                .collect(),
            ..Default::default()
        }
    }

    /// 予約を確定する（確定済みにするための試験の準備）。
    async fn confirm(bookings: &InMemoryBookingRepository, booking: &Booking, hour: u64) {
        bookings
            .update(booking.id(), |booking, slot| {
                booking.confirm(STUDENT, slot, at(hour))
            })
            .await
            .unwrap();
    }

    /// 一覧に「遅れの知らせ」を添えるユースケースを `now_hour` 時に読む（受講権のない `STUDENT`）。
    async fn list_with_latenesses(
        bookings: InMemoryBookingRepository,
        latenesses: RecordingLatenesses,
        now_hour: u64,
    ) -> MyBookingList {
        let entitlements = InMemoryEntitlementRepository::with_entitlements([]);
        ListMyBookings::new(
            bookings,
            RecordingLookup::default(),
            EntitlementQuotaGate::new(entitlements.clone()),
            EntitlementTrialUsageLookup::new(
                entitlements,
                InMemoryLessonCompletionRepository::default(),
                InMemoryVideoRepository::default(),
            ),
            FixedClock(at(now_hour)),
        )
        .with_latenesses(latenesses)
        .execute(STUDENT)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn latenesses_are_listed_for_active_bookings_only_and_cancelled_ones_are_skipped_even_with_a_row()
     {
        // 今は 10 時。20 時は確定済み・知らせあり、30 時は確定済み・知らせなし、40 時は確定待ち、50 時は確定してからキャンセル（知らせの行が残っている）
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([
            slot(1, COACH, 20),
            slot(2, COACH, 30),
            slot(3, COACH, 40),
            slot(4, COACH, 50),
        ]));
        let notified = book(&bookings, STUDENT, 1, 0).await;
        let quiet = book(&bookings, STUDENT, 2, 0).await;
        let pending = book(&bookings, STUDENT, 3, 0).await;
        let cancelled = book(&bookings, STUDENT, 4, 0).await;
        for booking in [&notified, &quiet, &cancelled] {
            confirm(&bookings, booking, 1).await;
        }
        cancel(&bookings, &cancelled, 5).await;
        let latenesses = latenesses_of(&[(&notified, 15), (&cancelled, 30)]);
        let asked = latenesses.asked.clone();

        let list = list_with_latenesses(bookings, latenesses, 10).await;

        assert_eq!(
            list.latenesses.keys().copied().collect::<Vec<_>>(),
            [notified.id()],
            "知らせた予約だけ。知らせの無い予約・確定待ち・キャンセル済み（行が残っていても）は載せない（I-9）"
        );
        assert_eq!(list.latenesses[&notified.id()].minutes().get(), 15);
        assert_eq!(list.latenesses[&notified.id()].notified_at(), at(1));
        assert!(!list.latenesses.contains_key(&pending.id()));
        assert_eq!(asked.lock().unwrap().len(), 1, "find_many は 1 回だけ");
    }

    #[tokio::test]
    async fn lateness_windows_are_two_hours_before_the_start_until_the_start_for_confirmed_bookings_only()
     {
        // 確定済み（20 時・30 時）だけに境目がある。確定待ち（40 時）・キャンセル済み（50 時）には無い。知らせの有無は問わない
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([
            slot(1, COACH, 20),
            slot(2, COACH, 30),
            slot(3, COACH, 40),
            slot(4, COACH, 50),
        ]));
        let notified = book(&bookings, STUDENT, 1, 0).await;
        let quiet = book(&bookings, STUDENT, 2, 0).await;
        let _pending = book(&bookings, STUDENT, 3, 0).await;
        let cancelled = book(&bookings, STUDENT, 4, 0).await;
        for booking in [&notified, &quiet, &cancelled] {
            confirm(&bookings, booking, 1).await;
        }
        cancel(&bookings, &cancelled, 5).await;

        let list = list_with_latenesses(bookings, latenesses_of(&[(&notified, 5)]), 10).await;

        assert_eq!(
            list.lateness_windows,
            BTreeMap::from([
                (notified.id(), (at(18), at(20))),
                (quiet.id(), (at(28), at(30))),
            ]),
            "始まりは開始の 2 時間前、終わりは開始時刻。確定済みだけ"
        );
    }

    #[tokio::test]
    async fn the_window_is_kept_after_the_start_so_the_app_can_compare_it_with_the_server_time() {
        // 今は 25 時で、20 時の確定済みの予約はもう始まっている。境目はサーバーが今で切らずに返す
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([slot(
            1, COACH, 20,
        )]));
        let started = book(&bookings, STUDENT, 1, 0).await;
        confirm(&bookings, &started, 1).await;

        let list = list_with_latenesses(bookings, latenesses_of(&[(&started, 10)]), 25).await;

        assert_eq!(
            list.lateness_windows,
            BTreeMap::from([(started.id(), (at(18), at(20)))])
        );
        assert!(list.latenesses.contains_key(&started.id()));
    }

    #[tokio::test]
    async fn student_without_bookings_gets_no_latenesses() {
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([slot(
            1, COACH, 10,
        )]));
        let list = list_with_latenesses(bookings, RecordingLatenesses::default(), 5).await;
        assert!(list.latenesses.is_empty());
        assert!(list.lateness_windows.is_empty());
    }

    #[tokio::test]
    async fn the_default_repository_yields_no_latenesses_but_still_the_windows() {
        // `with_latenesses` を呼ばない既定（`NoBookingLatenesses`）でも、一覧は読めて知らせは空。境目は保存先に依らない
        let bookings = InMemoryBookingRepository::new(InMemorySlotRepository::with_slots([slot(
            1, COACH, 20,
        )]));
        let booking = book(&bookings, STUDENT, 1, 0).await;
        confirm(&bookings, &booking, 1).await;

        let list = use_case(bookings, RecordingLookup::default(), 10)
            .execute(STUDENT)
            .await
            .unwrap();

        assert!(list.latenesses.is_empty());
        assert_eq!(
            list.lateness_windows,
            BTreeMap::from([(booking.id(), (at(18), at(20)))])
        );
    }
}
