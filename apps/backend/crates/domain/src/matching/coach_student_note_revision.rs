// 受け入れの試験（作り手より先に書いた）。型の本体は作り手がこのファイルの上に足す。
// 形は t-602 design/architecture.md 第 2 版 §3.2: `CoachStudentNoteRevision(u32)`（1 から）。
// 作り手が満たす形: `FIRST`・`new(u32) -> Option<Self>`（0 は None）・`get() -> u32`・`next() -> Self`。
// 派生は `Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord`。

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_at_one_and_zero_is_not_a_revision() {
        assert_eq!(CoachStudentNoteRevision::FIRST.get(), 1);
        assert_eq!(CoachStudentNoteRevision::new(0), None, "版は 1 から");
        assert_eq!(CoachStudentNoteRevision::new(1), Some(CoachStudentNoteRevision::FIRST));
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
