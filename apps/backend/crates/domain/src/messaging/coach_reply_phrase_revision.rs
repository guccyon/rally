/// コーチの定型文の版（revision）。1 から始まり、直すたびに 1 ずつ増える（内容が同じでも増える）。直す・消すで
/// 画面が送り返し、ほかの画面で直された定型文を黙って上書きしないために使う（楽観的な排他）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct CoachReplyPhraseRevision(u32);

impl CoachReplyPhraseRevision {
    /// 作ったばかりの定型文の版。
    pub const FIRST: Self = Self(1);

    /// 版 `n`。0 は版ではない（1 から）ので `None`。
    pub fn new(_n: u32) -> Option<Self> {
        todo!("実装の担い手が書く（CoachStudentNoteRevision と同じ形）")
    }

    pub fn get(self) -> u32 {
        todo!("実装の担い手が書く")
    }

    /// 直したあとの版。
    pub fn next(self) -> Self {
        todo!("実装の担い手が書く")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_at_one_and_zero_is_not_a_revision() {
        assert_eq!(CoachReplyPhraseRevision::FIRST.get(), 1);
        assert_eq!(CoachReplyPhraseRevision::new(0), None, "版は 1 から");
        assert_eq!(
            CoachReplyPhraseRevision::new(1),
            Some(CoachReplyPhraseRevision::FIRST)
        );
        assert_eq!(CoachReplyPhraseRevision::new(7).unwrap().get(), 7);
    }

    #[test]
    fn next_adds_one() {
        let two = CoachReplyPhraseRevision::FIRST.next();
        assert_eq!(two.get(), 2);
        assert_eq!(two.next().get(), 3);
        assert_ne!(two, CoachReplyPhraseRevision::FIRST);
    }
}
