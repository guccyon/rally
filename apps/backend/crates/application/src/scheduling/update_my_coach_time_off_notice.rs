use domain::{
    identity::AccountId,
    scheduling::{
        CoachTimeOffNotice, CoachTimeOffNoticeError, CoachTimeOffNoticeId, CoachTimeOffStatus,
    },
};

use super::{
    CoachTimeOffNoticeRepository, SaveCoachTimeOffNoticeCommand, SaveCoachTimeOffNoticeError,
    TimeOffChange, calendar_day,
};
use crate::clock::Clock;

/// コーチが自分の休みの予告を直すユースケース（admin-web の `updateMyCoachTimeOffNotice`。期間とひとことを全部置き換える）。
/// 無い・ほかのコーチの予告は [`SaveCoachTimeOffNoticeError::NotFound`]。規則は domain の [`CoachTimeOffNotice::revise`]
/// （お休み中に直せる範囲もそこの 1 か所）。
///
/// 判定の順は 終わった → お休み中に直せる範囲の外 → 日付 → 重なり。終わった予告は、入力の日付やひとことに誤りがあっても
/// [`CoachTimeOffNoticeError::Ended`] にするため、入力から期間とひとことを作るのは保存先の中で予告を見つけた後にする。
pub struct UpdateMyCoachTimeOffNotice<R, C> {
    notices: R,
    clock: C,
}

impl<R, C> UpdateMyCoachTimeOffNotice<R, C>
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
        command: SaveCoachTimeOffNoticeCommand,
    ) -> Result<CoachTimeOffNotice, SaveCoachTimeOffNoticeError> {
        let window = calendar_day::time_off_window(self.clock.now());
        let change = self
            .notices
            .change(coach, move |all| {
                let Some(current) = all.iter().find(|notice| notice.id() == notice_id) else {
                    return Ok(TimeOffChange::Nothing);
                };
                if current.status(window.now) == CoachTimeOffStatus::Ended {
                    return Err(CoachTimeOffNoticeError::Ended);
                }
                let revised =
                    current.revise(command.period()?, command.message()?, &window, all)?;
                Ok(TimeOffChange::Save(revised))
            })
            .await?;
        match change {
            TimeOffChange::Save(revised) => Ok(revised),
            // 保存先がこのコーチの予告として見つけられなかった
            TimeOffChange::Delete(_) | TimeOffChange::Nothing => {
                Err(SaveCoachTimeOffNoticeError::NotFound)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use domain::scheduling::{CoachTimeOffNoticeError as E, CoachTimeOffNoticeId};
    use time::Date;

    use super::*;
    use crate::{
        in_memory::{FixedClock, InMemoryCoachTimeOffNoticeRepository},
        scheduling::{
            CoachTimeOffNoticeRepository, SaveCoachTimeOffNoticeCommand,
            SaveCoachTimeOffNoticeError, calendar_day, coach_time_off_test_support::*,
        },
    };

    const NOTICE: u128 = 1;
    const OTHER_NOTICE: u128 = 2;

    fn id(n: u128) -> CoachTimeOffNoticeId {
        CoachTimeOffNoticeId::from_u128(n)
    }

    /// `today`（日本時間）の時計で直す。
    fn update_on(
        repo: &InMemoryCoachTimeOffNoticeRepository,
        today: Date,
    ) -> UpdateMyCoachTimeOffNotice<InMemoryCoachTimeOffNoticeRepository, FixedClock> {
        UpdateMyCoachTimeOffNotice::new(repo.clone(), clock_on(today))
    }

    async fn update(
        repo: &InMemoryCoachTimeOffNoticeRepository,
        today: Date,
        coach: domain::identity::AccountId,
        notice: u128,
        cmd: SaveCoachTimeOffNoticeCommand,
    ) -> Result<domain::scheduling::CoachTimeOffNotice, SaveCoachTimeOffNoticeError> {
        update_on(repo, today).execute(coach, id(notice), cmd).await
    }

    fn rejected_with(
        result: Result<domain::scheduling::CoachTimeOffNotice, SaveCoachTimeOffNoticeError>,
    ) -> E {
        match result {
            Err(SaveCoachTimeOffNoticeError::Rejected(e)) => e,
            other => panic!("断られるはずが {other:?}"),
        }
    }

    /// 1 月 1 日に、1 月 15 日〜20 日の予告を残した状態。
    async fn upcoming() -> InMemoryCoachTimeOffNoticeRepository {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        seed(&repo, COACH, NOTICE, jan(1), jan(15), jan(20)).await;
        repo
    }

    #[tokio::test]
    async fn an_upcoming_notice_can_be_changed_in_full() {
        let repo = upcoming().await;
        let revised = update(
            &repo,
            jan(10),
            COACH,
            NOTICE,
            command(jan(25), jan(28), Some("延期しました")),
        )
        .await
        .unwrap();
        assert_eq!(revised.id(), id(NOTICE));
        assert_eq!(revised.period().starts_at(), calendar_day::start(jan(25)));
        assert_eq!(revised.period().ends_at(), calendar_day::end(jan(28)));
        assert_eq!(revised.message().as_str(), Some("延期しました"));
        assert_eq!(revised.updated_at(), clock_on(jan(10)).0);
        // 保存されている（1 件のまま置き換わる）
        assert_eq!(
            repo.list_active(COACH, clock_on(jan(10)).0).await.unwrap(),
            vec![revised]
        );
    }

    #[tokio::test]
    async fn an_unknown_notice_and_another_coachs_notice_are_not_found() {
        let repo = upcoming().await;
        for (coach, notice) in [(COACH, 99), (OTHER_COACH, NOTICE)] {
            assert_eq!(
                update(
                    &repo,
                    jan(10),
                    coach,
                    notice,
                    command(jan(25), jan(26), None)
                )
                .await,
                Err(SaveCoachTimeOffNoticeError::NotFound)
            );
        }
        // 何も変わっていない
        let kept = repo.list_active(COACH, clock_on(jan(10)).0).await.unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].period().starts_at(), calendar_day::start(jan(15)));
    }

    #[tokio::test]
    async fn the_date_rules_apply_to_an_upcoming_notice() {
        let repo = upcoming().await;
        let today = jan(10);
        assert_eq!(
            rejected_with(
                update(&repo, today, COACH, NOTICE, command(jan(9), jan(12), None)).await
            ),
            E::StartsInPast
        );
        assert_eq!(
            rejected_with(
                update(&repo, today, COACH, NOTICE, command(jan(15), jan(14), None)).await
            ),
            E::EndsBeforeStart
        );
        assert_eq!(
            rejected_with(
                update(
                    &repo,
                    today,
                    COACH,
                    NOTICE,
                    command(jan(15), jan(15) + time::Duration::days(31), None)
                )
                .await
            ),
            E::TooLong
        );
        let far = today + time::Duration::days(366);
        assert_eq!(
            rejected_with(update(&repo, today, COACH, NOTICE, command(far, far, None)).await),
            E::TooFarAhead
        );
        let long = "あ".repeat(101);
        assert_eq!(
            rejected_with(
                update(
                    &repo,
                    today,
                    COACH,
                    NOTICE,
                    command(jan(15), jan(20), Some(&long))
                )
                .await
            ),
            E::MessageTooLong
        );
        // 境目は通る（今日から・ちょうど 31 日）
        assert!(
            update(
                &repo,
                today,
                COACH,
                NOTICE,
                command(today, today + time::Duration::days(30), None)
            )
            .await
            .is_ok()
        );
    }

    #[tokio::test]
    async fn a_notice_does_not_overlap_itself_but_does_overlap_the_others() {
        let repo = upcoming().await;
        seed(&repo, COACH, OTHER_NOTICE, jan(1), jan(25), jan(28)).await;
        // 自分と同じ期間のまま、ひとことだけ直せる
        assert!(
            update(
                &repo,
                jan(10),
                COACH,
                NOTICE,
                command(jan(15), jan(20), Some("変えた"))
            )
            .await
            .is_ok()
        );
        // 延ばして別の予告に触れると断る。隣り合うまでならよい
        assert_eq!(
            rejected_with(
                update(
                    &repo,
                    jan(10),
                    COACH,
                    NOTICE,
                    command(jan(15), jan(25), None)
                )
                .await
            ),
            E::Overlaps
        );
        assert!(
            update(
                &repo,
                jan(10),
                COACH,
                NOTICE,
                command(jan(15), jan(24), None)
            )
            .await
            .is_ok()
        );
        // ほかのコーチの予告は見ない
        seed(&repo, OTHER_COACH, 3, jan(1), jan(20), jan(30)).await;
        assert!(
            update(
                &repo,
                jan(10),
                COACH,
                NOTICE,
                command(jan(15), jan(24), None)
            )
            .await
            .is_ok()
        );
    }

    // ---- お休み中（案 A）。今日は 1 月 17 日で、15〜20 日の予告はお休み中 ----

    #[tokio::test]
    async fn in_progress_the_end_and_the_message_can_change_but_the_start_cannot() {
        let repo = upcoming().await;
        let today = jan(17);
        // 延ばす・ひとことを変える
        let longer = update(
            &repo,
            today,
            COACH,
            NOTICE,
            command(jan(15), jan(24), Some("延びます")),
        )
        .await
        .unwrap();
        assert_eq!(longer.period().starts_at(), calendar_day::start(jan(15)));
        assert_eq!(longer.period().ends_at(), calendar_day::end(jan(24)));
        assert_eq!(longer.message().as_str(), Some("延びます"));
        // 終わりの日を今日にして早く戻る
        assert!(
            update(
                &repo,
                today,
                COACH,
                NOTICE,
                command(jan(15), jan(17), Some("延びます"))
            )
            .await
            .is_ok()
        );
        // 始まりの日は、前にも後ろにも変えられない
        for start in [jan(14), jan(16), jan(17), jan(18)] {
            assert_eq!(
                rejected_with(
                    update(
                        &repo,
                        today,
                        COACH,
                        NOTICE,
                        command(start, jan(20), Some("延びます"))
                    )
                    .await
                ),
                E::StartLockedInProgress,
                "{start}"
            );
        }
        // 断られたあとも、直前の保存のまま
        let kept = repo.list_active(COACH, clock_on(today).0).await.unwrap();
        assert_eq!(kept[0].period().ends_at(), calendar_day::end(jan(17)));
    }

    #[tokio::test]
    async fn in_progress_the_end_cannot_be_before_today() {
        let repo = upcoming().await;
        assert_eq!(
            rejected_with(
                update(
                    &repo,
                    jan(17),
                    COACH,
                    NOTICE,
                    command(jan(15), jan(16), None)
                )
                .await
            ),
            E::EndsBeforeToday
        );
    }

    #[tokio::test]
    async fn in_progress_an_overlap_with_another_notice_is_still_rejected() {
        let repo = upcoming().await;
        seed(&repo, COACH, OTHER_NOTICE, jan(1), jan(25), jan(28)).await;
        assert_eq!(
            rejected_with(
                update(
                    &repo,
                    jan(17),
                    COACH,
                    NOTICE,
                    command(jan(15), jan(25), None)
                )
                .await
            ),
            E::Overlaps
        );
    }

    // ---- 終わった ----

    #[tokio::test]
    async fn an_ended_notice_is_rejected_with_ended_before_anything_else() {
        let repo = upcoming().await;
        // 1 月 21 日 0 時に終わる。今日は 21 日（ちょうど終わった日）
        let today = jan(21);
        assert_eq!(
            rejected_with(
                update(&repo, today, COACH, NOTICE, command(jan(22), jan(25), None)).await
            ),
            E::Ended
        );
        // 判定の順: 日付の誤り（終わりが始まりより前・過去・重なり・長すぎるひとこと）が重なっていても Ended
        seed(&repo, COACH, OTHER_NOTICE, jan(1), jan(1), jan(2)).await;
        let long = "あ".repeat(101);
        assert_eq!(
            rejected_with(
                update(
                    &repo,
                    today,
                    COACH,
                    NOTICE,
                    command(jan(5), jan(3), Some(&long))
                )
                .await
            ),
            E::Ended
        );
        // 何も変わっていない（終わった予告は消えても置き換わってもいない）
        let all =
            repo.change(COACH, |all| {
                assert!(all.iter().any(|n| n.id() == id(NOTICE)
                    && n.period().starts_at() == calendar_day::start(jan(15))));
                Ok(crate::scheduling::TimeOffChange::Nothing)
            });
        all.await.unwrap();
    }

    #[tokio::test]
    async fn in_progress_start_change_wins_over_date_and_overlap_errors() {
        let repo = upcoming().await;
        seed(&repo, COACH, OTHER_NOTICE, jan(1), jan(1), jan(3)).await;
        // 始まりを 2 日に変え（過去・重なる）、終わりも昨日以前 → まず StartLockedInProgress
        assert_eq!(
            rejected_with(
                update(&repo, jan(17), COACH, NOTICE, command(jan(2), jan(3), None)).await
            ),
            E::StartLockedInProgress
        );
    }
}
