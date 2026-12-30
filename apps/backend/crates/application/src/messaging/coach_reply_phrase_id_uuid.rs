//! [`CoachReplyPhraseId`] と UUID の変換。保存先のアダプタはここだけを通す。

use domain::messaging::CoachReplyPhraseId;
use uuid::Uuid;

pub const fn to_uuid(id: CoachReplyPhraseId) -> Uuid {
    Uuid::from_u128(id.as_u128())
}

pub const fn from_uuid(uuid: Uuid) -> CoachReplyPhraseId {
    CoachReplyPhraseId::from_u128(uuid.as_u128())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_uuid() {
        let id = CoachReplyPhraseId::from_u128(0x0123_4567_89ab_4def_8123_4567_89ab_cdef);
        assert_eq!(
            to_uuid(id).hyphenated().to_string(),
            "01234567-89ab-4def-8123-456789abcdef"
        );
        assert_eq!(from_uuid(to_uuid(id)), id);
    }
}
