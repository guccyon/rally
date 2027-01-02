use std::{future::Future, time::SystemTime};

use domain::{
    identity::AccountId,
    scheduling::{CoachTimeOffNotice, CoachTimeOffNoticeError},
};

use super::{SaveCoachTimeOffNoticeError, TimeOffChange};
use crate::Unavailable;

/// 休みの予告（[`CoachTimeOffNotice`]）の保存先のポート。
///
/// 残せるか・直せるか・重ならないかの判定はクロージャ（domain の [`CoachTimeOffNotice`] の操作）だけが行い、保存先は判定しない。
/// 同じコーチへの書き込みは、今の予告を読むところから書き込みまでを直列にする（重なりの不変条件を並行の保存でも破らない）。
pub trait CoachTimeOffNoticeRepository: Send + Sync {
    /// コーチ `coach` の、`ends_at > now`（終わっていない）予告を、始まりの早い順に。読むだけで何も変えない。
    fn list_active(
        &self,
        coach: AccountId,
        now: SystemTime,
    ) -> impl Future<Output = Result<Vec<CoachTimeOffNotice>, Unavailable>> + Send;

    /// コーチ `coach` の保存済みの予告を全部（終わったものも）`decide` に渡し、その答えを書く。`decide` が断れば何も変えず
    /// [`SaveCoachTimeOffNoticeError::Rejected`]。読むところから書くまでをコーチごとに直列にする。
    fn change<F>(
        &self,
        coach: AccountId,
        decide: F,
    ) -> impl Future<Output = Result<TimeOffChange, SaveCoachTimeOffNoticeError>> + Send
    where
        F: FnOnce(&[CoachTimeOffNotice]) -> Result<TimeOffChange, CoachTimeOffNoticeError> + Send;
}

#[cfg(test)]
mod tests {
    use domain::scheduling::{CoachTimeOffNoticeError as E, CoachTimeOffNoticeId};

    use super::*;
    use crate::{
        in_memory::InMemoryCoachTimeOffNoticeRepository,
        scheduling::{
            SaveCoachTimeOffNoticeError, TimeOffChange, calendar_day,
            coach_time_off_test_support::*,
        },
    };

    fn ids(notices: &[domain::scheduling::CoachTimeOffNotice]) -> Vec<u128> {
        notices.iter().map(|n| n.id().as_u128()).collect()
    }

    #[tokio::test]
    async fn list_active_is_earliest_start_first_and_without_ended_ones() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        seed(&repo, COACH, 1, jan(1), jan(25), jan(28)).await;
        seed(&repo, COACH, 2, jan(1), jan(15), jan(20)).await;
        seed(&repo, COACH, 3, jan(1), jan(5), jan(9)).await;
        let now = clock_on(jan(17)).0;
        assert_eq!(
            ids(&repo.list_active(COACH, now).await.unwrap()),
            vec![2, 1]
        );
        // ends_at（21 日 0 時）ちょうどからは終わった扱い
        let at_end = calendar_day::end(jan(20));
        assert_eq!(
            ids(&repo.list_active(COACH, at_end).await.unwrap()),
            vec![1]
        );
        assert_eq!(
            ids(&repo
                .list_active(COACH, at_end - std::time::Duration::from_nanos(1))
                .await
                .unwrap()),
            vec![2, 1]
        );
    }

    #[tokio::test]
    async fn list_active_is_per_coach() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        seed(&repo, COACH, 1, jan(1), jan(15), jan(20)).await;
        seed(&repo, OTHER_COACH, 2, jan(1), jan(15), jan(20)).await;
        let now = clock_on(jan(10)).0;
        assert_eq!(ids(&repo.list_active(COACH, now).await.unwrap()), vec![1]);
        assert_eq!(
            ids(&repo.list_active(OTHER_COACH, now).await.unwrap()),
            vec![2]
        );
    }

    #[tokio::test]
    async fn change_gives_the_decider_all_of_this_coachs_notices_including_ended_ones() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        seed(&repo, COACH, 1, jan(1), jan(2), jan(3)).await; // 10 日にはもう終わっている
        seed(&repo, COACH, 2, jan(1), jan(15), jan(20)).await;
        seed(&repo, OTHER_COACH, 3, jan(1), jan(15), jan(20)).await;
        let seen = repo
            .change(COACH, |all| {
                let mut seen = ids(all);
                seen.sort();
                assert_eq!(seen, vec![1, 2]);
                Ok(TimeOffChange::Nothing)
            })
            .await;
        assert!(matches!(seen, Ok(TimeOffChange::Nothing)));
    }

    #[tokio::test]
    async fn change_saves_replaces_deletes_and_nothing_changes_nothing() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        let now = clock_on(jan(10)).0;
        let first = seed(&repo, COACH, 1, jan(1), jan(15), jan(20)).await;

        // 同じ ID の Save は置き換える（2 件にならない）
        let moved = first
            .revise(
                period(jan(16), jan(22)),
                first.message().clone(),
                &domain::scheduling::TimeOffWindow {
                    today_start: calendar_day::start(jan(10)),
                    latest_start: calendar_day::start(jan(10) + time::Duration::days(365)),
                    now,
                },
                &[],
            )
            .unwrap();
        repo.change(COACH, |_| Ok(TimeOffChange::Save(moved.clone())))
            .await
            .unwrap();
        assert_eq!(
            repo.list_active(COACH, now).await.unwrap(),
            vec![moved.clone()]
        );

        // Nothing は何も変えない
        repo.change(COACH, |_| Ok(TimeOffChange::Nothing))
            .await
            .unwrap();
        assert_eq!(repo.list_active(COACH, now).await.unwrap(), vec![moved]);

        // Delete は消す。無い ID の Delete も Ok
        let gone = CoachTimeOffNoticeId::from_u128(1);
        repo.change(COACH, |_| Ok(TimeOffChange::Delete(gone)))
            .await
            .unwrap();
        repo.change(COACH, |_| Ok(TimeOffChange::Delete(gone)))
            .await
            .unwrap();
        assert!(repo.list_active(COACH, now).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_rejection_from_the_decider_passes_through_and_changes_nothing() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        seed(&repo, COACH, 1, jan(1), jan(15), jan(20)).await;
        let result = repo.change(COACH, |_| Err(E::Overlaps)).await;
        assert_eq!(
            result,
            Err(SaveCoachTimeOffNoticeError::Rejected(E::Overlaps))
        );
        assert_eq!(
            repo.list_active(COACH, clock_on(jan(10)).0)
                .await
                .unwrap()
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn deleting_never_touches_another_coachs_notice() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        seed(&repo, OTHER_COACH, 2, jan(1), jan(15), jan(20)).await;
        let id = CoachTimeOffNoticeId::from_u128(2);
        repo.change(COACH, |_| Ok(TimeOffChange::Delete(id)))
            .await
            .unwrap();
        assert_eq!(
            repo.list_active(OTHER_COACH, clock_on(jan(10)).0)
                .await
                .unwrap()
                .len(),
            1
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn parallel_changes_for_the_same_coach_are_serialized() {
        // decide の中で「今ある件数」を見て足す。直列なら 16 回の足しで件数がちょうど 16 になる（読み書きが混ざると欠ける）
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        let tasks: Vec<_> = (0..16u64)
            .map(|i| {
                let repo = repo.clone();
                tokio::spawn(async move {
                    repo.change(COACH, |all| {
                        let n = all.len() as u64;
                        let notice = domain::scheduling::CoachTimeOffNotice::create(
                            CoachTimeOffNoticeId::from_u128(100 + u128::from(i)),
                            COACH,
                            period(
                                jan(1) + time::Duration::days(40 + 2 * n as i64),
                                jan(1) + time::Duration::days(40 + 2 * n as i64),
                            ),
                            domain::scheduling::CoachTimeOffMessage::parse(None).unwrap(),
                            &domain::scheduling::TimeOffWindow {
                                today_start: calendar_day::start(jan(1)),
                                latest_start: calendar_day::start(
                                    jan(1) + time::Duration::days(365),
                                ),
                                now: calendar_day::start(jan(1)),
                            },
                            all,
                        )?;
                        Ok(TimeOffChange::Save(notice))
                    })
                    .await
                })
            })
            .collect();
        for t in tasks {
            t.await.unwrap().unwrap();
        }
        assert_eq!(
            repo.list_active(COACH, clock_on(jan(1)).0)
                .await
                .unwrap()
                .len(),
            16
        );
    }
}
