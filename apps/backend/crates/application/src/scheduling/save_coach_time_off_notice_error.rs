use domain::scheduling::CoachTimeOffNoticeError;

use crate::Unavailable;

/// 休みの予告を残す・直す・取り消す（[`super::CoachTimeOffNoticeRepository::change`] とそのユースケース）の失敗。
#[derive(Debug)]
pub enum SaveCoachTimeOffNoticeError {
    /// 断る（domain の断る理由）
    Rejected(CoachTimeOffNoticeError),
    /// 直す予告が無い・ほかのコーチの予告
    NotFound,
    /// 保存先の障害
    Unavailable(Unavailable),
}

/// 試験で比べるため。保存先の障害どうしは、原因によらず同じとみなす。
impl PartialEq for SaveCoachTimeOffNoticeError {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Rejected(a), Self::Rejected(b)) => a == b,
            (Self::NotFound, Self::NotFound) | (Self::Unavailable(_), Self::Unavailable(_)) => true,
            _ => false,
        }
    }
}

impl From<CoachTimeOffNoticeError> for SaveCoachTimeOffNoticeError {
    fn from(error: CoachTimeOffNoticeError) -> Self {
        Self::Rejected(error)
    }
}

impl From<Unavailable> for SaveCoachTimeOffNoticeError {
    fn from(error: Unavailable) -> Self {
        Self::Unavailable(error)
    }
}
