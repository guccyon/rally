use std::{
    collections::{BTreeMap, BTreeSet},
    future::Future,
};

use domain::scheduling::{Booking, BookingId, BookingLessonGoal, BookingLessonGoalError};

use super::SaveBookingLessonGoalError;
use crate::Unavailable;

/// 予約の「やりたいこと」（[`BookingLessonGoal`]）の保存先のポート。
///
/// 書けるかの判定はクロージャ（domain の [`BookingLessonGoal::write`]）だけが行い、保存先は判定しない。
pub trait BookingLessonGoalRepository: Send + Sync {
    /// `booking_ids` の予約の「やりたいこと」（無いものは結果に含めない）。読むだけで何も変えない。
    /// 一覧（生徒・コーチ）が、予約の ID をまとめて 1 回だけ引く。
    fn find_many(
        &self,
        booking_ids: &BTreeSet<BookingId>,
    ) -> impl Future<Output = Result<BTreeMap<BookingId, BookingLessonGoal>, Unavailable>> + Send;

    /// `booking_id` の予約（無ければ `write` を呼ばず [`SaveBookingLessonGoalError::BookingNotFound`]）と今の「やりたいこと」を
    /// 読み、`write` に渡す。`Ok` なら upsert して返す。予約の行を読むところから保存までを、予約の更新
    /// （[`super::BookingRepository::update`]）と直列にする（キャンセルと同時に保存が通らないように）。
    fn save<F>(
        &self,
        booking_id: BookingId,
        write: F,
    ) -> impl Future<Output = Result<BookingLessonGoal, SaveBookingLessonGoalError>> + Send
    where
        F: FnOnce(
                &Booking,
                Option<&BookingLessonGoal>,
            ) -> Result<BookingLessonGoal, BookingLessonGoalError>
            + Send;
}
