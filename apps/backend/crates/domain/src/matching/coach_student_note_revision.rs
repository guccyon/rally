/// コーチの生徒のメモの版（revision）。1 から始まり、直すたびに 1 ずつ増える。保存・削除で画面が送り返し、
/// ほかの画面で直されたメモを黙って上書きしないために使う（楽観的な排他）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct CoachStudentNoteRevision(u32);

impl CoachStudentNoteRevision {
    /// 作ったばかりのメモの版。
    pub const FIRST: Self = Self(1);

    /// 版 `n`。0 は版ではない（1 から）ので `None`。
    pub fn new(n: u32) -> Option<Self> {
        (n >= 1).then_some(Self(n))
    }

    pub fn get(self) -> u32 {
        self.0
    }

    /// 直したあとの版。
    pub fn next(self) -> Self {
        Self(self.0 + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_at_one_and_zero_is_not_a_revision() {
        assert_eq!(CoachStudentNoteRevision::FIRST.get(), 1);
        assert_eq!(CoachStudentNoteRevision::new(0), None, "版は 1 から");
        assert_eq!(
            CoachStudentNoteRevision::new(1),
            Some(CoachStudentNoteRevision::FIRST)
        );
        assert_eq!(CoachStudentNoteRevision::new(7).unwrap().get(), 7);
    }

    #[test]
    fn next_adds_one() {
        let two = CoachStudentNoteRevision::FIRST.next();
        assert_eq!(two.get(), 2);
        assert_eq!(two.next().get(), 3);
        assert_ne!(two, CoachStudentNoteRevision::FIRST);
    }
}
