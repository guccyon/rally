use domain::{identity::AccountId, messaging::CoachReplyPhrase};

use super::CoachReplyPhraseRepository;
use crate::Unavailable;

/// コーチの定型文の一覧のユースケース（admin-web の `listMyReplyPhrases`。コーチが呼ぶ）。照会だけで、何も保存しない。
///
/// 自分の定型文を全部（最大 30）、`created_at` の新しい順・同じなら `phrase_id` の順に返す。ほかのコーチのものは
/// 含めない。
pub struct ListMyReplyPhrases<P> {
    phrases: P,
}

impl<P: CoachReplyPhraseRepository> ListMyReplyPhrases<P> {
    pub fn new(phrases: P) -> Self {
        Self { phrases }
    }

    pub async fn execute(&self, coach: AccountId) -> Result<Vec<CoachReplyPhrase>, Unavailable> {
        // 並び（created_at の新しい順・同じなら phrase_id の順）は保存先のポートが約束する
        self.phrases.list_by_coach(coach).await
    }
}

#[cfg(test)]
mod tests {
    use domain::identity::AccountId;

    use super::*;
    use crate::{
        in_memory::InMemoryCoachReplyPhraseRepository, messaging::reply_phrase_test_support::*,
    };

    async fn ids(repo: InMemoryCoachReplyPhraseRepository, coach: AccountId) -> Vec<u128> {
        ListMyReplyPhrases::new(repo)
            .execute(coach)
            .await
            .unwrap()
            .iter()
            .map(|p| p.id().as_u128())
            .collect()
    }

    // 並び: created_at の新しい順、同じなら phrase_id の順。入れる順はわざと並びと違えて、並べるのがユースケースか
    // 保存先のどちらかで必ず固まるようにする（updated_at の順ではない）
    #[tokio::test]
    async fn newest_created_first_then_by_phrase_id() {
        let repo = InMemoryCoachReplyPhraseRepository::with_phrases([
            phrase(5, COACH, "古い", "本文", 1, 100, 900),
            phrase(9, COACH, "同じ時刻の後ろ", "本文", 1, 300, 300),
            phrase(3, COACH, "最新", "本文", 4, 400, 400),
            phrase(7, COACH, "同じ時刻の前", "本文", 2, 300, 350),
            phrase(1, COACH, "いちばん古い", "本文", 1, 50, 50),
        ]);
        assert_eq!(ids(repo, COACH).await, [3, 7, 9, 5, 1]);
    }

    // 本文は全文を載せる（呼び出しが一覧だけで入力欄に写せるように）
    #[tokio::test]
    async fn carries_the_whole_phrase() {
        let mine = phrase(1, COACH, " 持ち物\n", "ラケット\nタオル\n", 3, 10, 20);
        let repo = InMemoryCoachReplyPhraseRepository::with_phrases([mine.clone()]);
        let listed = ListMyReplyPhrases::new(repo).execute(COACH).await.unwrap();
        assert_eq!(listed, [mine]);
    }

    // ほかのコーチの定型文は自分の一覧に載らない
    #[tokio::test]
    async fn another_coachs_phrases_are_not_listed() {
        let repo = InMemoryCoachReplyPhraseRepository::with_phrases([
            phrase(1, COACH, "自分", "本文", 1, 10, 10),
            phrase(2, OTHER_COACH, "ほかのコーチ", "本文", 1, 20, 20),
        ]);
        assert_eq!(ids(repo.clone(), COACH).await, [1]);
        assert_eq!(ids(repo, OTHER_COACH).await, [2]);
    }

    // 無ければ空（持ち物のないコーチ・ほかのコーチだけが持つ場合）
    #[tokio::test]
    async fn no_phrases_is_empty() {
        let none = InMemoryCoachReplyPhraseRepository::default();
        assert!(ids(none, COACH).await.is_empty());
        let others = InMemoryCoachReplyPhraseRepository::with_phrases(many(OTHER_COACH, 3));
        assert!(ids(others, COACH).await.is_empty());
    }

    // 30 件を全部返す（ページングしない）
    #[tokio::test]
    async fn returns_all_30_without_paging() {
        let repo = InMemoryCoachReplyPhraseRepository::with_phrases(many(COACH, 30));
        assert_eq!(ids(repo, COACH).await.len(), 30);
    }

    // 照会だけで何も変えない
    #[tokio::test]
    async fn listing_changes_nothing() {
        let repo = InMemoryCoachReplyPhraseRepository::with_phrases(many(COACH, 3));
        let first = ListMyReplyPhrases::new(repo.clone())
            .execute(COACH)
            .await
            .unwrap();
        let second = ListMyReplyPhrases::new(repo).execute(COACH).await.unwrap();
        assert_eq!(first, second);
    }
}
