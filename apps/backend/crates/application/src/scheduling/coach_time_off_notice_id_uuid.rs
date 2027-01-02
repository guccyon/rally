//! [`CoachTimeOffNoticeId`] と UUID の変換。境界のアダプタ（HTTP の契約の `format: uuid`・保存先）はここだけを通し、テキスト形式の
//! 読み書きは `uuid` クレートに任せる。

use domain::scheduling::CoachTimeOffNoticeId;
use uuid::Uuid;

use crate::uuid_text::parse_hyphenated;

/// テキストが UUID のハイフン区切りの形でない。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidCoachTimeOffNoticeId;

pub const fn to_uuid(id: CoachTimeOffNoticeId) -> Uuid {
    Uuid::from_u128(id.as_u128())
}

pub const fn from_uuid(uuid: Uuid) -> CoachTimeOffNoticeId {
    CoachTimeOffNoticeId::from_u128(uuid.as_u128())
}

/// 小文字・ハイフン区切り（`xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`）。
pub fn format(id: CoachTimeOffNoticeId) -> String {
    to_uuid(id).hyphenated().to_string()
}

/// ハイフン区切りの UUID を読む（大文字小文字は問わない）。
pub fn parse(text: &str) -> Result<CoachTimeOffNoticeId, InvalidCoachTimeOffNoticeId> {
    parse_hyphenated(text)
        .map(from_uuid)
        .ok_or(InvalidCoachTimeOffNoticeId)
}

/// 新しい予告の ID（UUID v4）。
pub fn new_v4() -> CoachTimeOffNoticeId {
    from_uuid(Uuid::new_v4())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_and_parses_as_hyphenated_uuid() {
        let id = CoachTimeOffNoticeId::from_u128(0x0123_4567_89ab_4def_8123_4567_89ab_cdef);
        assert_eq!(format(id), "01234567-89ab-4def-8123-456789abcdef");
        assert_eq!(parse("01234567-89AB-4DEF-8123-456789ABCDEF"), Ok(id));
        assert_eq!(parse("not-a-uuid"), Err(InvalidCoachTimeOffNoticeId));
        assert_eq!(from_uuid(to_uuid(id)), id);
    }

    #[test]
    fn new_ids_differ() {
        assert_ne!(new_v4(), new_v4());
    }
}
