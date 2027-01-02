use domain::{identity::AccountId, scheduling::CoachTimeOffNotice};

use super::{
    CoachTimeOffNoticeRepository, SaveCoachTimeOffNoticeCommand, SaveCoachTimeOffNoticeError,
    TimeOffChange, calendar_day, coach_time_off_notice_id_uuid,
};
use crate::clock::Clock;

/// コーチが自分の休みの予告を残すユースケース（admin-web の `createMyCoachTimeOffNotice`）。日付（日本時間）から期間への
/// 変換と今日の境目は [`calendar_day`]、規則（今日〜1 年先・1〜31 日・重ならない・ひとこと 100 字）は domain の
/// [`CoachTimeOffNotice::create`]。重なりは保存先の中（コーチごとに直列）で、保存済みの予告と比べて確かめる。
pub struct CreateMyCoachTimeOffNotice<R, C> {
    notices: R,
    clock: C,
}

impl<R, C> CreateMyCoachTimeOffNotice<R, C>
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
        command: SaveCoachTimeOffNoticeCommand,
    ) -> Result<CoachTimeOffNotice, SaveCoachTimeOffNoticeError> {
        let period = command.period()?;
        let message = command.message()?;
        let window = calendar_day::time_off_window(self.clock.now());
        let id = coach_time_off_notice_id_uuid::new_v4();
        let change = self
            .notices
            .change(coach, move |all| {
                CoachTimeOffNotice::create(id, coach, period, message, &window, all)
                    .map(TimeOffChange::Save)
            })
            .await?;
        match change {
            TimeOffChange::Save(saved) => Ok(saved),
            TimeOffChange::Delete(_) | TimeOffChange::Nothing => {
                unreachable!("create の decide は Save だけを返す")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use domain::scheduling::{CoachTimeOffNoticeError as E, CoachTimeOffNoticeError};
    use time::Duration;

    use super::*;
    use crate::{
        in_memory::InMemoryCoachTimeOffNoticeRepository,
        scheduling::{
            CoachTimeOffNoticeRepository, SaveCoachTimeOffNoticeCommand,
            SaveCoachTimeOffNoticeError, calendar_day, coach_time_off_test_support::*,
        },
    };

    /// 今日は 1 月 10 日。
    fn today() -> time::Date {
        jan(10)
    }

    fn use_case(
        repo: &InMemoryCoachTimeOffNoticeRepository,
    ) -> CreateMyCoachTimeOffNotice<
        InMemoryCoachTimeOffNoticeRepository,
        crate::in_memory::FixedClock,
    > {
        CreateMyCoachTimeOffNotice::new(repo.clone(), clock_on(today()))
    }

    async fn rejected(
        repo: &InMemoryCoachTimeOffNoticeRepository,
        cmd: SaveCoachTimeOffNoticeCommand,
    ) -> CoachTimeOffNoticeError {
        match use_case(repo).execute(COACH, cmd).await {
            Err(SaveCoachTimeOffNoticeError::Rejected(e)) => e,
            other => panic!("断られるはずが {other:?}"),
        }
    }

    async fn stored(repo: &InMemoryCoachTimeOffNoticeRepository) -> usize {
        repo.list_active(COACH, clock_on(today()).0)
            .await
            .unwrap()
            .len()
    }

    #[tokio::test]
    async fn creates_a_notice_with_japan_time_day_bounds_and_saves_it() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        let notice = use_case(&repo)
            .execute(COACH, command(jan(15), jan(21), Some("旅行です")))
            .await
            .unwrap();

        assert_eq!(notice.coach_id(), COACH);
        // 始まりの日の 0 時（日本時間）から、終わりの日の翌日の 0 時（日本時間）まで
        assert_eq!(notice.period().starts_at(), calendar_day::start(jan(15)));
        assert_eq!(notice.period().ends_at(), calendar_day::end(jan(21)));
        assert_eq!(notice.message().as_str(), Some("旅行です"));
        assert_eq!(notice.created_at(), clock_on(today()).0);
        assert_eq!(notice.updated_at(), clock_on(today()).0);
        assert_eq!(
            repo.list_active(COACH, clock_on(today()).0).await.unwrap(),
            vec![notice]
        );
    }

    #[tokio::test]
    async fn each_notice_gets_its_own_id() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        let a = use_case(&repo)
            .execute(COACH, command(jan(15), jan(16), None))
            .await
            .unwrap();
        let b = use_case(&repo)
            .execute(COACH, command(jan(20), jan(21), None))
            .await
            .unwrap();
        assert_ne!(a.id(), b.id());
        assert_eq!(stored(&repo).await, 2);
    }

    #[tokio::test]
    async fn accepts_one_day_and_the_longest_period_of_31_days() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        // 1 日（始まりの日 = 終わりの日）
        assert!(
            use_case(&repo)
                .execute(COACH, command(jan(12), jan(12), None))
                .await
                .is_ok()
        );
        // 31 日（1 月 15 日から 2 月 14 日まで。始まりと終わりを含めて 31 日）
        let to = jan(15) + Duration::days(30);
        assert!(
            use_case(&repo)
                .execute(COACH, command(jan(15), to, None))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn rejects_32_days_and_an_end_before_the_start() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        let to = jan(15) + Duration::days(31);
        assert_eq!(
            rejected(&repo, command(jan(15), to, None)).await,
            E::TooLong
        );
        assert_eq!(
            rejected(&repo, command(jan(15), jan(14), None)).await,
            E::EndsBeforeStart
        );
        assert_eq!(stored(&repo).await, 0);
    }

    #[tokio::test]
    async fn the_start_may_be_today_up_to_365_days_ahead() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        assert!(
            use_case(&repo)
                .execute(COACH, command(today(), today(), None))
                .await
                .is_ok()
        );
        let last = today() + Duration::days(365);
        assert!(
            use_case(&repo)
                .execute(COACH, command(last, last, None))
                .await
                .is_ok()
        );

        assert_eq!(
            rejected(&repo, command(jan(9), jan(9), None)).await,
            E::StartsInPast
        );
        let too_far = today() + Duration::days(366);
        assert_eq!(
            rejected(&repo, command(too_far, too_far, None)).await,
            E::TooFarAhead
        );
    }

    #[tokio::test]
    async fn the_message_is_at_most_100_characters_and_blank_means_none() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        let ok = "あ".repeat(100);
        assert!(
            use_case(&repo)
                .execute(COACH, command(jan(11), jan(11), Some(&ok)))
                .await
                .is_ok()
        );
        let too_long = "あ".repeat(101);
        assert_eq!(
            rejected(&repo, command(jan(13), jan(13), Some(&too_long))).await,
            E::MessageTooLong
        );
        let blank = use_case(&repo)
            .execute(COACH, command(jan(15), jan(15), Some("  \u{3000} ")))
            .await
            .unwrap();
        assert_eq!(blank.message().as_str(), None);
    }

    #[tokio::test]
    async fn rejects_an_overlap_but_allows_adjacent_periods_and_other_coaches() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        seed(&repo, COACH, 1, today(), jan(15), jan(20)).await;

        assert_eq!(
            rejected(&repo, command(jan(20), jan(25), None)).await,
            E::Overlaps
        );
        assert_eq!(
            rejected(&repo, command(jan(10), jan(15), None)).await,
            E::Overlaps
        );
        assert_eq!(
            rejected(&repo, command(jan(16), jan(17), None)).await,
            E::Overlaps
        );
        // 前の終わりの日（20）の翌日から、次の始まりの日（15）の前日までは隣り合うだけ
        assert!(
            use_case(&repo)
                .execute(COACH, command(jan(21), jan(25), None))
                .await
                .is_ok()
        );
        assert!(
            use_case(&repo)
                .execute(COACH, command(jan(10), jan(14), None))
                .await
                .is_ok()
        );
        // ほかのコーチの予告とは重ならない
        assert!(
            use_case(&repo)
                .execute(OTHER_COACH, command(jan(15), jan(20), None))
                .await
                .is_ok()
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn two_overlapping_saves_in_parallel_keep_exactly_one() {
        for _ in 0..20 {
            let repo = InMemoryCoachTimeOffNoticeRepository::default();
            let run = |from, to| {
                let use_case = use_case(&repo);
                tokio::spawn(async move { use_case.execute(COACH, command(from, to, None)).await })
            };
            let (a, b) = tokio::join!(run(jan(15), jan(20)), run(jan(18), jan(25)));
            let results = [a.unwrap(), b.unwrap()];
            assert_eq!(
                results.iter().filter(|r| r.is_ok()).count(),
                1,
                "{results:?}"
            );
            assert!(
                results
                    .iter()
                    .any(|r| matches!(r, Err(SaveCoachTimeOffNoticeError::Rejected(E::Overlaps))))
            );
            assert_eq!(stored(&repo).await, 1);
        }
    }
}
