use domain::messaging::{
    CoachReplyPhrase, CoachReplyPhraseBody, CoachReplyPhraseId, CoachReplyPhraseTitle,
};
use uuid::Uuid;

use super::{
    CoachReplyPhraseRepository, CreateMyReplyPhraseCommand, CreateMyReplyPhraseError,
    NewCoachReplyPhrase, ReplyPhraseCreateError,
};
use crate::clock::Clock;

/// 定型文を作るユースケース（admin-web の `createMyReplyPhrase`。コーチが呼ぶ）。行動イベントも境界間イベントも
/// 発火しない。
///
/// 題・本文の誤りを、件数より先に返す（[`domain::messaging::MessagingError::EmptyReplyPhraseTitle`] など）。
/// 30 件持っていれば [`domain::messaging::MessagingError::ReplyPhraseLimitReached`]（作らない）。作る定型文の ID は
/// ここで決め（UUID v4）、版 1・`created_at` = `updated_at` = 今で保存先に足す。応答は作った定型文。
pub struct CreateMyReplyPhrase<P, C> {
    phrases: P,
    clock: C,
}

impl<P, C> CreateMyReplyPhrase<P, C>
where
    P: CoachReplyPhraseRepository,
    C: Clock,
{
    pub fn new(phrases: P, clock: C) -> Self {
        Self { phrases, clock }
    }

    pub async fn execute(
        &self,
        command: CreateMyReplyPhraseCommand,
    ) -> Result<CoachReplyPhrase, CreateMyReplyPhraseError> {
        let title = CoachReplyPhraseTitle::parse(&command.title)?;
        let body = CoachReplyPhraseBody::parse(&command.body)?;
        let draft = NewCoachReplyPhrase {
            id: CoachReplyPhraseId::from_u128(Uuid::new_v4().as_u128()),
            coach: command.coach,
            title,
            body,
            now: self.clock.now(),
        };
        self.phrases.create(draft).await.map_err(|e| match e {
            ReplyPhraseCreateError::Rejected(error) => CreateMyReplyPhraseError::Rejected(error),
            ReplyPhraseCreateError::Unavailable(error) => {
                CreateMyReplyPhraseError::Unavailable(error)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use domain::messaging::MessagingError;

    use super::*;
    use crate::{
        in_memory::{FixedClock, InMemoryCoachReplyPhraseRepository},
        messaging::reply_phrase_test_support::*,
    };

    /// 今は 500。
    fn use_case(
        repo: InMemoryCoachReplyPhraseRepository,
    ) -> CreateMyReplyPhrase<InMemoryCoachReplyPhraseRepository, FixedClock> {
        CreateMyReplyPhrase::new(repo, FixedClock(at(500)))
    }

    fn command(title: &str, body: &str) -> CreateMyReplyPhraseCommand {
        CreateMyReplyPhraseCommand {
            coach: COACH,
            title: title.to_owned(),
            body: body.to_owned(),
        }
    }

    fn rejected(
        result: &Result<impl std::fmt::Debug, CreateMyReplyPhraseError>,
        error: MessagingError,
    ) -> bool {
        matches!(result, Err(CreateMyReplyPhraseError::Rejected(e)) if *e == error)
    }

    async fn stored(repo: &InMemoryCoachReplyPhraseRepository) -> Vec<CoachReplyPhrase> {
        repo.list_by_coach(COACH).await.unwrap()
    }

    // 作る: 版 1・created_at = updated_at = 今・書いたとおり。返した定型文が保存されている
    #[tokio::test]
    async fn creates_revision_1_as_written() {
        let repo = InMemoryCoachReplyPhraseRepository::default();
        let created = use_case(repo.clone())
            .execute(command(" 持ち物\n", "ラケットとタオル\n"))
            .await
            .unwrap();
        assert_eq!(created.coach_id(), COACH);
        assert_eq!(created.title().as_str(), " 持ち物\n");
        assert_eq!(created.body().as_str(), "ラケットとタオル\n");
        assert_eq!(created.revision().get(), 1);
        assert_eq!(created.created_at(), at(500));
        assert_eq!(created.updated_at(), at(500));
        assert_eq!(stored(&repo).await, [created]);
    }

    // 作るたびに別の ID（同じ内容でも別の定型文）
    #[tokio::test]
    async fn every_phrase_gets_its_own_id() {
        let repo = InMemoryCoachReplyPhraseRepository::default();
        let a = use_case(repo.clone())
            .execute(command("題", "本文"))
            .await
            .unwrap();
        let b = use_case(repo.clone())
            .execute(command("題", "本文"))
            .await
            .unwrap();
        assert_ne!(a.id(), b.id());
        assert_eq!(stored(&repo).await.len(), 2);
    }

    // 29 件なら作れて 30 件になる。30 件目の次（31 件目）は LimitReached { max: 30 } で、何も足さない
    #[tokio::test]
    async fn the_30th_can_be_made_and_the_31st_cannot() {
        let repo = InMemoryCoachReplyPhraseRepository::with_phrases(many(COACH, 29));
        let created = use_case(repo.clone())
            .execute(command("30 件目", "本文"))
            .await
            .unwrap();
        assert_eq!(created.revision().get(), 1);
        assert_eq!(stored(&repo).await.len(), 30);
        let result = use_case(repo.clone())
            .execute(command("31 件目", "本文"))
            .await;
        assert!(
            rejected(&result, MessagingError::ReplyPhraseLimitReached { max: 30 }),
            "{result:?}"
        );
        assert_eq!(stored(&repo).await.len(), 30);
    }

    // 件数はコーチごと: ほかのコーチが 30 件持っていても自分は作れる
    #[tokio::test]
    async fn the_limit_is_per_coach() {
        let repo = InMemoryCoachReplyPhraseRepository::with_phrases(many(OTHER_COACH, 30));
        use_case(repo.clone())
            .execute(command("題", "本文"))
            .await
            .unwrap();
        assert_eq!(stored(&repo).await.len(), 1);
        assert_eq!(repo.list_by_coach(OTHER_COACH).await.unwrap().len(), 30);
    }

    // 題・本文の誤りは件数より先に返す（30 件持っていても LimitReached ではなく入力の誤り）
    #[tokio::test]
    async fn input_errors_come_before_the_limit() {
        let repo = InMemoryCoachReplyPhraseRepository::with_phrases(many(COACH, 30));
        let cases = [
            (command("", "本文"), MessagingError::EmptyReplyPhraseTitle),
            (
                command(" \n　", "本文"),
                MessagingError::EmptyReplyPhraseTitle,
            ),
            (
                command(&"あ".repeat(51), "本文"),
                MessagingError::ReplyPhraseTitleTooLong { max: 50 },
            ),
            (command("題", ""), MessagingError::EmptyReplyPhraseBody),
            (command("題", "\n 　"), MessagingError::EmptyReplyPhraseBody),
            (
                command("題", &"あ".repeat(201)),
                MessagingError::ReplyPhraseBodyTooLong { max: 200 },
            ),
        ];
        for (cmd, error) in cases {
            let result = use_case(repo.clone()).execute(cmd.clone()).await;
            assert!(rejected(&result, error.clone()), "{cmd:?}: {result:?}");
        }
        assert_eq!(stored(&repo).await.len(), 30);
    }

    // 題・本文の境目（50・200 は通り、51・201 は断る）。何も足さないのは誤りのとき
    #[tokio::test]
    async fn the_text_limits_are_50_and_200() {
        let repo = InMemoryCoachReplyPhraseRepository::default();
        use_case(repo.clone())
            .execute(command(&"あ".repeat(50), &"い".repeat(200)))
            .await
            .unwrap();
        assert_eq!(stored(&repo).await.len(), 1);
        let result = use_case(repo.clone())
            .execute(command(&"あ".repeat(51), "本文"))
            .await;
        assert!(result.is_err());
        let result = use_case(repo.clone())
            .execute(command("題", &"い".repeat(201)))
            .await;
        assert!(result.is_err());
        assert_eq!(stored(&repo).await.len(), 1);
    }

    // 作ってもほかのコーチの定型文は変わらない
    #[tokio::test]
    async fn another_coachs_phrases_are_untouched() {
        let theirs = phrase(1, OTHER_COACH, "ほかのコーチ", "本文", 2, 1, 2);
        let repo = InMemoryCoachReplyPhraseRepository::with_phrases([theirs.clone()]);
        use_case(repo.clone())
            .execute(command("自分", "本文"))
            .await
            .unwrap();
        assert_eq!(repo.list_by_coach(OTHER_COACH).await.unwrap(), [theirs]);
    }
}
