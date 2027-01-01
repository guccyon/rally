use std::{
    collections::{BTreeMap, BTreeSet},
    future::Future,
};

use domain::scheduling::{Booking, BookingId, BookingPractice, BookingPracticeError};

use super::{MarkBookingPracticeError, SaveBookingPracticeError};
use crate::Unavailable;

/// 予約の「次までの練習」（[`BookingPractice`]）の保存先のポート。
///
/// 残せるか・記録できるかの判定はクロージャ（domain の [`BookingPractice`] の操作）だけが行い、保存先は判定しない。
/// どちらの保存も、予約の行を読むところから保存までを、予約の更新（[`super::BookingRepository::update`]）と直列にする。
pub trait BookingPracticeRepository: Send + Sync {
    /// `booking_ids` の予約の練習（無いものは結果に含めない）。読むだけで何も変えない。
    fn find_many(
        &self,
        booking_ids: &BTreeSet<BookingId>,
    ) -> impl Future<Output = Result<BTreeMap<BookingId, BookingPractice>, Unavailable>> + Send;

    /// `booking_id` の予約（無ければ `write` を呼ばず [`SaveBookingPracticeError::BookingNotFound`]）と今の練習を
    /// `write` に渡す。`Ok` なら本文と `updated_at` だけを upsert して返す（`done_at` には触れない）。
    fn save_body<F>(
        &self,
        booking_id: BookingId,
        write: F,
    ) -> impl Future<Output = Result<BookingPractice, SaveBookingPracticeError>> + Send
    where
        F: FnOnce(
                &Booking,
                Option<&BookingPractice>,
            ) -> Result<BookingPractice, BookingPracticeError>
            + Send;

    /// `booking_id` の予約（無ければ `change` を呼ばず [`MarkBookingPracticeError::BookingNotFound`]）と今の練習（無ければ `None`）を
    /// `change` に渡す。断る順は 予約が無い → 本人の予約でない → キャンセル済み → 練習が無い
    /// （[`MarkBookingPracticeError::PracticeNotFound`]）。練習が無くても先に予約への確かめ（[`BookingPractice::ensure_markable`]）を
    /// 行うのは `change` の側で、保存先は判定しない。`Ok` なら `done_at` だけを更新して返す（本文には触れない。練習の行は作らない）。
    fn save_done<F>(
        &self,
        booking_id: BookingId,
        change: F,
    ) -> impl Future<Output = Result<BookingPractice, MarkBookingPracticeError>> + Send
    where
        F: FnOnce(
                &Booking,
                Option<&BookingPractice>,
            ) -> Result<BookingPractice, MarkBookingPracticeError>
            + Send;
}
