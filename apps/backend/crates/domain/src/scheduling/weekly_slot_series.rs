use std::{
    collections::BTreeSet,
    time::{Duration, SystemTime},
};

use super::{
    CoachCalendar, SchedulingError, SeriesOccurrence, SeriesOccurrenceOutcome, SeriesWeeks, Slot,
    SlotCapacity,
};
use crate::{
    catalog::{LessonMenuId, Sport},
    identity::AccountId,
};

const WEEK: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// 毎週のまとめ公開の並び（同じ曜日・時刻の枠を、第 1 回から 7×24 時間おきに `weeks` 回）。
///
/// どの回が公開できるかの判定は [`WeeklySlotSeries::plan`] の 1 か所（確かめる段と公開する段が共に使う）。
/// 168 時間おきで同じ時刻になるのは、日本時間に夏時間がないため（docs/adr/0021）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeeklySlotSeries {
    coach_id: AccountId,
    sport: Sport,
    first_starts_at: SystemTime,
    first_ends_at: SystemTime,
    weeks: SeriesWeeks,
    capacity: SlotCapacity,
    lesson_menu_id: Option<LessonMenuId>,
}

impl WeeklySlotSeries {
    /// 並びを作る。開始が終了より前でなければ [`SchedulingError::SlotEndsBeforeItStarts`]、
    /// 1 回の長さが 7 日以上なら [`SchedulingError::SeriesSlotTooLong`]。
    pub fn new(
        coach_id: AccountId,
        sport: Sport,
        first_starts_at: SystemTime,
        first_ends_at: SystemTime,
        weeks: SeriesWeeks,
        capacity: SlotCapacity,
        lesson_menu_id: Option<LessonMenuId>,
    ) -> Result<Self, SchedulingError> {
        if first_starts_at >= first_ends_at {
            return Err(SchedulingError::SlotEndsBeforeItStarts);
        }
        // 開始 < 終了なので差は正。7 日以上は次の回と重なる
        let too_long = first_ends_at
            .duration_since(first_starts_at)
            .is_ok_and(|length| length >= WEEK);
        if too_long {
            return Err(SchedulingError::SeriesSlotTooLong);
        }
        Ok(Self {
            coach_id,
            sport,
            first_starts_at,
            first_ends_at,
            weeks,
            capacity,
            lesson_menu_id,
        })
    }

    /// 各回の（開始, 終了）。第 k 回 = 第 1 回 + k×7×24 時間。開始の早い順に `weeks` 件。
    pub fn occurrences(&self) -> Vec<(SystemTime, SystemTime)> {
        (0..u32::from(self.weeks.value()))
            .map(|k| {
                let shift = WEEK * k;
                (self.first_starts_at + shift, self.first_ends_at + shift)
            })
            .collect()
    }

    /// 第 1 回の開始から最後の回の終了まで（カレンダーを読む範囲）。
    pub fn span(&self) -> (SystemTime, SystemTime) {
        let last = u32::from(self.weeks.value()) - 1;
        (self.first_starts_at, self.first_ends_at + WEEK * last)
    }

    /// 確かめる段と公開する段の共通の判定。`excluded` は並びの回の開始時刻だけ（違えば誤り）。
    ///
    /// 判定の前に依頼ごとの誤りを返す: `excluded` に並びに無い時刻 → [`SchedulingError::ExcludedOccurrenceNotInSeries`]、
    /// 次に `excluded` が全部の回 → [`SchedulingError::NothingToPublish`]（この順。カレンダーに触らない）。
    /// 回ごとに 外した → 過去 → 遠すぎ → 重なり の順で、1 回に理由は 1 つ。通った回は `calendar` に入る。
    /// `make_slot` の誤りと、重なり以外の誤りは `Err`。公開できる回が 0 件でも `Ok`。
    pub fn plan(
        &self,
        calendar: &mut CoachCalendar,
        now: SystemTime,
        excluded: &BTreeSet<SystemTime>,
        mut make_slot: impl FnMut(SystemTime, SystemTime) -> Result<Slot, SchedulingError>,
    ) -> Result<Vec<SeriesOccurrence>, SchedulingError> {
        let occurrences = self.occurrences();
        let starts: BTreeSet<SystemTime> = occurrences
            .iter()
            .map(|(starts_at, _)| *starts_at)
            .collect();
        if !excluded.is_subset(&starts) {
            return Err(SchedulingError::ExcludedOccurrenceNotInSeries);
        }
        if excluded.len() == occurrences.len() {
            return Err(SchedulingError::NothingToPublish);
        }
        occurrences
            .into_iter()
            .map(|(starts_at, ends_at)| {
                let outcome = if excluded.contains(&starts_at) {
                    SeriesOccurrenceOutcome::Excluded
                } else {
                    let slot = make_slot(starts_at, ends_at)?;
                    if slot.ensure_starts_after(now).is_err() {
                        SeriesOccurrenceOutcome::StartsInThePast
                    } else if slot.ensure_starts_within(now).is_err() {
                        SeriesOccurrenceOutcome::StartsTooFarAhead
                    } else {
                        match calendar.publish(slot.clone()) {
                            Ok(()) => SeriesOccurrenceOutcome::Publishable(slot),
                            Err(SchedulingError::SlotOverlaps { existing }) => {
                                SeriesOccurrenceOutcome::Overlaps { existing }
                            }
                            Err(other) => return Err(other),
                        }
                    }
                };
                Ok(SeriesOccurrence {
                    starts_at,
                    ends_at,
                    outcome,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::scheduling::{SeriesOccurrenceOutcome, SlotId, SlotStatus};

    const COACH: AccountId = AccountId::from_u128(1);
    const WEEK_HOURS: u64 = 168;

    fn at(hour: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(hour * 3600)
    }

    fn series_of(start: u64, end: u64, weeks: u8) -> WeeklySlotSeries {
        WeeklySlotSeries::new(
            COACH,
            Sport::Tennis,
            at(start),
            at(end),
            SeriesWeeks::new(weeks).unwrap(),
            SlotCapacity::ONE,
            None,
        )
        .unwrap()
    }

    /// 第 1 回が 2000〜2001 時の `weeks` 回の並び（第 k 回の開始は 2000 + 168k）。
    fn series(weeks: u8) -> WeeklySlotSeries {
        series_of(2000, 2001, weeks)
    }

    /// 並びの第 k 回の開始（時）。
    fn start_of(k: u64) -> u64 {
        2000 + WEEK_HOURS * k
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

    fn calendar_of(slots: impl IntoIterator<Item = Slot>) -> CoachCalendar {
        CoachCalendar::new(COACH, slots).unwrap()
    }

    /// 100 から順に id を払い出す make_slot（既存の `Slot::publish` で作る）。
    fn slot_maker() -> impl FnMut(SystemTime, SystemTime) -> Result<Slot, SchedulingError> {
        let mut next = 100_u128;
        move |starts_at, ends_at| {
            next += 1;
            Slot::publish(
                SlotId::from_u128(next - 1),
                COACH,
                Sport::Tennis,
                starts_at,
                ends_at,
                SlotCapacity::ONE,
            )
        }
    }

    fn excluded_of(hours: &[u64]) -> BTreeSet<SystemTime> {
        hours.iter().map(|h| at(*h)).collect()
    }

    /// 回ごとの結果だけを取り出す（`Publishable` は中身を問わず目印に）。
    fn kinds(plan: &[SeriesOccurrence]) -> Vec<&'static str> {
        plan.iter()
            .map(|o| match o.outcome {
                SeriesOccurrenceOutcome::Publishable(_) => "publishable",
                SeriesOccurrenceOutcome::Excluded => "excluded",
                SeriesOccurrenceOutcome::StartsInThePast => "past",
                SeriesOccurrenceOutcome::StartsTooFarAhead => "far",
                SeriesOccurrenceOutcome::Overlaps { .. } => "overlaps",
            })
            .collect()
    }

    // ---- new ----

    #[test]
    fn new_rejects_start_not_before_end() {
        for (start, end) in [(2000, 2000), (2001, 2000)] {
            assert_eq!(
                WeeklySlotSeries::new(
                    COACH,
                    Sport::Tennis,
                    at(start),
                    at(end),
                    SeriesWeeks::new(4).unwrap(),
                    SlotCapacity::ONE,
                    None,
                ),
                Err(SchedulingError::SlotEndsBeforeItStarts)
            );
        }
    }

    #[test]
    fn new_rejects_a_slot_of_seven_days_or_more_and_accepts_just_under() {
        for end in [2000 + WEEK_HOURS, 2000 + WEEK_HOURS + 1, 2000 + 24 * 30] {
            assert_eq!(
                WeeklySlotSeries::new(
                    COACH,
                    Sport::Tennis,
                    at(2000),
                    at(end),
                    SeriesWeeks::new(4).unwrap(),
                    SlotCapacity::ONE,
                    None,
                ),
                Err(SchedulingError::SeriesSlotTooLong)
            );
        }
        // 7 日より 1 秒短ければ通る
        assert!(
            WeeklySlotSeries::new(
                COACH,
                Sport::Tennis,
                at(2000),
                at(2000 + WEEK_HOURS) - Duration::from_secs(1),
                SeriesWeeks::new(4).unwrap(),
                SlotCapacity::ONE,
                None,
            )
            .is_ok()
        );
    }

    // ---- occurrences・span ----

    #[test]
    fn occurrences_are_every_168_hours_and_weeks_long() {
        for weeks in [2_u8, 5, 12] {
            let occurrences = series(weeks).occurrences();
            assert_eq!(occurrences.len(), usize::from(weeks));
            for (k, (starts_at, ends_at)) in occurrences.iter().enumerate() {
                let k = k as u64;
                assert_eq!(*starts_at, at(start_of(k)));
                assert_eq!(*ends_at, at(start_of(k) + 1));
            }
        }
    }

    #[test]
    fn span_runs_from_the_first_start_to_the_last_end() {
        assert_eq!(series(4).span(), (at(2000), at(start_of(3) + 1)));
        assert_eq!(series(2).span(), (at(2000), at(start_of(1) + 1)));
    }

    // ---- plan: 回ごとの結果 ----

    #[test]
    fn plan_makes_every_occurrence_publishable_and_puts_them_in_the_calendar() {
        let mut calendar = calendar_of([]);
        let plan = series(3)
            .plan(&mut calendar, at(1000), &BTreeSet::new(), slot_maker())
            .unwrap();
        assert_eq!(kinds(&plan), ["publishable"; 3]);
        assert_eq!(calendar.slots().len(), 3);
        for (k, occurrence) in plan.iter().enumerate() {
            let k = k as u64;
            assert_eq!(occurrence.starts_at, at(start_of(k)));
            assert_eq!(occurrence.ends_at, at(start_of(k) + 1));
            let SeriesOccurrenceOutcome::Publishable(slot) = &occurrence.outcome else {
                panic!("publishable のはず: {occurrence:?}");
            };
            assert_eq!(slot.starts_at(), at(start_of(k)));
            assert_eq!(slot.ends_at(), at(start_of(k) + 1));
            assert_eq!(slot.status(), SlotStatus::Open);
            assert!(calendar.slots().contains(slot));
        }
    }

    #[test]
    fn plan_excludes_the_given_weeks_without_calling_make_slot() {
        let mut calendar = calendar_of([]);
        let mut made = 0;
        let mut make = slot_maker();
        let plan = series(3)
            .plan(
                &mut calendar,
                at(1000),
                &excluded_of(&[start_of(1)]),
                |s, e| {
                    made += 1;
                    make(s, e)
                },
            )
            .unwrap();
        assert_eq!(kinds(&plan), ["publishable", "excluded", "publishable"]);
        assert_eq!(made, 2);
        assert_eq!(calendar.slots().len(), 2);
        // 外した回も開始・終了は並びのとおりに載る
        assert_eq!(plan[1].starts_at, at(start_of(1)));
        assert_eq!(plan[1].ends_at, at(start_of(1) + 1));
    }

    #[test]
    fn plan_marks_occurrences_starting_at_or_before_now_as_past() {
        // 第 1 回は過去、第 2 回の開始ちょうどが「現在」（ちょうど現在も過去）、第 3 回は先
        let mut calendar = calendar_of([]);
        let plan = series(3)
            .plan(
                &mut calendar,
                at(start_of(1)),
                &BTreeSet::new(),
                slot_maker(),
            )
            .unwrap();
        assert_eq!(kinds(&plan), ["past", "past", "publishable"]);
        assert_eq!(calendar.slots().len(), 1);
    }

    #[test]
    fn plan_marks_occurrences_beyond_366_days_as_too_far_ahead() {
        // now から 366 日（8784 時間）ちょうどの開始は公開できる。それより先は遠すぎる
        let series = series_of(10_000, 10_001, 3);
        let now = at(10_000 + WEEK_HOURS - 366 * 24);
        let mut calendar = calendar_of([]);
        let plan = series
            .plan(&mut calendar, now, &BTreeSet::new(), slot_maker())
            .unwrap();
        assert_eq!(kinds(&plan), ["publishable", "publishable", "far"]);
        assert_eq!(calendar.slots().len(), 2);
    }

    #[test]
    fn plan_reports_the_existing_slot_an_occurrence_overlaps() {
        // 第 2 回（2168〜2169）に半分かかる既存の枠 id=99 と、第 3 回に重なる既存の枠 id=98
        let mut calendar = calendar_of([
            existing(99, start_of(1) - 1, start_of(1) + 1),
            existing(98, start_of(2), start_of(2) + 5),
        ]);
        let plan = series(4)
            .plan(&mut calendar, at(1000), &BTreeSet::new(), slot_maker())
            .unwrap();
        assert_eq!(
            kinds(&plan),
            ["publishable", "overlaps", "overlaps", "publishable"]
        );
        assert_eq!(
            plan[1].outcome,
            SeriesOccurrenceOutcome::Overlaps {
                existing: SlotId::from_u128(99)
            }
        );
        assert_eq!(
            plan[2].outcome,
            SeriesOccurrenceOutcome::Overlaps {
                existing: SlotId::from_u128(98)
            }
        );
        // 重なった回はカレンダーに入らない
        assert_eq!(calendar.slots().len(), 4);
    }

    #[test]
    fn plan_gives_the_earlier_reason_when_two_reasons_apply() {
        // 外した回が過去でもある → 外した
        let mut calendar = calendar_of([]);
        let plan = series(3)
            .plan(
                &mut calendar,
                at(start_of(0) + 1),
                &excluded_of(&[start_of(0)]),
                slot_maker(),
            )
            .unwrap();
        assert_eq!(kinds(&plan), ["excluded", "publishable", "publishable"]);

        // 外した回が既存の枠と重なってもいる → 外した
        let mut calendar = calendar_of([existing(99, start_of(1), start_of(1) + 1)]);
        let plan = series(3)
            .plan(
                &mut calendar,
                at(1000),
                &excluded_of(&[start_of(1)]),
                slot_maker(),
            )
            .unwrap();
        assert_eq!(kinds(&plan), ["publishable", "excluded", "publishable"]);

        // 過去で、既存の枠とも重なる → 過去
        let mut calendar = calendar_of([existing(99, start_of(0), start_of(0) + 1)]);
        let plan = series(3)
            .plan(
                &mut calendar,
                at(start_of(0)),
                &BTreeSet::new(),
                slot_maker(),
            )
            .unwrap();
        assert_eq!(kinds(&plan), ["past", "publishable", "publishable"]);

        // 遠すぎて、既存の枠とも重なる → 遠すぎ
        let series = series_of(10_000, 10_001, 2);
        let mut calendar =
            calendar_of([existing(99, 10_000 + WEEK_HOURS, 10_000 + WEEK_HOURS + 1)]);
        let now = at(10_000 - 366 * 24);
        let plan = series
            .plan(&mut calendar, now, &BTreeSet::new(), slot_maker())
            .unwrap();
        assert_eq!(kinds(&plan), ["publishable", "far"]);
    }

    // ---- plan: 依頼ごとの誤り ----

    #[test]
    fn plan_rejects_excluding_every_week_and_leaves_the_calendar_alone() {
        let before = calendar_of([existing(99, 1, 2)]);
        let mut calendar = before.clone();
        let mut made = 0;
        let all = excluded_of(&[start_of(0), start_of(1), start_of(2)]);
        assert_eq!(
            series(3).plan(&mut calendar, at(1000), &all, |_, _| {
                made += 1;
                Err(SchedulingError::SlotEndsBeforeItStarts)
            }),
            Err(SchedulingError::NothingToPublish)
        );
        assert_eq!(made, 0);
        assert_eq!(calendar, before);
    }

    #[test]
    fn plan_rejects_a_time_that_is_not_in_the_series_and_leaves_the_calendar_alone() {
        let before = calendar_of([existing(99, 1, 2)]);
        // 並びの回の開始から少しずれた時刻・並びの外の週・終了の時刻
        for stray in [start_of(1) + 1, start_of(3), start_of(0) + 1, 5] {
            let mut calendar = before.clone();
            assert_eq!(
                series(3).plan(
                    &mut calendar,
                    at(1000),
                    &excluded_of(&[stray]),
                    slot_maker()
                ),
                Err(SchedulingError::ExcludedOccurrenceNotInSeries)
            );
            assert_eq!(calendar, before);
        }
    }

    #[test]
    fn plan_reports_the_stray_time_before_nothing_to_publish() {
        // 件数は weeks と同じ 3 件だが、1 件は並びに無い → ExcludedOccurrenceNotInSeries
        let before = calendar_of([]);
        let mut calendar = before.clone();
        assert_eq!(
            series(3).plan(
                &mut calendar,
                at(1000),
                &excluded_of(&[start_of(0), start_of(1), start_of(2) + 1]),
                slot_maker()
            ),
            Err(SchedulingError::ExcludedOccurrenceNotInSeries)
        );
        assert_eq!(calendar, before);

        // 全部の回に並びに無い時刻も足した → 同じく ExcludedOccurrenceNotInSeries
        let mut calendar = before.clone();
        assert_eq!(
            series(3).plan(
                &mut calendar,
                at(1000),
                &excluded_of(&[start_of(0), start_of(1), start_of(2), 5]),
                slot_maker()
            ),
            Err(SchedulingError::ExcludedOccurrenceNotInSeries)
        );
        assert_eq!(calendar, before);
    }

    // ---- plan: 二重送信・全部重なる ----

    #[test]
    fn second_submission_with_the_same_conditions_overlaps_every_week_that_was_not_excluded() {
        let series = series(4);
        let excluded = excluded_of(&[start_of(1)]);
        let mut calendar = calendar_of([]);
        let first = series
            .plan(&mut calendar, at(1000), &excluded, slot_maker())
            .unwrap();
        assert_eq!(
            kinds(&first),
            ["publishable", "excluded", "publishable", "publishable"]
        );
        let ids: Vec<SlotId> = first
            .iter()
            .filter_map(|o| match &o.outcome {
                SeriesOccurrenceOutcome::Publishable(slot) => Some(slot.id()),
                _ => None,
            })
            .collect();

        // 1 回目の Publishable が入ったカレンダーを読み直して、同じ条件・同じ excluded でもう一度
        let mut calendar = calendar_of(calendar.slots().to_vec());
        let second = series
            .plan(&mut calendar, at(1000), &excluded, slot_maker())
            .unwrap();
        assert_eq!(
            kinds(&second),
            ["overlaps", "excluded", "overlaps", "overlaps"]
        );
        assert_eq!(
            [&second[0], &second[2], &second[3]].map(|o| o.outcome.clone()),
            ids.map_overlaps()
        );
        assert_eq!(calendar.slots().len(), 3);
    }

    #[test]
    fn plan_is_ok_with_no_publishable_when_every_week_overlaps() {
        let mut calendar = calendar_of([
            existing(91, start_of(0), start_of(0) + 1),
            existing(92, start_of(1), start_of(1) + 1),
            existing(93, start_of(2), start_of(2) + 1),
        ]);
        let before = calendar.clone();
        let plan = series(3)
            .plan(&mut calendar, at(1000), &BTreeSet::new(), slot_maker())
            .unwrap();
        assert_eq!(kinds(&plan), ["overlaps"; 3]);
        assert_eq!(calendar, before);
    }

    #[test]
    fn plan_is_ok_with_no_publishable_when_every_week_is_in_the_past() {
        let mut calendar = calendar_of([]);
        let plan = series(2)
            .plan(&mut calendar, at(100_000), &BTreeSet::new(), slot_maker())
            .unwrap();
        assert_eq!(kinds(&plan), ["past"; 2]);
        assert!(calendar.slots().is_empty());
    }

    // ---- plan: 誤りの引き継ぎ ----

    #[test]
    fn plan_returns_the_error_make_slot_returns() {
        let mut calendar = calendar_of([]);
        let mut calls = 0;
        let mut make = slot_maker();
        let result = series(3).plan(&mut calendar, at(1000), &BTreeSet::new(), |s, e| {
            calls += 1;
            if calls == 2 {
                Err(SchedulingError::SlotStatusMismatchesSeats {
                    status: SlotStatus::Open,
                })
            } else {
                make(s, e)
            }
        });
        assert_eq!(
            result,
            Err(SchedulingError::SlotStatusMismatchesSeats {
                status: SlotStatus::Open
            })
        );
    }

    #[test]
    fn plan_returns_the_calendar_error_that_is_not_an_overlap() {
        // 別のコーチの枠を作る make_slot → カレンダーの SlotOfAnotherCoach が Err のまま返る
        let mut calendar = calendar_of([]);
        let result = series(2).plan(&mut calendar, at(1000), &BTreeSet::new(), |s, e| {
            Slot::publish(
                SlotId::from_u128(1),
                AccountId::from_u128(2),
                Sport::Tennis,
                s,
                e,
                SlotCapacity::ONE,
            )
        });
        assert_eq!(result, Err(SchedulingError::SlotOfAnotherCoach));
    }

    /// 二重送信の試験で、1 回目に作った枠の id を Overlaps の並びに直す。
    trait MapOverlaps {
        fn map_overlaps(self) -> [SeriesOccurrenceOutcome; 3];
    }

    impl MapOverlaps for Vec<SlotId> {
        fn map_overlaps(self) -> [SeriesOccurrenceOutcome; 3] {
            let [a, b, c] = <[SlotId; 3]>::try_from(self).unwrap();
            [a, b, c].map(|existing| SeriesOccurrenceOutcome::Overlaps { existing })
        }
    }
}
