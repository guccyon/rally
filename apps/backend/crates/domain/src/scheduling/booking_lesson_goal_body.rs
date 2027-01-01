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
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(BookingLessonGoalBodyError::Empty);
        }
        if trimmed.chars().count() > Self::MAX_CHARS {
            return Err(BookingLessonGoalBodyError::TooLong {
                max: Self::MAX_CHARS,
            });
        }
        Ok(Self(trimmed.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_and_keeps_newlines() {
        assert_eq!(
            BookingLessonGoalBody::parse("  サーブを見てほしい\n二つ目は後で  \n")
                .unwrap()
                .as_str(),
            "サーブを見てほしい\n二つ目は後で"
        );
    }

    #[test]
    fn empty_or_blank_only_is_empty() {
        for raw in ["", " ", "\n\t", " \n\t　"] {
            assert_eq!(
                BookingLessonGoalBody::parse(raw),
                Err(BookingLessonGoalBodyError::Empty),
                "{raw:?}"
            );
        }
    }

    #[test]
    fn counts_chars_not_bytes_up_to_300() {
        assert_eq!(BookingLessonGoalBody::MAX_CHARS, 300);
        // 1 文字 3 バイトの文字で 300 文字（900 バイト）は通る
        assert!(BookingLessonGoalBody::parse(&"あ".repeat(300)).is_ok());
        assert_eq!(
            BookingLessonGoalBody::parse(&"あ".repeat(301)),
            Err(BookingLessonGoalBodyError::TooLong { max: 300 })
        );
        // 絵文字（1 スカラー値 4 バイト）も 1 文字
        assert!(BookingLessonGoalBody::parse(&"😀".repeat(300)).is_ok());
        assert_eq!(
            BookingLessonGoalBody::parse(&"😀".repeat(301)),
            Err(BookingLessonGoalBodyError::TooLong { max: 300 })
        );
    }

    #[test]
    fn surrounding_whitespace_is_not_counted() {
        let raw = format!(" \n{}\n ", "あ".repeat(300));
        assert_eq!(
            BookingLessonGoalBody::parse(&raw)
                .unwrap()
                .as_str()
                .chars()
                .count(),
            300
        );
        // 途中の空白と改行は数える
        assert_eq!(
            BookingLessonGoalBody::parse(&format!("{}\n{}", "あ".repeat(150), "い".repeat(150))),
            Err(BookingLessonGoalBodyError::TooLong { max: 300 })
        );
    }
}
