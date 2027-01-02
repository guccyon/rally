//! 予約の「遅れの知らせ」の保存先（Postgres の `scheduling.booking_latenesses`）。

use std::collections::{BTreeMap, BTreeSet};

use application::{
    Unavailable,
    scheduling::{BookingLatenessRepository, ChangeBookingLatenessError},
};
use domain::scheduling::{Booking, BookingId, BookingLateness, BookingLatenessError};
use sqlx::PgPool;

/// [`BookingLatenessRepository`] の Postgres 実装。
///
/// 書き込みはどちらも 1 つのトランザクションの中で、予約の行を [`crate::PgBookingRepository`] の `update` と同じ
/// `FOR UPDATE OF b` で読み、クロージャを呼んで、書く（`save` は `INSERT … ON CONFLICT (booking_id) DO UPDATE`、
/// `withdraw` は `DELETE`）。
#[derive(Debug, Clone)]
pub struct PgBookingLatenessRepository {
    #[allow(dead_code)]
    pool: PgPool,
}

impl PgBookingLatenessRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl BookingLatenessRepository for PgBookingLatenessRepository {
    async fn find_many(
        &self,
        _ids: &BTreeSet<BookingId>,
    ) -> Result<BTreeMap<BookingId, BookingLateness>, Unavailable> {
        todo!("implement: 渡した id のうち行のある分だけ。minutes は LatenessMinutes::new を通す")
    }

    async fn save<F>(
        &self,
        _booking_id: BookingId,
        _notify: F,
    ) -> Result<BookingLateness, ChangeBookingLatenessError>
    where
        F: FnOnce(&Booking) -> Result<BookingLateness, BookingLatenessError> + Send,
    {
        todo!("implement: FOR UPDATE OF b → notify → upsert を 1 トランザクションで")
    }

    async fn withdraw<F>(
        &self,
        _booking_id: BookingId,
        _check: F,
    ) -> Result<(), ChangeBookingLatenessError>
    where
        F: FnOnce(&Booking) -> Result<(), BookingLatenessError> + Send,
    {
        todo!("implement: FOR UPDATE OF b → check → DELETE を 1 トランザクションで")
    }
}
