/// コーチの定型文の型付き ID（128 ビットの値。domain は外部クレートに依存しないので `u128` で持つ）。
///
/// テキスト形式（UUID）の読み書きは境界のアダプタが行う。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CoachReplyPhraseId(u128);

impl CoachReplyPhraseId {
    pub const fn from_u128(value: u128) -> Self {
        Self(value)
    }

    pub const fn as_u128(self) -> u128 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_the_value() {
        let value = 0x0123_4567_89ab_4def_8123_4567_89ab_cdef;
        assert_eq!(CoachReplyPhraseId::from_u128(value).as_u128(), value);
    }

    // 並びは値の順（一覧で created_at が同じときの phrase_id の順の土台）
    #[test]
    fn orders_by_the_value() {
        assert!(CoachReplyPhraseId::from_u128(1) < CoachReplyPhraseId::from_u128(2));
    }
}
