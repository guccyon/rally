use domain::messaging::{
    CoachReplyPhrase, CoachReplyPhraseBody, CoachReplyPhraseChange, CoachReplyPhraseRevision,
    CoachReplyPhraseTitle, MessagingError,
};

use super::{
    CoachReplyPhraseRepository, ReplyPhraseSaveError, UpdateMyReplyPhraseCommand,
    UpdateMyReplyPhraseError,
};
use crate::clock::Clock;

/// 定型文を直すユースケース（admin-web の `updateMyReplyPhrase`。コーチが呼ぶ）。行動イベントも境界間イベントも
/// 発火しない。
///
/// 誤りを返す順: 題・本文の誤り → 版 0（どの定型文の版でもないので
/// [`domain::messaging::MessagingError::ReplyPhraseRevisionConflict`]）→ 無い・ほかのコーチの定型文
/// （[`domain::messaging::MessagingError::ReplyPhraseNotFound`]。在ることを明かさない）→ 版違い（同じ衝突）。
/// 合えば domain の `decide_update` どおり版 +1・`updated_at` は今・`created_at` はそのまま（内容が同じでも版は
/// 上げる）。保存先が同時の 2 つ目を断った衝突も同じ衝突で返す。応答は直した定型文。
pub struct UpdateMyReplyPhrase<P, C> {
    phrases: P,
    clock: C,
}

impl<P, C> UpdateMyReplyPhrase<P, C>
where
    P: CoachReplyPhraseRepository,
    C: Clock,
{
    pub fn new(phrases: P, clock: C) -> Self {
        Self { phrases, clock }
    }

    pub async fn execute(
        &self,
        command: UpdateMyReplyPhraseCommand,
    ) -> Result<CoachReplyPhrase, UpdateMyReplyPhraseError> {
        let title = CoachReplyPhraseTitle::parse(&command.title)?;
        let body = CoachReplyPhraseBody::parse(&command.body)?;
        // 版は 1 から。0 はどの定型文の版でもないので、衝突として断る
        let expected = CoachReplyPhraseRevision::new(command.expected_revision)
            .ok_or(MessagingError::ReplyPhraseRevisionConflict)?;
        let current = self.phrases.find(command.coach, command.phrase_id).await?;
        let change = CoachReplyPhrase::decide_update(
            current.as_ref(),
            expected,
            title,
            body,
            self.clock.now(),
        )?;
        // decide_update が返すのは Update だけ。無いはずの Update 以外は版の衝突として扱う
        let CoachReplyPhraseChange::Update(updated) = &change else {
            return Err(MessagingError::ReplyPhraseRevisionConflict.into());
        };
        match self.phrases.apply(command.coach, &change, expected).await {
            Ok(()) => Ok(updated.clone()),
            Err(ReplyPhraseSaveError::Conflict) => {
                Err(MessagingError::ReplyPhraseRevisionConflict.into())
            }
            Err(ReplyPhraseSaveError::Unavailable(error)) => Err(error.into()),
        }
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
    fn use_case<P: CoachReplyPhraseRepository>(repo: P) -> UpdateMyReplyPhrase<P, FixedClock> {
        UpdateMyReplyPhrase::new(repo, FixedClock(at(500)))
    }

    fn command(id: u128, title: &str, body: &str, expected: u32) -> UpdateMyReplyPhraseCommand {
        UpdateMyReplyPhraseCommand {
            coach: COACH,
            phrase_id: pid(id),
            title: title.to_owned(),
            body: body.to_owned(),
            expected_revision: expected,
        }
    }

    fn rejected(
        result: &Result<impl std::fmt::Debug, UpdateMyReplyPhraseError>,
        error: MessagingError,
    ) -> bool {
        matches!(result, Err(UpdateMyReplyPhraseError::Rejected(e)) if *e == error)
    }

    async fn stored(
        repo: &InMemoryCoachReplyPhraseRepository,
        id: u128,
    ) -> Option<CoachReplyPhrase> {
        repo.find(COACH, pid(id)).await.unwrap()
    }

    fn mine() -> CoachReplyPhrase {
        phrase(1, COACH, "前の題", "前の本文", 2, 10, 20)
    }

    // 直す: 版 +1・updated_at = 今・created_at はそのまま・書いたとおり。応答と保存が一致
    #[tokio::test]
    async fn updates_with_the_next_revision() {
        let repo = InMemoryCoachReplyPhraseRepository::with_phrases([mine()]);
        let updated = use_case(repo.clone())
            .execute(command(1, " 後の題\n", "\n後の本文 ", 2))
            .await
            .unwrap();
        let expected = phrase(1, COACH, " 後の題\n", "\n後の本文 ", 3, 10, 500);
        assert_eq!(updated, expected);
        assert_eq!(stored(&repo, 1).await, Some(expected));
    }

    // 内容が同じでも版を上げ、updated_at を今にする
    #[tokio::test]
    async fn identical_content_still_bumps_the_revision() {
        let repo = InMemoryCoachReplyPhraseRepository::with_phrases([mine()]);
        let updated = use_case(repo.clone())
            .execute(command(1, "前の題", "前の本文", 2))
            .await
            .unwrap();
        assert_eq!(updated, phrase(1, COACH, "前の題", "前の本文", 3, 10, 500));
        assert_eq!(stored(&repo, 1).await, Some(updated));
    }

    // 無い定型文は NotFound
    #[tokio::test]
    async fn a_missing_phrase_is_not_found() {
        let repo = InMemoryCoachReplyPhraseRepository::default();
        let result = use_case(repo.clone())
            .execute(command(404, "題", "本文", 1))
            .await;
        assert!(
            rejected(&result, MessagingError::ReplyPhraseNotFound),
            "{result:?}"
        );
        assert!(repo.list_by_coach(COACH).await.unwrap().is_empty());
    }

    // ほかのコーチの phrase_id は NotFound（版が合っていても）で、相手の定型文は変わらない
    #[tokio::test]
    async fn another_coachs_phrase_is_not_found_and_untouched() {
        let theirs = phrase(9, OTHER_COACH, "ほかのコーチ", "本文", 1, 1, 1);
        let repo = InMemoryCoachReplyPhraseRepository::with_phrases([theirs.clone()]);
        let result = use_case(repo.clone())
            .execute(command(9, "乗っ取り", "本文", 1))
            .await;
        assert!(
            rejected(&result, MessagingError::ReplyPhraseNotFound),
            "{result:?}"
        );
        assert_eq!(repo.find(OTHER_COACH, pid(9)).await.unwrap(), Some(theirs));
        assert!(repo.list_by_coach(COACH).await.unwrap().is_empty());
    }

    // 版違い（古い・新しい・大きく違う・0）は RevisionConflict で、定型文は変わらない
    #[tokio::test]
    async fn a_wrong_revision_conflicts_and_changes_nothing() {
        for expected in [0, 1, 3, 99] {
            let repo = InMemoryCoachReplyPhraseRepository::with_phrases([mine()]);
            let result = use_case(repo.clone())
                .execute(command(1, "後", "後", expected))
                .await;
            assert!(
                rejected(&result, MessagingError::ReplyPhraseRevisionConflict),
                "{expected}: {result:?}"
            );
            assert_eq!(stored(&repo, 1).await, Some(mine()), "{expected}");
        }
    }

    // 題・本文の誤りは版・存在より先に返す（無い定型文・古い版・版 0 でも入力の誤り）
    #[tokio::test]
    async fn input_errors_come_before_revision_and_existence() {
        let cases = [
            ("", "本文", MessagingError::EmptyReplyPhraseTitle),
            (" \n　", "本文", MessagingError::EmptyReplyPhraseTitle),
            ("題", "", MessagingError::EmptyReplyPhraseBody),
            ("題", "\n 　", MessagingError::EmptyReplyPhraseBody),
        ];
        let too_long_title = "あ".repeat(51);
        let too_long_body = "あ".repeat(201);
        let long_cases = [
            (
                too_long_title.as_str(),
                "本文",
                MessagingError::ReplyPhraseTitleTooLong { max: 50 },
            ),
            (
                "題",
                too_long_body.as_str(),
                MessagingError::ReplyPhraseBodyTooLong { max: 200 },
            ),
        ];
        for (title, body, error) in cases.into_iter().chain(long_cases) {
            // 無い定型文（ほかのコーチのものも同じ）・古い版・版 0
            for (id, expected) in [(404, 1), (1, 1), (1, 0)] {
                let repo = InMemoryCoachReplyPhraseRepository::with_phrases([mine()]);
                let result = use_case(repo.clone())
                    .execute(command(id, title, body, expected))
                    .await;
                assert!(
                    rejected(&result, error.clone()),
                    "{title:?} {body:?} id={id} expected={expected}: {result:?}"
                );
                assert_eq!(stored(&repo, 1).await, Some(mine()));
            }
        }
        let theirs = InMemoryCoachReplyPhraseRepository::with_phrases([phrase(
            9,
            OTHER_COACH,
            "題",
            "本文",
            1,
            1,
            1,
        )]);
        let result = use_case(theirs).execute(command(9, "", "本文", 1)).await;
        assert!(
            rejected(&result, MessagingError::EmptyReplyPhraseTitle),
            "{result:?}"
        );
    }

    // 境目: 題 50・本文 200 は通り、51・201 は断る（定型文は変わらない）
    #[tokio::test]
    async fn the_text_limits_are_50_and_200() {
        let repo = InMemoryCoachReplyPhraseRepository::with_phrases([mine()]);
        let result = use_case(repo.clone())
            .execute(command(1, &"あ".repeat(51), "本文", 2))
            .await;
        assert!(result.is_err());
        let result = use_case(repo.clone())
            .execute(command(1, "題", &"あ".repeat(201), 2))
            .await;
        assert!(result.is_err());
        assert_eq!(stored(&repo, 1).await, Some(mine()));
        let updated = use_case(repo.clone())
            .execute(command(1, &"あ".repeat(50), &"い".repeat(200), 2))
            .await
            .unwrap();
        assert_eq!(updated.revision().get(), 3);
    }

    // 同じコーチのほかの定型文・ほかのコーチの定型文は変わらない
    #[tokio::test]
    async fn other_phrases_are_untouched() {
        let sibling = phrase(2, COACH, "別の題", "別の本文", 5, 30, 40);
        let theirs = phrase(1, OTHER_COACH, "ほかのコーチ", "本文", 2, 1, 1);
        let repo = InMemoryCoachReplyPhraseRepository::with_phrases([
            mine(),
            sibling.clone(),
            theirs.clone(),
        ]);
        use_case(repo.clone())
            .execute(command(1, "後", "後", 2))
            .await
            .unwrap();
        assert_eq!(stored(&repo, 2).await, Some(sibling));
        assert_eq!(repo.find(OTHER_COACH, pid(1)).await.unwrap(), Some(theirs));
    }

    // 同時の 2 つ目: 読んだ版は合っていたが書く前にほかの画面が直した → 保存先の Conflict は RevisionConflict になり、
    // 先に直された定型文が残る
    #[tokio::test]
    async fn a_conflict_from_the_repository_is_a_revision_conflict() {
        let winner = phrase(1, COACH, "先に直された", "本文", 3, 10, 400);
        let inner = InMemoryCoachReplyPhraseRepository::with_phrases([winner.clone()]);
        let result = use_case(StaleFind {
            inner: inner.clone(),
            stale: Some(mine()),
        })
        .execute(command(1, "遅れた", "本文", 2))
        .await;
        assert!(
            rejected(&result, MessagingError::ReplyPhraseRevisionConflict),
            "{result:?}"
        );
        assert_eq!(stored(&inner, 1).await, Some(winner));
    }
}
