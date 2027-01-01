// 受け入れの試験（実装より先に書いた。本体の `BookingPracticeBody`・`BookingPracticeBodyError` は実装の担当が、
// 倣う先の `booking_lesson_goal_body.rs` と同じ形でこの試験の上に足す）。
// 期待: `parse` は前後の空白を除いて持ち、改行は中に残す。Unicode のスカラー値で 1〜300（`MAX_CHARS` = 300）。
// 空白と改行だけは `Empty`、301 以上は `TooLong { max: 300 }`。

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
