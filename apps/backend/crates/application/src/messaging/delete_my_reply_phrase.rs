use domain::messaging::{CoachReplyPhrase, CoachReplyPhraseRevision, MessagingError};

use super::{
    CoachReplyPhraseRepository, DeleteMyReplyPhraseCommand, DeleteMyReplyPhraseError,
    ReplyPhraseSaveError,
};

/// 定型文を消すユースケース（admin-web の `deleteMyReplyPhrase`。コーチが呼ぶ）。行動イベントも境界間イベントも
/// 発火しない。
///
/// 版 0 はどの定型文の版でもないので [`domain::messaging::MessagingError::ReplyPhraseRevisionConflict`]。無い・
/// ほかのコーチの定型文は何もせず成功（何度消しても同じ。在ることを明かさない）。版が違えば同じ衝突（保存先が断った
/// 同時の 2 つ目も）。合えば消す。応答は消したあとの（または何もしなかった）自分の一覧
/// （`created_at` の新しい順・同じなら `phrase_id` の順）。
pub struct DeleteMyReplyPhrase<P> {
    phrases: P,
}

impl<P: CoachReplyPhraseRepository> DeleteMyReplyPhrase<P> {
    pub fn new(phrases: P) -> Self {
        Self { phrases }
    }

    pub async fn execute(
        &self,
        command: DeleteMyReplyPhraseCommand,
    ) -> Result<Vec<CoachReplyPhrase>, DeleteMyReplyPhraseError> {
        // 版は 1 から。0 はどの定型文の版でもないので、衝突として断る
        let expected = CoachReplyPhraseRevision::new(command.expected_revision)
            .ok_or(MessagingError::ReplyPhraseRevisionConflict)?;
        let current = self.phrases.find(command.coach, command.phrase_id).await?;
        let change = CoachReplyPhrase::decide_delete(current.as_ref(), expected)?;
        match self.phrases.apply(command.coach, &change, expected).await {
            Ok(()) => {}
            Err(ReplyPhraseSaveError::Conflict) => {
                return Err(MessagingError::ReplyPhraseRevisionConflict.into());
            }
            Err(ReplyPhraseSaveError::Unavailable(error)) => return Err(error.into()),
        }
        Ok(self.phrases.list_by_coach(command.coach).await?)
    }
}

#[cfg(test)]
mod tests {
    use domain::messaging::MessagingError;

    use super::*;
    use crate::{
        in_memory::InMemoryCoachReplyPhraseRepository, messaging::reply_phrase_test_support::*,
    };

    fn command(
        coach: domain::identity::AccountId,
        id: u128,
        expected: u32,
    ) -> DeleteMyReplyPhraseCommand {
        DeleteMyReplyPhraseCommand {
            coach,
            phrase_id: pid(id),
            expected_revision: expected,
        }
    }

    fn rejected(
        result: &Result<impl std::fmt::Debug, DeleteMyReplyPhraseError>,
        error: MessagingError,
    ) -> bool {
        matches!(result, Err(DeleteMyReplyPhraseError::Rejected(e)) if *e == error)
    }

    fn ids(list: &[CoachReplyPhrase]) -> Vec<u128> {
        list.iter().map(|p| p.id().as_u128()).collect()
    }

    /// 自分の 3 件（新しい順に 3・2・1）と、ほかのコーチの 1 件。1 は版 2。
    fn repo() -> InMemoryCoachReplyPhraseRepository {
        InMemoryCoachReplyPhraseRepository::with_phrases([
            phrase(1, COACH, "一", "本文", 2, 10, 20),
            phrase(3, COACH, "三", "本文", 1, 30, 30),
            phrase(2, COACH, "二", "本文", 1, 20, 20),
            phrase(9, OTHER_COACH, "ほかのコーチ", "本文", 1, 25, 25),
        ])
    }

    // 版が合えば消え、応答は消したあとの自分の一覧（新しい順）
    #[tokio::test]
    async fn deletes_and_returns_the_remaining_list() {
        let repo = repo();
        let left = DeleteMyReplyPhrase::new(repo.clone())
            .execute(command(COACH, 1, 2))
            .await
            .unwrap();
        assert_eq!(ids(&left), [3, 2]);
        assert_eq!(repo.find(COACH, pid(1)).await.unwrap(), None);
        assert_eq!(ids(&repo.list_by_coach(COACH).await.unwrap()), [3, 2]);
        assert_eq!(ids(&repo.list_by_coach(OTHER_COACH).await.unwrap()), [9]);
    }

    // 最後の 1 件を消すと空の一覧
    #[tokio::test]
    async fn deleting_the_last_one_returns_an_empty_list() {
        let repo = InMemoryCoachReplyPhraseRepository::with_phrases([phrase(
            1, COACH, "一", "本文", 1, 1, 1,
        )]);
        let left = DeleteMyReplyPhrase::new(repo)
            .execute(command(COACH, 1, 1))
            .await
            .unwrap();
        assert!(left.is_empty());
    }

    // 無い定型文は何もせず成功（冪等）。一覧はそのまま返る。何度でも同じ
    #[tokio::test]
    async fn a_missing_phrase_changes_nothing_and_succeeds() {
        let repo = repo();
        for _ in 0..2 {
            let left = DeleteMyReplyPhrase::new(repo.clone())
                .execute(command(COACH, 404, 1))
                .await
                .unwrap();
            assert_eq!(ids(&left), [3, 2, 1]);
        }
        assert_eq!(ids(&repo.list_by_coach(COACH).await.unwrap()), [3, 2, 1]);
    }

    // 消した定型文をもう一度消しても成功で、一覧は同じ
    #[tokio::test]
    async fn deleting_twice_is_idempotent() {
        let repo = repo();
        let first = DeleteMyReplyPhrase::new(repo.clone())
            .execute(command(COACH, 1, 2))
            .await
            .unwrap();
        let second = DeleteMyReplyPhrase::new(repo.clone())
            .execute(command(COACH, 1, 2))
            .await
            .unwrap();
        assert_eq!(first, second);
    }

    // ほかのコーチの phrase_id は何もせず（版が合っていても・違っていても）自分の一覧を返し、相手の定型文は残る
    #[tokio::test]
    async fn another_coachs_phrase_is_left_alone() {
        for expected in [1, 7] {
            let repo = repo();
            let left = DeleteMyReplyPhrase::new(repo.clone())
                .execute(command(COACH, 9, expected))
                .await
                .unwrap();
            assert_eq!(ids(&left), [3, 2, 1], "{expected}");
            assert_eq!(ids(&repo.list_by_coach(OTHER_COACH).await.unwrap()), [9]);
        }
    }

    // 版違い（古い・新しい・0）は RevisionConflict で、何も消えない
    #[tokio::test]
    async fn a_wrong_revision_conflicts_and_deletes_nothing() {
        for expected in [0, 1, 3, 99] {
            let repo = repo();
            let result = DeleteMyReplyPhrase::new(repo.clone())
                .execute(command(COACH, 1, expected))
                .await;
            assert!(
                rejected(&result, MessagingError::ReplyPhraseRevisionConflict),
                "{expected}: {result:?}"
            );
            assert_eq!(ids(&repo.list_by_coach(COACH).await.unwrap()), [3, 2, 1]);
        }
    }

    // 同時の 2 つ目: 読んだ版は合っていたが書く前にほかの画面が直した → RevisionConflict で、定型文が残る
    #[tokio::test]
    async fn a_conflict_from_the_repository_is_a_revision_conflict() {
        let winner = phrase(1, COACH, "先に直された", "本文", 3, 10, 400);
        let inner = InMemoryCoachReplyPhraseRepository::with_phrases([winner.clone()]);
        let result = DeleteMyReplyPhrase::new(StaleFind {
            inner: inner.clone(),
            stale: Some(phrase(1, COACH, "一", "本文", 2, 10, 20)),
        })
        .execute(command(COACH, 1, 2))
        .await;
        assert!(
            rejected(&result, MessagingError::ReplyPhraseRevisionConflict),
            "{result:?}"
        );
        assert_eq!(inner.find(COACH, pid(1)).await.unwrap(), Some(winner));
    }
}
