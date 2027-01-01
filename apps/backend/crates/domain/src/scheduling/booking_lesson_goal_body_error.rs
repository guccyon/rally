/// [`super::BookingLessonGoalBody::parse`] の違反。利用者に見せる文言と HTTP の状態は境界（interface）が変種から決める。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BookingLessonGoalBodyError {
    /// 前後の空白を除いて空
    Empty,
    /// 長すぎる（`max` 文字まで）
    TooLong { max: usize },
}
