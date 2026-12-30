use super::{CoachReplyPhrase, CoachReplyPhraseId};

/// 直す・消すの判定の結果（保存先に何をするか）。DB に触れない判定の出力で、保存先が前の版を条件に実行する。
/// 作る（版 1）の判定は [`CoachReplyPhrase::decide_create`] が定型文そのものを返す。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoachReplyPhraseChange {
    /// 直す（版 n+1）
    Update(CoachReplyPhrase),
    /// 消す
    Delete { id: CoachReplyPhraseId },
    /// 何もしない
    Unchanged,
}
