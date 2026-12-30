use std::collections::BTreeSet;

use domain::scheduling::{CoachCalendar, SeriesOccurrence, Slot};

use super::LessonMenuLookup;
use super::{
    PublishWeeklySlotsError, SlotRepository, WeeklySlotSeriesCommand,
    weekly_slot_series_command::bind_menu,
};
use crate::clock::Clock;

/// 毎週のまとめ公開の「確かめる」ユースケース（コーチだけが呼ぶ）。
///
/// 公開の段（[`super::PublishWeeklySlots`]）と同じ判定（[`domain::scheduling::WeeklySlotSeries::plan`]）を、保存せず・
/// 排他も取らずに行い、各回の結果を開始の早い順に返す（外す週は渡さない）。確かめた後に公開するまでに枠が増えれば、
/// 公開の段の結果は変わりうる。
pub struct PreviewWeeklySlots<S, M, C> {
    slots: S,
    lesson_menus: M,
    clock: C,
}

impl<S, M, C> PreviewWeeklySlots<S, M, C>
where
    S: SlotRepository,
    M: LessonMenuLookup,
    C: Clock,
{
    pub fn new(slots: S, lesson_menus: M, clock: C) -> Self {
        Self {
            slots,
            lesson_menus,
            clock,
        }
    }

    pub async fn execute(
        &self,
        command: WeeklySlotSeriesCommand,
    ) -> Result<Vec<SeriesOccurrence>, PublishWeeklySlotsError> {
        let series = command.series()?;
        let menu = command.lesson_menu(&self.lesson_menus).await?;
        let existing = self
            .slots
            .slots_of_coach(command.coach_id)
            .await
            .map_err(PublishWeeklySlotsError::Unavailable)?;
        let mut calendar = CoachCalendar::new(command.coach_id, existing)
            .map_err(|e| PublishWeeklySlotsError::Unavailable(crate::Unavailable::new(e)))?;
        Ok(series.plan(
            &mut calendar,
            self.clock.now(),
            &BTreeSet::new(),
            |starts_at, ends_at| {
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
            },
        )?)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use domain::{
        catalog::{LessonMenuId, Sport},
        identity::AccountId,
        scheduling::{
            CoachCalendar, SchedulingError, SeriesOccurrence, SeriesOccurrenceOutcome, Slot,
            SlotCapacity, SlotId,
        },
    };

    use crate::{
        Unavailable,
        catalog::CatalogLessonMenuLookup,
        in_memory::{FixedClock, InMemoryLessonMenuRepository, InMemorySlotRepository},
        scheduling::{
            AddToCalendarError, PreviewWeeklySlots, PublishWeeklySlotsError, SlotCriteria,
            SlotRepository, WeeklySlotSeriesCommand,
        },
    };

    const NOW: SystemTime = SystemTime::UNIX_EPOCH;
    const COACH: AccountId = AccountId::from_u128(7);
    const WEEK_HOURS: u64 = 168;

    fn at(hour: u64) -> SystemTime {
        NOW + Duration::from_secs(hour * 3600)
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

    fn menus() -> CatalogLessonMenuLookup<InMemoryLessonMenuRepository> {
        CatalogLessonMenuLookup::new(InMemoryLessonMenuRepository::with_menus([]))
    }

    #[tokio::test]
    async fn gives_one_outcome_per_week_in_start_order_and_saves_nothing() {
        // 現在 30 時・第 1 回 10〜11 時・4 回: 過去 / 公開できる / 既存の枠（id 1）と重なる / 公開できる
        let slots = InMemorySlotRepository::with_slots([existing(
            1,
            10 + 2 * WEEK_HOURS,
            11 + 2 * WEEK_HOURS,
        )]);
        let use_case = PreviewWeeklySlots::new(slots.clone(), menus(), FixedClock(at(30)));

        let occurrences = use_case.execute(command(10, 11, 4)).await.unwrap();

        let starts: Vec<_> = occurrences.iter().map(|o| o.starts_at).collect();
        assert_eq!(
            starts,
            (0..4).map(|k| at(10 + WEEK_HOURS * k)).collect::<Vec<_>>()
        );
        assert!(matches!(
            occurrences[0].outcome,
            SeriesOccurrenceOutcome::StartsInThePast
        ));
        assert!(matches!(
            &occurrences[1].outcome,
            SeriesOccurrenceOutcome::Publishable(slot) if slot.starts_at() == at(10 + WEEK_HOURS)
        ));
        assert!(matches!(
            occurrences[2].outcome,
            SeriesOccurrenceOutcome::Overlaps { existing } if existing == SlotId::from_u128(1)
        ));
        assert!(matches!(
            occurrences[3].outcome,
            SeriesOccurrenceOutcome::Publishable(_)
        ));
        assert_eq!(slots.all().len(), 1, "確かめるだけで何も保存しない");
    }

    #[tokio::test]
    async fn weeks_all_overlapping_is_ok_with_nothing_publishable() {
        let slots = InMemorySlotRepository::with_slots([
            existing(1, 10, 11),
            existing(2, 10 + WEEK_HOURS, 11 + WEEK_HOURS),
        ]);
        let use_case = PreviewWeeklySlots::new(slots, menus(), FixedClock(NOW));

        let occurrences = use_case.execute(command(10, 11, 2)).await.unwrap();

        assert!(
            occurrences
                .iter()
                .all(|o| matches!(o.outcome, SeriesOccurrenceOutcome::Overlaps { .. }))
        );
    }

    #[tokio::test]
    async fn invalid_series_and_missing_menu_are_rejected() {
        let use_case =
            PreviewWeeklySlots::new(InMemorySlotRepository::default(), menus(), FixedClock(NOW));

        let result = use_case.execute(command(10, 11, 1)).await;
        assert!(
            matches!(
                &result,
                Err(PublishWeeklySlotsError::Invalid(
                    SchedulingError::SeriesWeeksOutOfRange { min: 2, max: 12 }
                ))
            ),
            "{result:?}"
        );
        let result = use_case
            .execute(WeeklySlotSeriesCommand {
                lesson_menu_id: Some(LessonMenuId::from_u128(99)),
                ..command(10, 11, 3)
            })
            .await;
        assert!(
            matches!(result, Err(PublishWeeklySlotsError::LessonMenuNotFound)),
            "{result:?}"
        );
    }

    /// 読み取りに必ず失敗する保存先。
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
    async fn unreadable_calendar_is_unavailable_not_an_empty_preview() {
        let use_case = PreviewWeeklySlots::new(BrokenRepository, menus(), FixedClock(NOW));

        let result = use_case.execute(command(10, 11, 3)).await;

        assert!(
            matches!(result, Err(PublishWeeklySlotsError::Unavailable(_))),
            "{result:?}"
        );
    }
}
