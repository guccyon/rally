//! 予約の「遅れの知らせ」の保存先（Postgres の `scheduling.booking_latenesses`）。

use std::{
    collections::{BTreeMap, BTreeSet},
    time::SystemTime,
};

use application::{
    Unavailable,
    scheduling::{BookingLatenessRepository, ChangeBookingLatenessError, booking_id_uuid},
};
use domain::scheduling::{
    Booking, BookingId, BookingLateness, BookingLatenessError, LatenessMinutes,
};
use sqlx::{
    PgPool, Postgres, Transaction,
    types::{Uuid, time::OffsetDateTime},
};

use crate::{
    pg_booking_repository::{BookingRow, booking_from_row, select_bookings},
    pg_slot_repository::slot_columns,
    pg_support::timestamp,
};

/// [`BookingLatenessRepository`] の Postgres 実装。
///
/// 書き込みはどちらも 1 つのトランザクションの中で、予約の行を [`crate::PgBookingRepository`] の `update` と同じ
/// `FOR UPDATE OF b` で読み、クロージャを呼んで、書く（`save` は `INSERT … ON CONFLICT (booking_id) DO UPDATE`、
/// `withdraw` は `DELETE`）。
#[derive(Debug, Clone)]
pub struct PgBookingLatenessRepository {
    pool: PgPool,
}

impl PgBookingLatenessRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// 列（booking_id, minutes, notified_at）。
type Row = (Uuid, i16, OffsetDateTime);

fn to_lateness((booking_id, minutes, notified_at): Row) -> Result<BookingLateness, Unavailable> {
    let minutes = u32::try_from(minutes)
        .ok()
        .and_then(|m| LatenessMinutes::new(m).ok())
        .ok_or_else(|| Unavailable::new("保存された遅れの見込みの分数が規則に合わない"))?;
    Ok(BookingLateness::restore(
        booking_id_uuid::from_uuid(booking_id),
        minutes,
        SystemTime::from(notified_at),
    ))
}

fn unavailable(error: sqlx::Error) -> ChangeBookingLatenessError {
    ChangeBookingLatenessError::Unavailable(Unavailable::new(error))
}

/// 予約の行を `FOR UPDATE OF b`（[`crate::PgBookingRepository`] の `update` と同じ）で読む。無ければ `BookingNotFound`。
async fn lock_booking(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
) -> Result<Booking, ChangeBookingLatenessError> {
    let row: Option<BookingRow> =
        sqlx::query_as(select_bookings!("WHERE b.booking_id = $1 FOR UPDATE OF b"))
            .bind(id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(unavailable)?;
    let row = row.ok_or(ChangeBookingLatenessError::BookingNotFound)?;
    booking_from_row(row).map_err(ChangeBookingLatenessError::Unavailable)
}

impl BookingLatenessRepository for PgBookingLatenessRepository {
    async fn find_many(
        &self,
        booking_ids: &BTreeSet<BookingId>,
    ) -> Result<BTreeMap<BookingId, BookingLateness>, Unavailable> {
        if booking_ids.is_empty() {
            return Ok(BTreeMap::new());
        }
        let ids: Vec<Uuid> = booking_ids
            .iter()
            .map(|id| booking_id_uuid::to_uuid(*id))
            .collect();
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT booking_id, minutes, notified_at \
             FROM scheduling.booking_latenesses WHERE booking_id = ANY($1)",
        )
        .bind(ids)
        .fetch_all(&self.pool)
        .await
        .map_err(Unavailable::new)?;
        rows.into_iter()
            .map(|row| to_lateness(row).map(|l| (l.booking_id(), l)))
            .collect()
    }

    async fn save<F>(
        &self,
        booking_id: BookingId,
        notify: F,
    ) -> Result<BookingLateness, ChangeBookingLatenessError>
    where
        F: FnOnce(&Booking) -> Result<BookingLateness, BookingLatenessError> + Send,
    {
        let id = booking_id_uuid::to_uuid(booking_id);
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let booking = lock_booking(&mut tx, id).await?;
        let lateness = notify(&booking).map_err(ChangeBookingLatenessError::Rejected)?;
        sqlx::query(
            "INSERT INTO scheduling.booking_latenesses (booking_id, minutes, notified_at) \
             VALUES ($1, $2, $3) \
             ON CONFLICT (booking_id) DO UPDATE \
             SET minutes = EXCLUDED.minutes, notified_at = EXCLUDED.notified_at",
        )
        .bind(id)
        .bind(
            i16::try_from(lateness.minutes().get())
                .map_err(|e| ChangeBookingLatenessError::Unavailable(Unavailable::new(e)))?,
        )
        .bind(timestamp(lateness.notified_at()))
        .execute(&mut *tx)
        .await
        .map_err(unavailable)?;
        tx.commit().await.map_err(unavailable)?;
        Ok(lateness)
    }

    async fn withdraw<F>(
        &self,
        booking_id: BookingId,
        check: F,
    ) -> Result<(), ChangeBookingLatenessError>
    where
        F: FnOnce(&Booking) -> Result<(), BookingLatenessError> + Send,
    {
        let id = booking_id_uuid::to_uuid(booking_id);
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let booking = lock_booking(&mut tx, id).await?;
        check(&booking).map_err(ChangeBookingLatenessError::Rejected)?;
        sqlx::query("DELETE FROM scheduling.booking_latenesses WHERE booking_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(unavailable)?;
        tx.commit().await.map_err(unavailable)?;
        Ok(())
    }
}
