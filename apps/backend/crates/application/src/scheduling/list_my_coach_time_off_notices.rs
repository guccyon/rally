use domain::{
    identity::AccountId,
    scheduling::{BookingPeriod, CoachTimeOffMessage},
};

use super::{CoachTimeOffNoticeOverview, CoachTimeOffNoticeRepository, calendar_day};
use crate::{Unavailable, clock::Clock};

/// コーチが自分の終わっていない休みの予告を見るユースケース（admin-web の `listMyCoachTimeOffNotices`）。始まりの早い順に、
/// 画面が送る前に確かめるための入力の境目（今日・今日 + 365 日の日付（日本時間。[`calendar_day`]）・31 日・100 字）を添える。
pub struct ListMyCoachTimeOffNotices<R, C> {
    notices: R,
    clock: C,
}

impl<R, C> ListMyCoachTimeOffNotices<R, C>
where
    R: CoachTimeOffNoticeRepository,
    C: Clock,
{
    pub fn new(notices: R, clock: C) -> Self {
        Self { notices, clock }
    }

    pub async fn execute(
        &self,
        coach: AccountId,
    ) -> Result<CoachTimeOffNoticeOverview, Unavailable> {
        let now = self.clock.now();
        let notices = self.notices.list_active(coach, now).await?;
        let (earliest_starts_on, latest_starts_on) = calendar_day::time_off_start_range(now);
        Ok(CoachTimeOffNoticeOverview {
            notices,
            earliest_starts_on,
            latest_starts_on,
            max_days: BookingPeriod::MAX_DAYS,
            max_message_length: CoachTimeOffMessage::MAX_CHARS,
        })
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;
    use crate::{
        in_memory::InMemoryCoachTimeOffNoticeRepository,
        scheduling::{calendar_day, coach_time_off_test_support::*},
    };

    async fn list(
        repo: &InMemoryCoachTimeOffNoticeRepository,
        today: time::Date,
    ) -> CoachTimeOffNoticeOverview {
        ListMyCoachTimeOffNotices::new(repo.clone(), clock_on(today))
            .execute(COACH)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn lists_only_unfinished_notices_of_the_coach_earliest_start_first() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        seed(&repo, COACH, 1, jan(1), jan(25), jan(28)).await; // これから
        seed(&repo, COACH, 2, jan(1), jan(15), jan(20)).await; // 17 日にはお休み中
        seed(&repo, COACH, 3, jan(1), jan(5), jan(9)).await; // 終わった
        seed(&repo, OTHER_COACH, 4, jan(1), jan(16), jan(18)).await; // ほかのコーチ

        let overview = list(&repo, jan(17)).await;
        let ids: Vec<u128> = overview.notices.iter().map(|n| n.id().as_u128()).collect();
        assert_eq!(ids, vec![2, 1]);
    }

    #[tokio::test]
    async fn a_notice_ending_at_midnight_today_is_gone_and_the_day_before_it_is_still_there() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        seed(&repo, COACH, 1, jan(1), jan(15), jan(20)).await; // 21 日 0 時に終わる
        assert_eq!(list(&repo, jan(20)).await.notices.len(), 1);
        assert_eq!(list(&repo, jan(21)).await.notices.len(), 0);
    }

    #[tokio::test]
    async fn an_empty_list_is_fine_and_carries_the_input_bounds_as_dates() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        let overview = list(&repo, jan(10)).await;
        assert!(overview.notices.is_empty());
        assert_eq!(overview.earliest_starts_on, jan(10));
        assert_eq!(overview.latest_starts_on, jan(10) + Duration::days(365));
        assert_eq!(overview.max_days, 31);
        assert_eq!(overview.max_message_length, 100);
    }

    #[tokio::test]
    async fn today_is_the_japan_time_date_not_the_utc_one() {
        // 日本時間 1 月 11 日の 0 時 30 分 = UTC では 1 月 10 日の 15 時 30 分
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        let clock = crate::in_memory::FixedClock(
            calendar_day::start(jan(11)) + std::time::Duration::from_secs(30 * 60),
        );
        let overview = ListMyCoachTimeOffNotices::new(repo, clock)
            .execute(COACH)
            .await
            .unwrap();
        assert_eq!(overview.earliest_starts_on, jan(11));
    }
}
