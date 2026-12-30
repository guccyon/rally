use domain::{identity::AccountId, messaging::CoachReplyPhraseId};

/// 定型文を直す入力。`coach` は認証したアカウント。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateMyReplyPhraseCommand {
    pub coach: AccountId,
    pub phrase_id: CoachReplyPhraseId,
    pub title: String,
    pub body: String,
    /// 画面が開いたときの版（1 から。0 は衝突として断る）
    pub expected_revision: u32,
}
