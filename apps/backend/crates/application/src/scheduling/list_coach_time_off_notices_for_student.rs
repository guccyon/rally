// 受け入れの試験（先に置いた）。本体（`ListCoachTimeOffNoticesForStudent`）と `StudentCoachTimeOffError`（NotFound | Unavailable）は実装で足す。
// 「コーチとして紹介を読めるか」は `getCoachProfile`（`GetCoachProfile`）と同じ判定を使う（同じ判定を書き直さない）。

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use domain::{
        catalog::Sport,
        identity::{Account, AccountId, Email, Role},
        profile::{CoachBio, DisplayName},
    };

    use super::*;
    use crate::{
        identity::AccountRepository,
        in_memory::{InMemoryAccountRepository, InMemoryCoachTimeOffNoticeRepository},
        profile::CoachProfileRepository,
        scheduling::{calendar_day, coach_time_off_test_support::*},
    };

    const GOLF_COACH: AccountId = AccountId::from_u128(3);
    const STUDENT: AccountId = AccountId::from_u128(4);
    const COACHLESS: AccountId = AccountId::from_u128(99);

    fn account(id: AccountId, role: Role, sports: &[Sport]) -> Account {
        Account::new(
            id,
            Email::new(format!("user{}@example.com", id.as_u128())).unwrap(),
            DisplayName::new("なまえ").unwrap(),
            role,
            sports.iter().copied(),
            SystemTime::UNIX_EPOCH,
        )
        .unwrap()
    }

    async fn accounts() -> InMemoryAccountRepository {
        let accounts = InMemoryAccountRepository::default();
        for a in [
            account(COACH, Role::Coach, &[Sport::Tennis]),
            account(OTHER_COACH, Role::Coach, &[Sport::Soccer, Sport::Golf]),
            account(GOLF_COACH, Role::Coach, &[Sport::Golf]),
            account(STUDENT, Role::Student, &[Sport::Tennis]),
        ] {
            accounts.insert(a).await.unwrap();
        }
        for coach in [COACH, OTHER_COACH, GOLF_COACH] {
            accounts
                .update_coach_bio(coach, CoachBio::new("自己紹介").unwrap())
                .await
                .unwrap();
        }
        accounts
    }

    async fn run(
        repo: &InMemoryCoachTimeOffNoticeRepository,
        today: time::Date,
        coach: AccountId,
    ) -> Result<Vec<domain::scheduling::CoachTimeOffNotice>, StudentCoachTimeOffError> {
        ListCoachTimeOffNoticesForStudent::new(repo.clone(), accounts().await, clock_on(today))
            .execute(coach)
            .await
    }

    #[tokio::test]
    async fn shows_unfinished_notices_earliest_start_first_and_hides_ended_ones() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        seed(&repo, COACH, 1, jan(1), jan(25), jan(28)).await;
        seed(&repo, COACH, 2, jan(1), jan(15), jan(20)).await;
        seed(&repo, COACH, 3, jan(1), jan(5), jan(9)).await;
        seed(&repo, OTHER_COACH, 4, jan(1), jan(16), jan(18)).await;

        let notices = run(&repo, jan(17), COACH).await.unwrap();
        let ids: Vec<u128> = notices.iter().map(|n| n.id().as_u128()).collect();
        assert_eq!(ids, vec![2, 1]);
        // お休み中のものも出る。ends_at はその日の翌日 0 時（日本時間）
        assert_eq!(notices[0].period().ends_at(), calendar_day::end(jan(20)));
    }

    #[tokio::test]
    async fn a_coach_without_notices_gives_an_empty_list() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        assert_eq!(run(&repo, jan(17), COACH).await.unwrap(), vec![]);
    }

    #[tokio::test]
    async fn not_a_coach_or_a_golf_only_coach_is_not_found() {
        let repo = InMemoryCoachTimeOffNoticeRepository::default();
        seed(&repo, GOLF_COACH, 1, jan(1), jan(15), jan(20)).await;
        for target in [STUDENT, COACHLESS, GOLF_COACH] {
            assert!(
                matches!(
                    run(&repo, jan(17), target).await,
                    Err(StudentCoachTimeOffError::NotFound)
                ),
                "{target:?}"
            );
        }
        // テニスとゴルフを教えるコーチは読める（ゴルフ「だけ」のコーチだけが 404）
        assert!(run(&repo, jan(17), OTHER_COACH).await.is_ok());
    }
}
