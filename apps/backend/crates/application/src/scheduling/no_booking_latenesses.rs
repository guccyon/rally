use std::{
    collections::{BTreeMap, BTreeSet},
    future::ready,
};

use domain::scheduling::{Booking, BookingId, BookingLateness, BookingLatenessError};

use super::{BookingLatenessRepository, ChangeBookingLatenessError};
use crate::Unavailable;

/// 「遅れの知らせ」を 1 つも持たない保存先。一覧のユースケースの既定で、本物の保存先に差し替えるまで、
/// 一覧の知らせは空になる。読むだけの用途で、書き込みは使わない（呼ぶと保存先の障害として返す）。
#[derive(Debug, Clone, Copy, Default)]
pub struct NoBookingLatenesses;

impl BookingLatenessRepository for NoBookingLatenesses {
    fn find_many(
        &self,
        _ids: &BTreeSet<BookingId>,
    ) -> impl Future<Output = Result<BTreeMap<BookingId, BookingLateness>, Unavailable>> + Send
    {
        ready(Ok(BTreeMap::new()))
    }

    fn save<F>(
        &self,
        _booking_id: BookingId,
        _notify: F,
    ) -> impl Future<Output = Result<BookingLateness, ChangeBookingLatenessError>> + Send
    where
        F: FnOnce(&Booking) -> Result<BookingLateness, BookingLatenessError> + Send,
    {
        ready(Err(ChangeBookingLatenessError::Unavailable(
            Unavailable::new("「遅れの知らせ」の保存先が組み立てられていない"),
        )))
    }

    fn withdraw<F>(
        &self,
        _booking_id: BookingId,
        _check: F,
    ) -> impl Future<Output = Result<(), ChangeBookingLatenessError>> + Send
    where
        F: FnOnce(&Booking) -> Result<(), BookingLatenessError> + Send,
    {
        ready(Err(ChangeBookingLatenessError::Unavailable(
            Unavailable::new("「遅れの知らせ」の保存先が組み立てられていない"),
        )))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[tokio::test]
    async fn reads_are_empty_and_writes_are_unavailable() {
        let repo = NoBookingLatenesses;
        let ids = BTreeSet::from([BookingId::from_u128(1)]);
        assert!(repo.find_many(&ids).await.unwrap().is_empty());
        assert!(matches!(
            repo.save(BookingId::from_u128(1), |_| Err(
                BookingLatenessError::NotOwner
            ))
            .await,
            Err(ChangeBookingLatenessError::Unavailable(_))
        ));
        assert!(matches!(
            repo.withdraw(BookingId::from_u128(1), |_| Ok(())).await,
            Err(ChangeBookingLatenessError::Unavailable(_))
        ));
    }
}
