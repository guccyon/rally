use std::{collections::BTreeSet, time::SystemTime};

use domain::{
    catalog::{LessonMenu, LessonMenuId, Sport},
    identity::AccountId,
    scheduling::{SchedulingError, SeriesWeeks, SlotCapacity, WeeklySlotSeries},
};

use super::{LessonMenuLookup, PublishWeeklySlotsError};

/// 毎週のまとめ公開（確かめる・公開する）の入力。`coach_id` は認証したコーチのアカウント（役割の確認は境界が行う）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeeklySlotSeriesCommand {
    pub coach_id: AccountId,
    pub sport: Sport,
    /// 第 1 回の開始
    pub first_starts_at: SystemTime,
    /// 第 1 回の終了
    pub first_ends_at: SystemTime,
    /// 回数（1〜の範囲は [`SeriesWeeks`] が決める。範囲外は [`SchedulingError`] で Invalid）
    pub weeks: u8,
    pub capacity: SlotCapacity,
    /// 枠に結びつけるレッスンメニュー（任意）
    pub lesson_menu_id: Option<LessonMenuId>,
}

impl WeeklySlotSeriesCommand {
    /// 入力から domain の並びを作る（条件の誤りは [`PublishWeeklySlotsError::Invalid`]）。
    pub(super) fn series(&self) -> Result<WeeklySlotSeries, PublishWeeklySlotsError> {
        let weeks = SeriesWeeks::new(self.weeks)?;
        Ok(WeeklySlotSeries::new(
            self.coach_id,
            self.sport,
            self.first_starts_at,
            self.first_ends_at,
            weeks,
            self.capacity,
            self.lesson_menu_id,
        )?)
    }

    /// 結びつけるレッスンメニューを catalog から読む（指定がなければ `None`。なければ
    /// [`PublishWeeklySlotsError::LessonMenuNotFound`]）。
    pub(super) async fn lesson_menu(
        &self,
        lookup: &impl LessonMenuLookup,
    ) -> Result<Option<LessonMenu>, PublishWeeklySlotsError> {
        let Some(id) = self.lesson_menu_id else {
            return Ok(None);
        };
        let mut menus = lookup
            .find_lesson_menus(&BTreeSet::from([id]))
            .await
            .map_err(PublishWeeklySlotsError::Unavailable)?;
        menus
            .remove(&id)
            .map(Some)
            .ok_or(PublishWeeklySlotsError::LessonMenuNotFound)
    }
}

/// 回の枠をメニューに結びつける（メニューが無ければそのまま）。
pub(super) fn bind_menu(
    slot: domain::scheduling::Slot,
    menu: Option<&LessonMenu>,
) -> Result<domain::scheduling::Slot, SchedulingError> {
    match menu {
        None => Ok(slot),
        Some(menu) => slot.with_lesson_menu(menu),
    }
}
