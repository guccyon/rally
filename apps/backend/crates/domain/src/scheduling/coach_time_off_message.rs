// 受け入れの試験（先に置いた）。本体（`CoachTimeOffMessage`・`parse`・`as_str`・`MAX_CHARS`）はこの上に実装で足す。

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheduling::CoachTimeOffNoticeError;

    fn parse(raw: &str) -> Result<CoachTimeOffMessage, CoachTimeOffNoticeError> {
        CoachTimeOffMessage::parse(Some(raw.to_owned()))
    }

    #[test]
    fn max_chars_is_one_hundred() {
        assert_eq!(CoachTimeOffMessage::MAX_CHARS, 100);
    }

    #[test]
    fn none_and_blank_are_no_message() {
        assert_eq!(CoachTimeOffMessage::parse(None).unwrap().as_str(), None);
        for blank in ["", " ", "   ", "\n\t", "\u{3000}"] {
            assert_eq!(parse(blank).unwrap().as_str(), None, "{blank:?}");
        }
    }

    #[test]
    fn a_message_is_kept_as_written() {
        assert_eq!(
            parse("4/5 から旅行です。").unwrap().as_str(),
            Some("4/5 から旅行です。")
        );
    }

    #[test]
    fn exactly_one_hundred_chars_is_accepted_and_one_hundred_and_one_is_not() {
        assert_eq!(
            parse(&"あ".repeat(100))
                .unwrap()
                .as_str()
                .map(|s| s.chars().count()),
            Some(100)
        );
        assert_eq!(
            parse(&"あ".repeat(101)),
            Err(CoachTimeOffNoticeError::MessageTooLong)
        );
    }

    #[test]
    fn length_counts_characters_not_bytes() {
        // 1 文字が 4 バイトの絵文字でも 100 個までは通る（バイト数 400）
        assert!(parse(&"🎾".repeat(100)).is_ok());
        assert_eq!(
            parse(&"🎾".repeat(101)),
            Err(CoachTimeOffNoticeError::MessageTooLong)
        );
    }
}
