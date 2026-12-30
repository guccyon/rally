use domain::{identity::AccountId, messaging::CoachReplyPhraseId};

/// 定型文を消す入力。`coach` は認証したアカウント。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteMyReplyPhraseCommand {
    pub coach: AccountId,
    pub phrase_id: CoachReplyPhraseId,
    /// 画面が開いたときの版（1 から。0 は衝突として断る）
    pub expected_revision: u32,
}
