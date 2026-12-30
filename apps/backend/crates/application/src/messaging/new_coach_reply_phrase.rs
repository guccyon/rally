use std::time::SystemTime;

use domain::{
    identity::AccountId,
    messaging::{CoachReplyPhraseBody, CoachReplyPhraseId, CoachReplyPhraseTitle},
};

/// 作る定型文の下書き（保存先が件数を数えてから、domain の判定で版 1 の定型文にする）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCoachReplyPhrase {
    pub id: CoachReplyPhraseId,
    pub coach: AccountId,
    pub title: CoachReplyPhraseTitle,
    pub body: CoachReplyPhraseBody,
    pub now: SystemTime,
}
