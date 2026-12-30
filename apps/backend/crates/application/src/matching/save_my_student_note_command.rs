use domain::identity::AccountId;

/// 生徒のメモを保存する入力。`coach` は認証したアカウント（役割の確認は境界が行う）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveMyStudentNoteCommand {
    pub coach: AccountId,
    pub student: AccountId,
    /// 書かれた本文。空白だけなら「メモを消す」意味になる
    pub body: String,
    /// 画面が開いたときの版。メモが無かったなら `None`
    pub expected_revision: Option<u32>,
}
