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
