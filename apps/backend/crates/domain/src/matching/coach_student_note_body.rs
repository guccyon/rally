use super::MatchingError;

/// コーチの生徒のメモの本文。空白だけでなく、2000 コードポイント以下。書いたとおりに保つ（前後の空白も切らない）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoachStudentNoteBody(String);

impl CoachStudentNoteBody {
    /// 本文の長さの上限（Unicode のコードポイント）。
    pub const MAX_CHARS: usize = 2000;
    /// 一覧の冒頭の長さの上限（コードポイント）。
    const EXCERPT_CHARS: usize = 100;

    /// 書かれた本文から作る。空白（改行・全角空白を含む）だけなら「メモなし」の意味で `Ok(None)`。長さは書いた
    /// とおり（前後の空白を含めて）コードポイントで数え、[`Self::MAX_CHARS`] を超えれば
    /// [`MatchingError::NoteTooLong`]。
    pub fn parse(raw: &str) -> Result<Option<Self>, MatchingError> {
        if raw.trim().is_empty() {
            return Ok(None);
        }
        if raw.chars().count() > Self::MAX_CHARS {
            return Err(MatchingError::NoteTooLong);
        }
        Ok(Some(Self(raw.to_owned())))
    }

    /// 書いたとおりの本文。
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// 一覧の冒頭: 最初の「空白だけでない行」の、前後の空白を除いた先頭 100 コードポイント。切り方はここ 1 か所。
    pub fn excerpt(&self) -> String {
        self.0
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or_default()
            .chars()
            .take(Self::EXCERPT_CHARS)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matching::MatchingError;

    fn body(raw: &str) -> CoachStudentNoteBody {
        CoachStudentNoteBody::parse(raw).unwrap().unwrap()
    }

    #[test]
    fn max_is_2000_code_points() {
        assert_eq!(CoachStudentNoteBody::MAX_CHARS, 2000);
    }

    // 終わりの条件: 2000 コードポイントは通り、2001 は NoteTooLong
    #[test]
    fn accepts_2000_and_rejects_2001_code_points() {
        assert!(
            CoachStudentNoteBody::parse(&"a".repeat(2000))
                .unwrap()
                .is_some()
        );
        assert_eq!(
            CoachStudentNoteBody::parse(&"a".repeat(2001)),
            Err(MatchingError::NoteTooLong)
        );
    }

    // バイト数や UTF-16 の長さではなくコードポイントで数える（createAnnouncementDraft と同じ）
    #[test]
    fn counts_code_points_not_bytes() {
        for unit in ["あ", "😀"] {
            assert!(
                CoachStudentNoteBody::parse(&unit.repeat(2000))
                    .unwrap()
                    .is_some(),
                "{unit} × 2000 は通る（{} バイト）",
                unit.repeat(2000).len()
            );
            assert_eq!(
                CoachStudentNoteBody::parse(&unit.repeat(2001)),
                Err(MatchingError::NoteTooLong),
                "{unit} × 2001"
            );
        }
    }

    // 仮決め: 長さは書いたとおり（前後の空白を含めて）の本文で数える。画面の字数の表示と同じ数え方
    #[test]
    fn length_is_counted_on_the_text_as_written() {
        let at_limit = format!("{}\n", "a".repeat(1999));
        assert!(CoachStudentNoteBody::parse(&at_limit).unwrap().is_some());
        let over = format!("{}\n", "a".repeat(2000));
        assert_eq!(
            CoachStudentNoteBody::parse(&over),
            Err(MatchingError::NoteTooLong)
        );
    }

    // 空白だけ（改行・タブ・全角空白を含む）は「メモなし」の意味で Ok(None)
    #[test]
    fn blank_text_is_none() {
        for raw in ["", " ", "\n", "\r\n\r\n", "\t", "　", " \t\r\n　 \n"] {
            assert_eq!(CoachStudentNoteBody::parse(raw), Ok(None), "{raw:?}");
        }
    }

    // 本文は書いたとおりに保つ（前後の空白・改行・全角空白も切らない）
    #[test]
    fn keeps_the_text_as_written() {
        let raw = "  前回: サーブのトス\r\n\r\n　次回: ボレー  \n";
        assert_eq!(body(raw).as_str(), raw);
    }

    // excerpt: 最初の空白でない行の、前後の空白を除いた先頭 100 コードポイント
    #[test]
    fn excerpt_is_the_first_non_blank_line_trimmed() {
        assert_eq!(body("前回のつまずき\n二行目").excerpt(), "前回のつまずき");
        assert_eq!(
            body("\n  \n　\n  前回のつまずき  \n二行目").excerpt(),
            "前回のつまずき",
            "先頭の空行・空白だけの行（全角空白を含む）を飛ばし、前後の空白を除く"
        );
        assert_eq!(body("\r\n\r\n  CRLF の行 \r\n次").excerpt(), "CRLF の行");
    }

    #[test]
    fn excerpt_is_cut_at_100_code_points() {
        assert_eq!(body(&"あ".repeat(150)).excerpt(), "あ".repeat(100));
        assert_eq!(body(&"😀".repeat(101)).excerpt(), "😀".repeat(100));
        assert_eq!(
            body(&"a".repeat(100)).excerpt(),
            "a".repeat(100),
            "ちょうど 100 は切らない"
        );
        assert_eq!(body(&"a".repeat(99)).excerpt(), "a".repeat(99));
        assert_eq!(
            body(&format!("  {}  \n次の行", "い".repeat(120))).excerpt(),
            "い".repeat(100),
            "前後の空白を除いてから 100 に切る"
        );
    }

    #[test]
    fn excerpt_of_a_long_body_never_exceeds_the_contract() {
        let long = body(&"x".repeat(2000));
        let n = long.excerpt().chars().count();
        assert!((1..=100).contains(&n), "{n}");
    }
}
