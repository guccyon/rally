use domain::scheduling::BookingPracticeError;

use crate::Unavailable;

/// [`super::BookingPracticeRepository::save_body`]・[`super::SaveMyCoachBookingPractice::execute`] の失敗。
#[derive(Debug)]
pub enum SaveBookingPracticeError {
    /// 予約がない
    BookingNotFound,
    /// 残せない（クロージャが返した、domain の断る理由）
    Rejected(BookingPracticeError),
    /// 保存先の障害
    Unavailable(Unavailable),
}
