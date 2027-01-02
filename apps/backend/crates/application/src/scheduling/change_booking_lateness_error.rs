use domain::scheduling::BookingLatenessError;

use crate::Unavailable;

/// [`super::BookingLatenessRepository::save`]・[`super::BookingLatenessRepository::withdraw`] の失敗。
#[derive(Debug)]
pub enum ChangeBookingLatenessError {
    /// 予約がない
    BookingNotFound,
    /// 知らせられない・取り消せない（クロージャが返した、domain の断る理由）
    Rejected(BookingLatenessError),
    /// 保存先の障害
    Unavailable(Unavailable),
}
