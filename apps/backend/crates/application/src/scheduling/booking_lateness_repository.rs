use std::{
    collections::{BTreeMap, BTreeSet},
    future::Future,
};

use domain::scheduling::{Booking, BookingId, BookingLateness, BookingLatenessError};

use super::ChangeBookingLatenessError;
use crate::Unavailable;

/// 予約の「遅れの知らせ」（[`BookingLateness`]）の保存先のポート。
///
/// 知らせられるか・取り消せるかの判定はクロージャ（domain の [`BookingLateness`] の操作）だけが行い、保存先は判定しない。
/// どちらの書き込みも、予約の行を読むところから書き込みまでを、予約の更新（[`super::BookingRepository::update`]）と直列にする。
pub trait BookingLatenessRepository: Send + Sync {
    /// `ids` の予約の知らせ（無いものは結果に含めない）。読むだけで何も変えない。
    fn find_many(
        &self,
        ids: &BTreeSet<BookingId>,
    ) -> impl Future<Output = Result<BTreeMap<BookingId, BookingLateness>, Unavailable>> + Send;

    /// `booking_id` の予約（無ければ `notify` を呼ばず [`ChangeBookingLatenessError::BookingNotFound`]）を `notify` に渡す。
    /// `Ok` なら upsert して返す（知らせ済みなら `minutes` と `notified_at` を置き換える）。
    fn save<F>(
        &self,
        booking_id: BookingId,
        notify: F,
    ) -> impl Future<Output = Result<BookingLateness, ChangeBookingLatenessError>> + Send
    where
        F: FnOnce(&Booking) -> Result<BookingLateness, BookingLatenessError> + Send;

    /// `booking_id` の予約（無ければ `check` を呼ばず [`ChangeBookingLatenessError::BookingNotFound`]）を `check` に渡す。
    /// `Ok` なら行を消す（行が無くても `Ok`）。
    fn withdraw<F>(
        &self,
        booking_id: BookingId,
        check: F,
    ) -> impl Future<Output = Result<(), ChangeBookingLatenessError>> + Send
    where
        F: FnOnce(&Booking) -> Result<(), BookingLatenessError> + Send;
}
