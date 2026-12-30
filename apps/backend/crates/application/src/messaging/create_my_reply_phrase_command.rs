use domain::identity::AccountId;

/// 定型文を作る入力。`coach` は認証したアカウント（役割の確認は境界が行う）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateMyReplyPhraseCommand {
    pub coach: AccountId,
    /// 書かれた題（書いたとおり。空白だけは不可）
    pub title: String,
    /// 書かれた本文（書いたとおり。空白だけは不可）
    pub body: String,
}
