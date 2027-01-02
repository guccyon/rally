use super::LatenessMinutesError;

/// 遅れの見込みの分数。5・10・15・20・30 のどれかだけ。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct LatenessMinutes(u8);

impl LatenessMinutes {
    /// 5・10・15・20・30 だけ通す。ほかは [`LatenessMinutesError`]。
    pub fn new(minutes: u32) -> Result<Self, LatenessMinutesError> {
        match minutes {
            5 | 10 | 15 | 20 | 30 => Ok(Self(minutes as u8)),
            _ => Err(LatenessMinutesError),
        }
    }

    pub const fn get(self) -> u32 {
        self.0 as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_5_10_15_20_30_pass_and_keep_their_value() {
        for m in [5, 10, 15, 20, 30] {
            assert_eq!(LatenessMinutes::new(m).unwrap().get(), m);
        }
    }

    #[test]
    fn everything_else_is_rejected() {
        // 境目の隣・刻みの間・0・大きい値（u8 に丸めて通ってしまわないこと: 256 + 5 など）
        for m in [
            0,
            1,
            4,
            6,
            9,
            11,
            14,
            16,
            19,
            21,
            25,
            29,
            31,
            35,
            45,
            60,
            100,
            261,
            266,
            u32::MAX,
        ] {
            assert_eq!(LatenessMinutes::new(m), Err(LatenessMinutesError), "{m}");
        }
    }
}
