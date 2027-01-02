use domain::{identity::AccountId, scheduling::CoachTimeOffNoticeId};

use super::{CoachTimeOffNoticeRepository, SaveCoachTimeOffNoticeError, TimeOffChange};
use crate::clock::Clock;

/// コーチが自分の休みの予告を取り消すユースケース（admin-web の `withdrawMyCoachTimeOffNotice`。行を消す）。これから・お休み中
/// なら消し、終わった予告は消さずに断る（domain の [`domain::scheduling::CoachTimeOffNotice::ensure_withdrawable`]）。
/// 無い・ほかのコーチの予告は何もせず `Ok`（何度取り消しても同じ）。
pub struct WithdrawMyCoachTimeOffNotice<R, C> {
    notices: R,
    clock: C,
}

impl<R, C> WithdrawMyCoachTimeOffNotice<R, C>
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
        notice_id: CoachTimeOffNoticeId,
    ) -> Result<(), SaveCoachTimeOffNoticeError> {
        let now = self.clock.now();
        self.notices
            .change(coach, move |all| {
                let Some(current) = all.iter().find(|notice| notice.id() == notice_id) else {
                    return Ok(TimeOffChange::Nothing);
                };
                current.ensure_withdrawable(now)?;
                Ok(TimeOffChange::Delete(notice_id))
            })
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use domain::scheduling::{CoachTimeOffNoticeError as E, CoachTimeOffNoticeId};

    use super::*;
    use crate::{
        in_memory::InMemoryCoachTimeOffNoticeRepository,
        scheduling::{
            CoachTimeOffNoticeRepository, SaveCoachTimeOffNoticeError,
            coach_time_off_test_support::*,
        },
    };

    const NOTICE: CoachTimeOffNoticeId = CoachTimeOffNoticeId::from_u128(1);

    async fn withdraw(
        repo: &InMemoryCoachTimeOffNoticeRepository,
        today: time::Date,
        coach: domain::identity::AccountId,
        notice: CoachTimeOffNoticeId,
    ) -> Result<(), SaveCoachTimeOffNoticeError> {
        WithdrawMyCoachTimeOffNotice::new(repo.clone(), clock_on(today))
            .execute(coach, notice)
            .await
    }

    async fn count(repo: &InMemoryCoachTimeOffNoticeRepository, today: time::Date) -> usize {
        repo.list_active(COACH, clock_on(today).0)
            .await
            .unwrap()
            .len()
    }

    #[tokio::test]
    async fn withdraws_an_upcoming_notice_and_an_in_progress_one() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        seed(&repo, COACH, 1, jan(1), jan(15), jan(20)).await;
        seed(&repo, COACH, 2, jan(1), jan(25), jan(28)).await;
        // 今日は 17 日。1 はお休み中、2 はこれから
        assert_eq!(withdraw(&repo, jan(17), COACH, NOTICE).await, Ok(()));
        assert_eq!(count(&repo, jan(17)).await, 1);
        assert_eq!(
            withdraw(&repo, jan(17), COACH, CoachTimeOffNoticeId::from_u128(2)).await,
            Ok(())
        );
        assert_eq!(count(&repo, jan(17)).await, 0);
    }

    #[tokio::test]
    async fn withdrawing_twice_or_an_unknown_notice_is_ok() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        seed(&repo, COACH, 1, jan(1), jan(15), jan(20)).await;
        assert_eq!(withdraw(&repo, jan(10), COACH, NOTICE).await, Ok(()));
        assert_eq!(withdraw(&repo, jan(10), COACH, NOTICE).await, Ok(()));
        assert_eq!(
            withdraw(&repo, jan(10), COACH, CoachTimeOffNoticeId::from_u128(99)).await,
            Ok(())
        );
    }

    #[tokio::test]
    async fn another_coachs_notice_is_left_alone() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        seed(&repo, COACH, 1, jan(1), jan(15), jan(20)).await;
        assert_eq!(withdraw(&repo, jan(10), OTHER_COACH, NOTICE).await, Ok(()));
        assert_eq!(count(&repo, jan(10)).await, 1);
    }

    #[tokio::test]
    async fn an_ended_notice_is_refused_and_kept() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        seed(&repo, COACH, 1, jan(1), jan(15), jan(20)).await;
        // 21 日 0 時ちょうどに終わる。20 日の間はまだ取り消せる
        assert_eq!(
            withdraw(&repo, jan(21), COACH, NOTICE).await,
            Err(SaveCoachTimeOffNoticeError::Rejected(E::Ended))
        );
        let kept = repo
            .change(COACH, |all| {
                assert_eq!(all.len(), 1);
                Ok(crate::scheduling::TimeOffChange::Nothing)
            })
            .await;
        assert!(kept.is_ok());
        assert_eq!(withdraw(&repo, jan(20), COACH, NOTICE).await, Ok(()));
    }
}
