/// 休みの予告（[`super::CoachTimeOffNotice`]）の型付き ID（128 ビットの値。domain は外部クレートに依存しないので `u128` で持つ）。
///
/// テキスト形式（UUID）の読み書きは境界のアダプタが行う。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CoachTimeOffNoticeId(u128);

impl CoachTimeOffNoticeId {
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
        assert_eq!(CoachTimeOffNoticeId::from_u128(value).as_u128(), value);
    }
}
