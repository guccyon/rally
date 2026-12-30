use super::MessagingError;

/// コーチの定型文の題。空白だけは不可で、1〜50 コードポイント。書いたとおりに保つ（前後の空白も改行も切らない）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoachReplyPhraseTitle(String);

impl CoachReplyPhraseTitle {
    /// 題の長さの上限（Unicode のコードポイント）。
    pub const MAX_CHARS: usize = 50;

    /// 書かれた題から作る。空白（改行・全角空白を含む）だけなら [`MessagingError::EmptyReplyPhraseTitle`]
    /// （長さにかかわらず）。長さは書いたとおり（前後の空白を含めて）コードポイントで数え、[`Self::MAX_CHARS`] を
    /// 超えれば [`MessagingError::ReplyPhraseTitleTooLong`]。
    pub fn parse(raw: &str) -> Result<Self, MessagingError> {
        if raw.trim().is_empty() {
            return Err(MessagingError::EmptyReplyPhraseTitle);
        }
        if raw.chars().count() > Self::MAX_CHARS {
            return Err(MessagingError::ReplyPhraseTitleTooLong {
                max: Self::MAX_CHARS,
            });
        }
        Ok(Self(raw.to_owned()))
    }

    /// 書いたとおりの題。
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(raw: &str) -> Result<CoachReplyPhraseTitle, MessagingError> {
        CoachReplyPhraseTitle::parse(raw)
    }

    #[test]
    fn max_is_50_code_points() {
        assert_eq!(CoachReplyPhraseTitle::MAX_CHARS, 50);
    }

    // 終わりの条件: 0 → Empty、1・50 は通り、51 は TooLong { max: 50 }
    #[test]
    fn boundaries_are_0_1_50_51_code_points() {
        assert_eq!(parse(""), Err(MessagingError::EmptyReplyPhraseTitle));
        assert_eq!(parse("あ").unwrap().as_str(), "あ");
        let fifty = "あ".repeat(50);
        assert_eq!(parse(&fifty).unwrap().as_str(), fifty);
        assert_eq!(
            parse(&"あ".repeat(51)),
            Err(MessagingError::ReplyPhraseTitleTooLong { max: 50 })
        );
    }

    // 数えるのはバイトでも UTF-16 でもなくコードポイント: 絵文字（4 バイト・サロゲートペア）も 1
    #[test]
    fn counts_code_points_not_bytes_or_utf16_units() {
        let fifty = "😀".repeat(50);
        assert_eq!(parse(&fifty).unwrap().as_str(), fifty);
        assert_eq!(
            parse(&"😀".repeat(51)),
            Err(MessagingError::ReplyPhraseTitleTooLong { max: 50 })
        );
        // 1 文字に見える「é」（e + 結合文字）は 2 コードポイント: 25 個で 50（通る）、26 個で 52（長すぎ）
        assert!(parse(&"e\u{301}".repeat(25)).is_ok());
        assert_eq!(
            parse(&"e\u{301}".repeat(26)),
            Err(MessagingError::ReplyPhraseTitleTooLong { max: 50 })
        );
        // 半角・全角・絵文字が混ざっても数は同じ
        let mixed = format!("{}{}{}", "a".repeat(20), "あ".repeat(20), "😀".repeat(10));
        assert_eq!(parse(&mixed).unwrap().as_str(), mixed);
        assert!(parse(&format!("{mixed}ｱ")).is_err());
    }

    // 空白だけ（半角・全角・改行・タブ）は不可。長さにかかわらず Empty（TooLong にしない）
    #[test]
    fn whitespace_only_is_empty() {
        for raw in [" ", "　", "\n", "\r\n", "\t", " \n　\t ", &" ".repeat(51)] {
            assert_eq!(
                parse(raw),
                Err(MessagingError::EmptyReplyPhraseTitle),
                "{raw:?}"
            );
        }
    }

    // 書いたとおりに保つ: 前後の空白・改行を切らない
    #[test]
    fn keeps_surrounding_whitespace_and_newlines() {
        for raw in [
            " 持ち物",
            "持ち物 ",
            "　持ち物　",
            "\n持ち物\n",
            " 持ち物\n",
            "持ち\n物",
        ] {
            assert_eq!(parse(raw).unwrap().as_str(), raw, "{raw:?}");
        }
    }

    // 上限は前後の空白も数える: 空白込みで 50 は通り、51 は長すぎ
    #[test]
    fn surrounding_whitespace_counts_toward_the_limit() {
        let padded_50 = format!(" {} ", "あ".repeat(48));
        assert_eq!(parse(&padded_50).unwrap().as_str(), padded_50);
        let padded_51 = format!(" {} ", "あ".repeat(49));
        assert_eq!(
            parse(&padded_51),
            Err(MessagingError::ReplyPhraseTitleTooLong { max: 50 })
        );
    }
}
