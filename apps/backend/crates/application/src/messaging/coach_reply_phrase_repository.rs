use std::future::Future;

use domain::{
    identity::AccountId,
    messaging::{
        CoachReplyPhrase, CoachReplyPhraseChange, CoachReplyPhraseId, CoachReplyPhraseRevision,
    },
};

use super::{NewCoachReplyPhrase, ReplyPhraseCreateError, ReplyPhraseSaveError};
use crate::Unavailable;

/// コーチの定型文の保存先のポート。実装はテスト・ローカル起動用の
/// [`crate::in_memory::InMemoryCoachReplyPhraseRepository`]、Postgres の実装は後の子の `infra` が足す。
///
/// 読むのも書くのも、呼んだコーチの行だけ（コーチの ID で引く）。
pub trait CoachReplyPhraseRepository: Send + Sync {
    /// コーチ `coach` の定型文すべて。`created_at` の新しい順、同じなら `phrase_id` の順。
    fn list_by_coach(
        &self,
        coach: AccountId,
    ) -> impl Future<Output = Result<Vec<CoachReplyPhrase>, Unavailable>> + Send;

    /// コーチ `coach` の定型文 `id`。ほかのコーチのものは `None`。
    fn find(
        &self,
        coach: AccountId,
        id: CoachReplyPhraseId,
    ) -> impl Future<Output = Result<Option<CoachReplyPhrase>, Unavailable>> + Send;

    /// コーチごとの直列化の中で件数を数え、[`CoachReplyPhrase::decide_create`] で判定してから足す。
    fn create(
        &self,
        draft: NewCoachReplyPhrase,
    ) -> impl Future<Output = Result<CoachReplyPhrase, ReplyPhraseCreateError>> + Send;

    /// 判定の結果 `change`（Update・Delete。Unchanged は何もしない）をコーチ `coach` の行に反映する。`previous` は
    /// 判定のもとにした今の版。行の版が `previous` のときだけ反映し、0 行なら [`ReplyPhraseSaveError::Conflict`]。
    fn apply(
        &self,
        coach: AccountId,
        change: &CoachReplyPhraseChange,
        previous: CoachReplyPhraseRevision,
    ) -> impl Future<Output = Result<(), ReplyPhraseSaveError>> + Send;
}
