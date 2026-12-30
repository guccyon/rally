//! コーチの定型文のユースケースの試験が共有する準備（試験だけ。`mod.rs` に `#[cfg(test)] mod reply_phrase_test_support;`）。
//!
//! 受け入れの試験（作り手より先に書いた）が使う、作り手が満たす形:
//! - `InMemoryCoachReplyPhraseRepository`: `Default + Clone`、`with_phrases(impl IntoIterator<Item = CoachReplyPhrase>) -> Self`
//! - ユースケースの `new`: `ListMyReplyPhrases::new(phrases)`・`CreateMyReplyPhrase::new(phrases, clock)`・
//!   `UpdateMyReplyPhrase::new(phrases, clock)`・`DeleteMyReplyPhrase::new(phrases)`
//! - 誤りの型はどれも `Rejected(MessagingError)` と `Unavailable(Unavailable)`（判定の違反・保存先が断った衝突は
//!   `Rejected`。手本の生徒のメモの `SaveMyStudentNoteError` と同じ）
//! - 作る定型文の ID はユースケースが決める（試験は決まった値を当てにせず、返った値と保存先を突き合わせる）

use std::time::{Duration, SystemTime};

use domain::{
    identity::AccountId,
    messaging::{
        CoachReplyPhrase, CoachReplyPhraseBody, CoachReplyPhraseChange, CoachReplyPhraseId,
        CoachReplyPhraseRevision, CoachReplyPhraseTitle,
    },
};

use super::{
    CoachReplyPhraseRepository, NewCoachReplyPhrase, ReplyPhraseCreateError, ReplyPhraseSaveError,
};
use crate::{Unavailable, in_memory::InMemoryCoachReplyPhraseRepository};

pub(super) const COACH: AccountId = AccountId::from_u128(1);
pub(super) const OTHER_COACH: AccountId = AccountId::from_u128(2);

pub(super) fn at(secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
}

pub(super) fn pid(n: u128) -> CoachReplyPhraseId {
    CoachReplyPhraseId::from_u128(n)
}

pub(super) fn revision(n: u32) -> CoachReplyPhraseRevision {
    CoachReplyPhraseRevision::new(n).unwrap()
}

/// 定型文 `id`。最初に作ったのが `created`・最後に直したのが `updated`（秒）。
pub(super) fn phrase(
    id: u128,
    coach: AccountId,
    title: &str,
    body: &str,
    rev: u32,
    created: u64,
    updated: u64,
) -> CoachReplyPhrase {
    CoachReplyPhrase::restore(
        pid(id),
        coach,
        CoachReplyPhraseTitle::parse(title).unwrap(),
        CoachReplyPhraseBody::parse(body).unwrap(),
        revision(rev),
        at(created),
        at(updated),
    )
}

/// コーチ `coach` の定型文 `n` 件（ID は 1000 から）。
pub(super) fn many(coach: AccountId, n: u128) -> Vec<CoachReplyPhrase> {
    (0..n)
        .map(|i| {
            phrase(
                1000 + i,
                coach,
                &format!("題{i}"),
                &format!("本文{i}"),
                1,
                10 + i as u64,
                10 + i as u64,
            )
        })
        .collect()
}

/// 読んだ時は `stale` の定型文（無ければ `None`）が見えたが、書く前にほかの画面が先に直した・消した（同時の保存）
/// 様子を作る包み。`find` だけが古い値を返し、ほかは `inner` に渡る。
pub(super) struct StaleFind {
    pub inner: InMemoryCoachReplyPhraseRepository,
    pub stale: Option<CoachReplyPhrase>,
}

impl CoachReplyPhraseRepository for StaleFind {
    async fn list_by_coach(&self, coach: AccountId) -> Result<Vec<CoachReplyPhrase>, Unavailable> {
        self.inner.list_by_coach(coach).await
    }
    async fn find(
        &self,
        _coach: AccountId,
        _id: CoachReplyPhraseId,
    ) -> Result<Option<CoachReplyPhrase>, Unavailable> {
        Ok(self.stale.clone())
    }
    async fn create(
        &self,
        draft: NewCoachReplyPhrase,
    ) -> Result<CoachReplyPhrase, ReplyPhraseCreateError> {
        self.inner.create(draft).await
    }
    async fn apply(
        &self,
        coach: AccountId,
        change: &CoachReplyPhraseChange,
        previous: CoachReplyPhraseRevision,
    ) -> Result<(), ReplyPhraseSaveError> {
        self.inner.apply(coach, change, previous).await
    }
}
