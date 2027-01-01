use domain::scheduling::BookingLessonGoalError;

use crate::Unavailable;

/// [`super::BookingLessonGoalRepository::save`]・[`super::SaveMyBookingLessonGoal::execute`] の失敗。
#[derive(Debug)]
pub enum SaveBookingLessonGoalError {
    /// 予約がない
    BookingNotFound,
    /// 書けない（クロージャが返した、domain の断る理由）
    Rejected(BookingLessonGoalError),
    /// 保存先の障害
    Unavailable(Unavailable),
}
