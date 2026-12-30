use super::SchedulingError;

/// 毎週のまとめ公開の回の数（週数。2〜12）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeriesWeeks(u8);

impl SeriesWeeks {
    pub const MIN: u8 = 2;
    pub const MAX: u8 = 12;

    /// 2〜12 の外なら [`SchedulingError::SeriesWeeksOutOfRange`]。
    pub fn new(n: u8) -> Result<Self, SchedulingError> {
        if !(Self::MIN..=Self::MAX).contains(&n) {
            return Err(SchedulingError::SeriesWeeksOutOfRange {
                min: Self::MIN,
                max: Self::MAX,
            });
        }
        Ok(Self(n))
    }

    pub const fn value(self) -> u8 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_two_to_twelve() {
        for n in [2, 3, 11, 12] {
            assert_eq!(SeriesWeeks::new(n).unwrap().value(), n);
        }
    }

    #[test]
    fn rejects_outside_the_range() {
        for n in [0, 1, 13, 255] {
            assert_eq!(
                SeriesWeeks::new(n),
                Err(SchedulingError::SeriesWeeksOutOfRange { min: 2, max: 12 })
            );
        }
    }
}
