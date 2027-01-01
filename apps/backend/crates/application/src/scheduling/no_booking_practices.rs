use std::{
    collections::{BTreeMap, BTreeSet},
    future::ready,
};

use domain::scheduling::{Booking, BookingId, BookingPractice, BookingPracticeError};

use super::{BookingPracticeRepository, MarkBookingPracticeError, SaveBookingPracticeError};
use crate::Unavailable;

/// 「次までの練習」を 1 つも持たない保存先。一覧のユースケースの既定で、本物の保存先に差し替えるまで、
/// 一覧の練習は空になる。読むだけの用途で、保存は使わない（呼ぶと保存先の障害として返す）。
#[derive(Debug, Clone, Copy, Default)]
pub struct NoBookingPractices;

impl BookingPracticeRepository for NoBookingPractices {
    fn find_many(
        &self,
        _booking_ids: &BTreeSet<BookingId>,
    ) -> impl Future<Output = Result<BTreeMap<BookingId, BookingPractice>, Unavailable>> + Send
    {
        ready(Ok(BTreeMap::new()))
    }

    fn save_body<F>(
        &self,
        _booking_id: BookingId,
        _write: F,
    ) -> impl Future<Output = Result<BookingPractice, SaveBookingPracticeError>> + Send
    where
        F: FnOnce(
                &Booking,
                Option<&BookingPractice>,
            ) -> Result<BookingPractice, BookingPracticeError>
            + Send,
    {
        ready(Err(SaveBookingPracticeError::Unavailable(
            Unavailable::new("「次までの練習」の保存先が組み立てられていない"),
        )))
    }

    fn save_done<F>(
        &self,
        _booking_id: BookingId,
        _change: F,
    ) -> impl Future<Output = Result<BookingPractice, MarkBookingPracticeError>> + Send
    where
        F: FnOnce(
                &Booking,
                Option<&BookingPractice>,
            ) -> Result<BookingPractice, MarkBookingPracticeError>
            + Send,
    {
        ready(Err(MarkBookingPracticeError::Unavailable(
            Unavailable::new("「次までの練習」の保存先が組み立てられていない"),
        )))
    }
}
