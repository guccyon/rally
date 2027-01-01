use super::BookingPracticeBodyError;

/// コーチが残す「次までの練習」の本文。前後の空白を除いて持ち、改行は残す。
/// 1 文字以上 [`BookingPracticeBody::MAX_CHARS`] 文字まで（Unicode のスカラー値で数える。DB の CHECK と契約の `maxLength` と同じ上限）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookingPracticeBody(String);

impl BookingPracticeBody {
    /// 本文の上限（文字数）。
    pub const MAX_CHARS: usize = 300;

    /// 書いた本文 `raw` から作る。前後の空白を除いて空なら [`BookingPracticeBodyError::Empty`]、
    /// 上限を超えたら [`BookingPracticeBodyError::TooLong`]。
    pub fn parse(raw: &str) -> Result<Self, BookingPracticeBodyError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(BookingPracticeBodyError::Empty);
        }
        if trimmed.chars().count() > Self::MAX_CHARS {
            return Err(BookingPracticeBodyError::TooLong {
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
    use crate::scheduling::BookingPracticeBodyError;

    #[test]
    fn trims_and_keeps_newlines() {
        assert_eq!(
            BookingPracticeBody::parse("  素振りを 50 回\n二つ目は壁打ち  \n")
                .unwrap()
                .as_str(),
            "素振りを 50 回\n二つ目は壁打ち"
        );
    }

    #[test]
    fn empty_or_blank_only_is_empty() {
        for raw in ["", " ", "\n\t", " \n\t　", "\r\n"] {
            assert_eq!(
                BookingPracticeBody::parse(raw),
                Err(BookingPracticeBodyError::Empty),
                "{raw:?}"
            );
        }
    }

    #[test]
    fn max_is_300_scalar_values_not_bytes() {
        assert_eq!(BookingPracticeBody::MAX_CHARS, 300);
        assert!(BookingPracticeBody::parse("a").is_ok());
        // 300 は通り 301 で TooLong（境目）
        assert!(BookingPracticeBody::parse(&"あ".repeat(300)).is_ok());
        assert_eq!(
            BookingPracticeBody::parse(&"あ".repeat(301)),
            Err(BookingPracticeBodyError::TooLong { max: 300 })
        );
        // 絵文字（1 スカラー値 4 バイト）も 1 文字
        assert!(BookingPracticeBody::parse(&"😀".repeat(300)).is_ok());
        assert_eq!(
            BookingPracticeBody::parse(&"😀".repeat(301)),
            Err(BookingPracticeBodyError::TooLong { max: 300 })
        );
    }

    #[test]
    fn surrounding_whitespace_is_not_counted_but_inner_newlines_are() {
        let raw = format!(" \n{}\n ", "あ".repeat(300));
        assert_eq!(
            BookingPracticeBody::parse(&raw)
                .unwrap()
                .as_str()
                .chars()
                .count(),
            300
        );
        // 途中の改行は 1 文字に数える: 150 + 改行 + 150 = 301
        assert_eq!(
            BookingPracticeBody::parse(&format!("{}\n{}", "あ".repeat(150), "い".repeat(150))),
            Err(BookingPracticeBodyError::TooLong { max: 300 })
        );
        assert!(
            BookingPracticeBody::parse(&format!("{}\n{}", "あ".repeat(150), "い".repeat(149)))
                .is_ok()
        );
    }
}
