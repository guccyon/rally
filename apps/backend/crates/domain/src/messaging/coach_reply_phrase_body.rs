use super::MessagingError;

/// コーチの定型文の本文。空白だけは不可で、1〜200 コードポイント。書いたとおりに保つ（前後の空白も改行も切らない）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoachReplyPhraseBody(String);

impl CoachReplyPhraseBody {
    /// 本文の長さの上限（Unicode のコードポイント）。
    pub const MAX_CHARS: usize = 200;

    /// 書かれた本文から作る。空白（改行・全角空白を含む）だけなら [`MessagingError::EmptyReplyPhraseBody`]
    /// （長さにかかわらず）。長さは書いたとおり（前後の空白を含めて）コードポイントで数え、[`Self::MAX_CHARS`] を
    /// 超えれば [`MessagingError::ReplyPhraseBodyTooLong`]。
    pub fn parse(raw: &str) -> Result<Self, MessagingError> {
        if raw.trim().is_empty() {
            return Err(MessagingError::EmptyReplyPhraseBody);
        }
        if raw.chars().count() > Self::MAX_CHARS {
            return Err(MessagingError::ReplyPhraseBodyTooLong {
                max: Self::MAX_CHARS,
            });
        }
        Ok(Self(raw.to_owned()))
    }

    /// 書いたとおりの本文。
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(raw: &str) -> Result<CoachReplyPhraseBody, MessagingError> {
        CoachReplyPhraseBody::parse(raw)
    }

    #[test]
    fn max_is_200_code_points() {
        assert_eq!(CoachReplyPhraseBody::MAX_CHARS, 200);
    }

    // 終わりの条件: 0 → Empty、1・200 は通り、201 は TooLong { max: 200 }
    #[test]
    fn boundaries_are_0_1_200_201_code_points() {
        assert_eq!(parse(""), Err(MessagingError::EmptyReplyPhraseBody));
        assert_eq!(parse("あ").unwrap().as_str(), "あ");
        let full = "あ".repeat(200);
        assert_eq!(parse(&full).unwrap().as_str(), full);
        assert_eq!(
            parse(&"あ".repeat(201)),
            Err(MessagingError::ReplyPhraseBodyTooLong { max: 200 })
        );
    }

    // 数えるのはバイトでも UTF-16 でもなくコードポイント
    #[test]
    fn counts_code_points_not_bytes_or_utf16_units() {
        let full = "😀".repeat(200);
        assert_eq!(parse(&full).unwrap().as_str(), full);
        assert_eq!(
            parse(&"😀".repeat(201)),
            Err(MessagingError::ReplyPhraseBodyTooLong { max: 200 })
        );
        assert!(parse(&"e\u{301}".repeat(100)).is_ok());
        assert_eq!(
            parse(&"e\u{301}".repeat(101)),
            Err(MessagingError::ReplyPhraseBodyTooLong { max: 200 })
        );
        // 改行も 1 コードポイント（\r\n は 2）
        assert!(parse(&"\r\nあ".repeat(66)).is_ok()); // 198
        assert!(parse(&format!("{}\r\n", "\r\nあ".repeat(66))).is_ok()); // 200
        assert!(parse(&format!("{}\r\nあ", "\r\nあ".repeat(66))).is_err()); // 201
    }

    // 空白だけ（半角・全角・改行・タブ）は不可。長さにかかわらず Empty
    #[test]
    fn whitespace_only_is_empty() {
        for raw in [
            " ",
            "　",
            "\n",
            "\r\n",
            "\t",
            " \n　\t ",
            &"\n".repeat(201),
            &"　".repeat(300),
        ] {
            assert_eq!(
                parse(raw),
                Err(MessagingError::EmptyReplyPhraseBody),
                "{} 文字",
                raw.chars().count()
            );
        }
    }

    // 書いたとおりに保つ: 前後の空白・改行・途中の改行を切らない
    #[test]
    fn keeps_surrounding_whitespace_and_newlines() {
        for raw in [
            " 持ち物は\n・ラケット\n・タオル\n",
            "\n\n本文",
            "本文　",
            "　本文",
            "一行目\r\n二行目\r\n",
        ] {
            assert_eq!(parse(raw).unwrap().as_str(), raw, "{raw:?}");
        }
    }

    // 上限は前後の空白も数える
    #[test]
    fn surrounding_whitespace_counts_toward_the_limit() {
        let padded_200 = format!("\n{}\n", "あ".repeat(198));
        assert_eq!(parse(&padded_200).unwrap().as_str(), padded_200);
        assert_eq!(
            parse(&format!("\n{}\n", "あ".repeat(199))),
            Err(MessagingError::ReplyPhraseBodyTooLong { max: 200 })
        );
    }
}
