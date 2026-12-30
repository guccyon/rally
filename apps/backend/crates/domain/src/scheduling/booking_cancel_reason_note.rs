use super::StudentCancelAnswerError;

/// 生徒がキャンセルの理由「そのほか」（[`super::BookingCancelReason::Other`]）に添える一言。本部だけが読む。
///
/// 前後の空白を除いて持ち、空にはならない（空なら一言なし）。[`BookingCancelReasonNote::MAX_CHARS`] 文字まで（Unicode の
/// スカラー値で数える。DB の `bookings_cancel_reason_note_only_when_other` と契約の `maxLength` と同じ上限）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookingCancelReasonNote(String);

impl BookingCancelReasonNote {
    /// 一言の上限（文字数）。
    pub const MAX_CHARS: usize = 500;

    /// 書いた一言 `raw` から作る。前後の空白を除いて空なら `None`（一言なし。エラーにしない）。上限を超えたら
    /// [`StudentCancelAnswerError::NoteTooLong`]。
    pub fn new(raw: &str) -> Result<Option<Self>, StudentCancelAnswerError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        if trimmed.chars().count() > Self::MAX_CHARS {
            return Err(StudentCancelAnswerError::NoteTooLong {
                max: Self::MAX_CHARS,
            });
        }
        Ok(Some(Self(trimmed.to_string())))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_and_treats_blank_as_no_note() {
        assert_eq!(BookingCancelReasonNote::new("").unwrap(), None);
        assert_eq!(BookingCancelReasonNote::new(" \n\t　").unwrap(), None);
        assert_eq!(
            BookingCancelReasonNote::new(" 引っ越しました\n")
                .unwrap()
                .unwrap()
                .as_str(),
            "引っ越しました"
        );
    }

    #[test]
    fn counts_chars_up_to_the_limit() {
        let max = BookingCancelReasonNote::MAX_CHARS;
        assert!(BookingCancelReasonNote::new(&"あ".repeat(max)).is_ok());
        assert_eq!(
            BookingCancelReasonNote::new(&"あ".repeat(max + 1)),
            Err(StudentCancelAnswerError::NoteTooLong { max })
        );
        // 前後の空白は数えない
        assert!(BookingCancelReasonNote::new(&format!("  {}  ", "あ".repeat(max))).is_ok());
    }
}
