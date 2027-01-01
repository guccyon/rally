use super::BookingLessonGoalBodyError;

/// 生徒が書く「やりたいこと」の本文。前後の空白を除いて持ち、改行は残す。
/// 1 文字以上 [`BookingLessonGoalBody::MAX_CHARS`] 文字まで（Unicode のスカラー値で数える。DB の CHECK と契約の `maxLength` と同じ上限）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookingLessonGoalBody(String);

impl BookingLessonGoalBody {
    /// 本文の上限（文字数）。
    pub const MAX_CHARS: usize = 300;

    /// 書いた本文 `raw` から作る。前後の空白を除いて空なら [`BookingLessonGoalBodyError::Empty`]、
    /// 上限を超えたら [`BookingLessonGoalBodyError::TooLong`]。
    pub fn parse(raw: &str) -> Result<Self, BookingLessonGoalBodyError> {
        let _ = raw;
        todo!("t-700 の実装の仕事が書く")
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}
