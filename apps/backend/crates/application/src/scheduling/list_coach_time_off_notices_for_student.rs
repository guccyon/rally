use domain::{catalog::Sport, identity::AccountId, scheduling::CoachTimeOffNotice};

use super::{CoachTimeOffNoticeRepository, StudentCoachTimeOffError};
use crate::{
    Unavailable,
    clock::Clock,
    identity::AccountRepository,
    profile::{
        CoachFavoriteLookup, CoachProfileRepository, GetCoachProfile, GetCoachProfileCommand,
    },
};

/// 生徒がコーチの紹介で、そのコーチの終わっていない休みの予告を読むユースケース（student-app の `listCoachTimeOffNotices`）。
/// 始まりの早い順。
///
/// 紹介として読めないコーチ（コーチでない・無い・自己紹介が無い）の判定は、`getCoachProfile` のユースケース
/// （[`GetCoachProfile`]）をそのまま通す。ゴルフだけを提供するコーチも `getCoachProfile` と同じく
/// [`StudentCoachTimeOffError::NotFound`]（ゴルフは golf-app の範囲）。
pub struct ListCoachTimeOffNoticesForStudent<R, A, C> {
    notices: R,
    profiles: GetCoachProfile<A, NoFavorites>,
    clock: C,
}

impl<R, A, C> ListCoachTimeOffNoticesForStudent<R, A, C>
where
    R: CoachTimeOffNoticeRepository,
    A: AccountRepository + CoachProfileRepository,
    C: Clock,
{
    pub fn new(notices: R, accounts: A, clock: C) -> Self {
        Self {
            notices,
            profiles: GetCoachProfile::new(accounts, NoFavorites),
            clock,
        }
    }

    pub async fn execute(
        &self,
        coach_id: AccountId,
    ) -> Result<Vec<CoachTimeOffNotice>, StudentCoachTimeOffError> {
        let profile = self
            .profiles
            .execute(GetCoachProfileCommand {
                // お気に入りは読まない（NoFavorites）ので、見る生徒はどのアカウントでも答えが変わらない
                student_id: coach_id,
                coach_id,
            })
            .await?
            .ok_or(StudentCoachTimeOffError::NotFound)?;
        if profile.sports.iter().all(|sport| *sport == Sport::Golf) {
            return Err(StudentCoachTimeOffError::NotFound);
        }
        Ok(self.notices.list_active(coach_id, self.clock.now()).await?)
    }
}

/// 紹介として読めるかだけを見るので、お気に入りは問い合わせない。
struct NoFavorites;

impl CoachFavoriteLookup for NoFavorites {
    async fn is_favorite_coach(
        &self,
        _student_id: AccountId,
        _coach_id: AccountId,
    ) -> Result<bool, Unavailable> {
        Ok(false)
    }
}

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
