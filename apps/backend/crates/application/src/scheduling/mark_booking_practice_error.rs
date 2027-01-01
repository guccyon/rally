use domain::scheduling::BookingPracticeError;

use crate::Unavailable;

/// [`super::BookingPracticeRepository::save_done`]・[`super::MarkMyBookingPracticeDone::execute`] の失敗。
#[derive(Debug)]
pub enum MarkBookingPracticeError {
    /// 予約がない
    BookingNotFound,
    /// 予約に練習がない（記録する相手がない）
    PracticeNotFound,
    /// 記録できない（クロージャが返した、domain の断る理由）
    Rejected(BookingPracticeError),
    /// 保存先の障害
    Unavailable(Unavailable),
}
