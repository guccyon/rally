use std::{collections::BTreeSet, time::SystemTime};

use domain::scheduling::{SeriesOccurrence, SeriesOccurrenceOutcome, Slot};

use super::{
    AddToCalendarError, LessonMenuLookup, PublishWeeklySlotsError, SlotRepository,
    WeeklySlotSeriesCommand, weekly_slot_series_command::bind_menu,
};
use crate::{
    analytics::{AnalyticsEvent, AnalyticsSink},
    clock::Clock,
};

/// 毎週のまとめ公開のユースケース（コーチだけが呼ぶ）。
///
/// 確かめる段（[`super::PreviewWeeklySlots`]）と同じ判定を、保存先の排他の中で行い（[`SlotRepository::add_series_to_calendar`]）、
/// 公開できる回（[`SeriesOccurrenceOutcome::Publishable`]）を 1 度に保存する。戻りの Publishable は「保存した」の意味。
/// 保存したら、Publishable の回ごとに行動イベント `slot.published` を 1 回発火する（外した回・公開できなかった回・
/// 0 件のとき・保存の失敗では発火しない）。
pub struct PublishWeeklySlots<S, M, A, C> {
    slots: S,
    lesson_menus: M,
    analytics: A,
    clock: C,
}

impl<S, M, A, C> PublishWeeklySlots<S, M, A, C>
where
    S: SlotRepository,
    M: LessonMenuLookup,
    A: AnalyticsSink,
    C: Clock,
{
    pub fn new(slots: S, lesson_menus: M, analytics: A, clock: C) -> Self {
        Self {
            slots,
            lesson_menus,
            analytics,
            clock,
        }
    }

    /// `excluded` は公開しない週の開始時刻。
    pub async fn execute(
        &self,
        command: WeeklySlotSeriesCommand,
        excluded: BTreeSet<SystemTime>,
    ) -> Result<Vec<SeriesOccurrence>, PublishWeeklySlotsError> {
        let series = command.series()?;
        let menu = command.lesson_menu(&self.lesson_menus).await?;
        let now = self.clock.now();

        let occurrences = self
            .slots
            .add_series_to_calendar(command.coach_id, series.span(), |calendar| {
                series.plan(calendar, now, &excluded, |starts_at, ends_at| {
                    bind_menu(
                        Slot::publish(
                            self.slots.next_id(),
                            command.coach_id,
                            command.sport,
                            starts_at,
                            ends_at,
                            command.capacity,
                        )?,
                        menu.as_ref(),
                    )
                })
            })
            .await
            .map_err(|error| match error {
                AddToCalendarError::Rejected(error) => PublishWeeklySlotsError::Invalid(error),
                AddToCalendarError::Unavailable(error) => {
                    PublishWeeklySlotsError::Unavailable(error)
                }
            })?;

        for occurrence in &occurrences {
            if let SeriesOccurrenceOutcome::Publishable(slot) = &occurrence.outcome {
                self.analytics
                    .emit(AnalyticsEvent::SlotPublished {
                        coach_id: slot.coach_id(),
                        slot_id: slot.id(),
                        starts_at: slot.starts_at(),
                        occurred_at: self.clock.now(),
                    })
                    .await;
            }
        }

        Ok(occurrences)
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, time::Duration, time::SystemTime};

    use domain::{
        catalog::{
            LessonDuration, LessonFormat, LessonMenu, LessonMenuContent, LessonMenuDescription,
            LessonMenuId, LessonMenuName, Sport,
        },
        identity::AccountId,
        scheduling::{
            CoachCalendar, SchedulingError, SeriesOccurrence, SeriesOccurrenceOutcome, Slot,
            SlotCapacity, SlotId,
        },
    };

    use crate::{
        Unavailable,
        analytics::AnalyticsEvent,
        catalog::CatalogLessonMenuLookup,
        in_memory::{
            FixedClock, InMemoryLessonMenuRepository, InMemorySlotRepository,
            RecordingAnalyticsSink,
        },
        scheduling::{
            AddToCalendarError, PreviewWeeklySlots, PublishWeeklySlots, PublishWeeklySlotsError,
            SlotCriteria, SlotRepository, WeeklySlotSeriesCommand,
        },
    };

    type Menus = CatalogLessonMenuLookup<InMemoryLessonMenuRepository>;

    const NOW: SystemTime = SystemTime::UNIX_EPOCH;
    const COACH: AccountId = AccountId::from_u128(7);
    const WEEK_HOURS: u64 = 168;
    /// `COACH` のテニスの公開中の 60 分のメニュー
    const MENU: LessonMenuId = LessonMenuId::from_u128(50);
    /// 別のコーチのテニスの公開中の 60 分のメニュー
    const OTHER_COACH_MENU: LessonMenuId = LessonMenuId::from_u128(53);

    fn at(hour: u64) -> SystemTime {
        NOW + Duration::from_secs(hour * 3600)
    }

    fn menu(id: LessonMenuId, coach_id: AccountId) -> LessonMenu {
        LessonMenu::restore(
            id,
            coach_id,
            LessonMenuContent {
                sport: Sport::Tennis,
                format: LessonFormat::Live(LessonDuration::from_minutes(60).unwrap()),
                name: LessonMenuName::new("フォア改善").unwrap(),
                description: LessonMenuDescription::default(),
            },
            true,
            NOW,
        )
    }

    fn menus() -> Menus {
        CatalogLessonMenuLookup::new(InMemoryLessonMenuRepository::with_menus([
            menu(MENU, COACH),
            menu(OTHER_COACH_MENU, AccountId::from_u128(8)),
        ]))
    }

    /// 試験が中身を見るための道具（保存先と analytics は複製が同じ記録を共有する）。
    struct Fixture {
        publish:
            PublishWeeklySlots<InMemorySlotRepository, Menus, RecordingAnalyticsSink, FixedClock>,
        preview: PreviewWeeklySlots<InMemorySlotRepository, Menus, FixedClock>,
        slots: InMemorySlotRepository,
        analytics: RecordingAnalyticsSink,
    }

    fn fixture(now: SystemTime, existing: impl IntoIterator<Item = Slot>) -> Fixture {
        let slots = InMemorySlotRepository::with_slots(existing);
        let analytics = RecordingAnalyticsSink::default();
        Fixture {
            publish: PublishWeeklySlots::new(
                slots.clone(),
                menus(),
                analytics.clone(),
                FixedClock(now),
            ),
            preview: PreviewWeeklySlots::new(slots.clone(), menus(), FixedClock(now)),
            slots,
            analytics,
        }
    }

    fn existing(id: u128, from: u64, to: u64) -> Slot {
        Slot::publish(
            SlotId::from_u128(id),
            COACH,
            Sport::Tennis,
            at(from),
            at(to),
            SlotCapacity::ONE,
        )
        .unwrap()
    }

    /// 第 1 回が `from`〜`to` 時の `weeks` 回の並び。
    fn command(from: u64, to: u64, weeks: u8) -> WeeklySlotSeriesCommand {
        WeeklySlotSeriesCommand {
            coach_id: COACH,
            sport: Sport::Tennis,
            first_starts_at: at(from),
            first_ends_at: at(to),
            weeks,
            capacity: SlotCapacity::ONE,
            lesson_menu_id: None,
        }
    }

    fn week(first: u64, k: u64) -> SystemTime {
        at(first + WEEK_HOURS * k)
    }

    fn excluding(starts: impl IntoIterator<Item = SystemTime>) -> BTreeSet<SystemTime> {
        starts.into_iter().collect()
    }

    /// outcome の並びを、確かめる段と公開の段で比べられる形にする
    /// （`Publishable` の枠の id は段ごとに払い出すので比べない）。
    fn shape(occurrences: &[SeriesOccurrence]) -> Vec<(SystemTime, SystemTime, String)> {
        occurrences
            .iter()
            .map(|o| {
                let outcome = match &o.outcome {
                    SeriesOccurrenceOutcome::Publishable(_) => "publishable".to_string(),
                    SeriesOccurrenceOutcome::Excluded => "excluded".to_string(),
                    SeriesOccurrenceOutcome::StartsInThePast => "past".to_string(),
                    SeriesOccurrenceOutcome::StartsTooFarAhead => "too_far".to_string(),
                    SeriesOccurrenceOutcome::Overlaps { existing } => {
                        format!("overlaps:{}", existing.as_u128())
                    }
                };
                (o.starts_at, o.ends_at, outcome)
            })
            .collect()
    }

    fn published_slots(occurrences: &[SeriesOccurrence]) -> Vec<Slot> {
        occurrences
            .iter()
            .filter_map(|o| match &o.outcome {
                SeriesOccurrenceOutcome::Publishable(slot) => Some(slot.clone()),
                _ => None,
            })
            .collect()
    }

    fn published_events(sink: &RecordingAnalyticsSink) -> Vec<AnalyticsEvent> {
        sink.events()
    }

    fn label(kind: &str, starts: SystemTime, ends: SystemTime) -> (SystemTime, SystemTime, String) {
        (starts, ends, kind.to_string())
    }

    /// 現在 30 時・第 1 回 10〜11 時・5 回。第 1 回は過去、第 2 回（178 時）は外す、第 3 回（346 時）は
    /// 既存の枠（id 1）と重なり、第 4・5 回は公開できる。
    fn mixed() -> (Fixture, WeeklySlotSeriesCommand, BTreeSet<SystemTime>) {
        let fixture = fixture(at(30), [existing(1, 346, 347)]);
        (fixture, command(10, 11, 5), excluding([week(10, 1)]))
    }

    #[tokio::test]
    async fn same_conditions_give_the_same_outcomes_in_preview_and_publish() {
        let (fixture, command, _) = mixed();

        let previewed = fixture.preview.execute(command.clone()).await.unwrap();
        let published = fixture
            .publish
            .execute(command.clone(), BTreeSet::new())
            .await
            .unwrap();

        assert_eq!(previewed.len(), 5);
        assert_eq!(shape(&previewed), shape(&published));
        assert_eq!(
            shape(&published),
            vec![
                label("past", week(10, 0), week(11, 0)),
                label("publishable", week(10, 1), week(11, 1)),
                label("overlaps:1", week(10, 2), week(11, 2)),
                label("publishable", week(10, 3), week(11, 3)),
                label("publishable", week(10, 4), week(11, 4)),
            ]
        );
    }

    #[tokio::test]
    async fn same_conditions_with_excluded_weeks_give_the_same_outcomes_apart_from_excluded() {
        // 外す週を決めた依頼の公開の結果は、確かめる段（常に全部の回）の外した回だけが違う
        let (fixture, command, excluded) = mixed();

        let previewed = fixture.preview.execute(command.clone()).await.unwrap();
        let published = fixture.publish.execute(command, excluded).await.unwrap();

        let mut expected = shape(&previewed);
        expected[1].2 = "excluded".to_string();
        assert_eq!(shape(&published), expected);
    }

    #[tokio::test]
    async fn preview_saves_nothing_and_emits_nothing() {
        let (fixture, command, _) = mixed();

        fixture.preview.execute(command).await.unwrap();

        assert_eq!(fixture.slots.all(), vec![existing(1, 346, 347)]);
        assert!(published_events(&fixture.analytics).is_empty());
    }

    #[tokio::test]
    async fn emits_slot_published_once_per_publishable_occurrence_only() {
        let (fixture, command, excluded) = mixed();

        let occurrences = fixture.publish.execute(command, excluded).await.unwrap();

        let saved = published_slots(&occurrences);
        assert_eq!(saved.len(), 2, "第 4・5 回だけが公開される");
        assert_eq!(
            saved.iter().map(Slot::starts_at).collect::<Vec<_>>(),
            vec![week(10, 3), week(10, 4)]
        );
        // 保存した枠は既存の枠 + 公開した 2 つだけ（外した回・過去・重なりの回は保存しない）
        let mut all = fixture.slots.all();
        all.sort_by_key(Slot::starts_at);
        assert_eq!(all.len(), 3);
        for slot in &saved {
            assert!(all.contains(slot), "{slot:?}");
        }
        // イベントは Publishable の数だけ。外した回・過去・重なりでは出ない
        let events = published_events(&fixture.analytics);
        assert_eq!(
            events,
            saved
                .iter()
                .map(|slot| AnalyticsEvent::SlotPublished {
                    coach_id: COACH,
                    slot_id: slot.id(),
                    starts_at: slot.starts_at(),
                    occurred_at: at(30),
                })
                .collect::<Vec<_>>()
        );
        assert!(events.iter().all(|e| e.name() == "slot.published"));
    }

    #[tokio::test]
    async fn starts_too_far_ahead_is_not_published_and_does_not_emit() {
        // 開始がちょうど 366 日先の第 1 回は公開でき、第 2・3 回は遠すぎる
        let fixture = fixture(NOW, []);
        let first = 366 * 24;

        let occurrences = fixture
            .publish
            .execute(command(first, first + 1, 3), BTreeSet::new())
            .await
            .unwrap();

        assert_eq!(
            shape(&occurrences)
                .into_iter()
                .map(|(_, _, outcome)| outcome)
                .collect::<Vec<_>>(),
            vec!["publishable", "too_far", "too_far"]
        );
        assert_eq!(fixture.slots.all().len(), 1);
        assert_eq!(published_events(&fixture.analytics).len(), 1);
    }

    #[tokio::test]
    async fn emits_nothing_when_no_occurrence_is_publishable() {
        // 週を 1 つ外し、残りが全部既存の枠と重なる（判定の結果で 0 件。誤りにはならない）
        let fixture = fixture(NOW, [existing(1, 346, 347), existing(2, 514, 515)]);

        let occurrences = fixture
            .publish
            .execute(command(10, 11, 4), excluding([week(10, 0), week(10, 1)]))
            .await
            .unwrap();

        assert_eq!(
            shape(&occurrences)
                .into_iter()
                .map(|(_, _, outcome)| outcome)
                .collect::<Vec<_>>(),
            vec!["excluded", "excluded", "overlaps:1", "overlaps:2"]
        );
        assert_eq!(fixture.slots.all().len(), 2);
        assert!(published_events(&fixture.analytics).is_empty());
    }

    #[tokio::test]
    async fn publishing_the_same_request_twice_overlaps_everything_the_second_time() {
        let fixture = fixture(NOW, []);
        let excluded = excluding([week(10, 1)]);

        let first = fixture
            .publish
            .execute(command(10, 11, 3), excluded.clone())
            .await
            .unwrap();
        let second = fixture
            .publish
            .execute(command(10, 11, 3), excluded)
            .await
            .unwrap();

        assert_eq!(published_slots(&first).len(), 2);
        assert!(published_slots(&second).is_empty());
        assert_eq!(fixture.slots.all().len(), 2, "重複の枠は作られない");
        assert_eq!(published_events(&fixture.analytics).len(), 2);
        assert!(matches!(
            second[1].outcome,
            SeriesOccurrenceOutcome::Excluded
        ));
        assert!(matches!(
            second[0].outcome,
            SeriesOccurrenceOutcome::Overlaps { .. }
        ));
    }

    #[tokio::test]
    async fn excluding_every_week_is_invalid_and_touches_nothing() {
        let fixture = fixture(NOW, [existing(1, 346, 347)]);
        let all = excluding((0..4).map(|k| week(10, k)));

        let result = fixture.publish.execute(command(10, 11, 4), all).await;

        assert!(
            matches!(
                &result,
                Err(PublishWeeklySlotsError::Invalid(
                    SchedulingError::NothingToPublish
                ))
            ),
            "{result:?}"
        );
        assert_eq!(fixture.slots.all(), vec![existing(1, 346, 347)]);
        assert!(published_events(&fixture.analytics).is_empty());
    }

    #[tokio::test]
    async fn excluding_a_time_outside_the_series_is_invalid() {
        let fixture = fixture(NOW, []);

        let result = fixture
            .publish
            .execute(command(10, 11, 3), excluding([at(11)]))
            .await;

        assert!(
            matches!(
                &result,
                Err(PublishWeeklySlotsError::Invalid(
                    SchedulingError::ExcludedOccurrenceNotInSeries
                ))
            ),
            "{result:?}"
        );
        assert!(fixture.slots.all().is_empty());
        assert!(published_events(&fixture.analytics).is_empty());
    }

    #[tokio::test]
    async fn invalid_series_is_rejected_without_saving_or_emitting() {
        let fixture = fixture(NOW, []);

        for (command, expected) in [
            (command(10, 10, 3), SchedulingError::SlotEndsBeforeItStarts),
            (
                command(10, 10 + WEEK_HOURS, 3),
                SchedulingError::SeriesSlotTooLong,
            ),
            (
                command(10, 11, 1),
                SchedulingError::SeriesWeeksOutOfRange { min: 2, max: 12 },
            ),
            (
                command(10, 11, 13),
                SchedulingError::SeriesWeeksOutOfRange { min: 2, max: 12 },
            ),
        ] {
            let result = fixture.publish.execute(command, BTreeSet::new()).await;
            assert!(
                matches!(&result, Err(PublishWeeklySlotsError::Invalid(e)) if *e == expected),
                "{expected:?}: {result:?}"
            );
        }
        assert!(fixture.slots.all().is_empty());
        assert!(published_events(&fixture.analytics).is_empty());
    }

    #[tokio::test]
    async fn publishes_every_occurrence_bound_to_the_lesson_menu() {
        let fixture = fixture(NOW, []);

        let occurrences = fixture
            .publish
            .execute(
                WeeklySlotSeriesCommand {
                    lesson_menu_id: Some(MENU),
                    ..command(10, 11, 3)
                },
                BTreeSet::new(),
            )
            .await
            .unwrap();

        let saved = published_slots(&occurrences);
        assert_eq!(saved.len(), 3);
        assert!(saved.iter().all(|s| s.lesson_menu_id() == Some(MENU)));
    }

    #[tokio::test]
    async fn missing_lesson_menu_is_not_found_and_a_menu_that_does_not_fit_is_invalid() {
        let fixture = fixture(NOW, []);

        let result = fixture
            .publish
            .execute(
                WeeklySlotSeriesCommand {
                    lesson_menu_id: Some(LessonMenuId::from_u128(99)),
                    ..command(10, 11, 3)
                },
                BTreeSet::new(),
            )
            .await;
        assert!(
            matches!(result, Err(PublishWeeklySlotsError::LessonMenuNotFound)),
            "{result:?}"
        );

        let result = fixture
            .publish
            .execute(
                WeeklySlotSeriesCommand {
                    lesson_menu_id: Some(OTHER_COACH_MENU),
                    ..command(10, 11, 3)
                },
                BTreeSet::new(),
            )
            .await;
        assert!(
            matches!(
                &result,
                Err(PublishWeeklySlotsError::Invalid(
                    SchedulingError::LessonMenuOfAnotherCoach
                ))
            ),
            "{result:?}"
        );
        assert!(fixture.slots.all().is_empty());
        assert!(published_events(&fixture.analytics).is_empty());
    }

    /// 保存に必ず失敗する保存先。
    struct BrokenRepository;

    impl SlotRepository for BrokenRepository {
        fn next_id(&self) -> SlotId {
            SlotId::from_u128(1)
        }

        async fn add_to_calendar<F>(&self, _slot: Slot, _add: F) -> Result<(), AddToCalendarError>
        where
            F: FnOnce(&mut CoachCalendar, Slot) -> Result<(), SchedulingError> + Send,
        {
            Err(AddToCalendarError::Unavailable(Unavailable::new(
                "connection refused",
            )))
        }

        async fn add_series_to_calendar<F>(
            &self,
            _coach_id: AccountId,
            _span: (SystemTime, SystemTime),
            _plan: F,
        ) -> Result<Vec<SeriesOccurrence>, AddToCalendarError>
        where
            F: FnOnce(&mut CoachCalendar) -> Result<Vec<SeriesOccurrence>, SchedulingError> + Send,
        {
            Err(AddToCalendarError::Unavailable(Unavailable::new(
                "connection refused",
            )))
        }

        async fn update<F>(
            &self,
            _slot_id: SlotId,
            _update: F,
        ) -> Result<Slot, crate::scheduling::UpdateSlotError>
        where
            F: FnOnce(&mut Slot) -> Result<(), SchedulingError> + Send,
        {
            Err(crate::scheduling::UpdateSlotError::Unavailable(
                Unavailable::new("connection refused"),
            ))
        }

        async fn search(&self, _criteria: &SlotCriteria) -> Result<Vec<Slot>, Unavailable> {
            Err(Unavailable::new("connection refused"))
        }

        async fn slots_of_coach(&self, _coach_id: AccountId) -> Result<Vec<Slot>, Unavailable> {
            Err(Unavailable::new("connection refused"))
        }
    }

    #[tokio::test]
    async fn storage_failure_is_unavailable_and_nothing_is_emitted() {
        let analytics = RecordingAnalyticsSink::default();
        let use_case = PublishWeeklySlots::new(
            BrokenRepository,
            menus(),
            analytics.clone(),
            FixedClock(NOW),
        );

        let result = use_case.execute(command(10, 11, 3), BTreeSet::new()).await;

        assert!(
            matches!(result, Err(PublishWeeklySlotsError::Unavailable(_))),
            "{result:?}"
        );
        assert!(published_events(&analytics).is_empty());
    }
}
