//! 予約の「次までの練習」の保存先（Postgres の `scheduling.booking_practices`）。

use std::{
    collections::{BTreeMap, BTreeSet},
    time::SystemTime,
};

use application::{
    Unavailable,
    scheduling::{
        BookingPracticeRepository, MarkBookingPracticeError, SaveBookingPracticeError,
        booking_id_uuid,
    },
};
use domain::scheduling::{
    Booking, BookingId, BookingPractice, BookingPracticeBody, BookingPracticeError,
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

/// [`BookingPracticeRepository`] の Postgres 実装。
///
/// 保存はどちらも 1 つのトランザクションの中で、予約の行を [`crate::PgBookingRepository`] の `update` と同じ
/// `FOR UPDATE OF b` で読んで（キャンセルと同時に保存が通らない）、今の行を読み、クロージャを呼んで書く。
/// 本文の保存は `INSERT … ON CONFLICT (booking_id) DO UPDATE SET body, updated_at`（`done_at` に触れない）、
/// 記録は `UPDATE … SET done_at`（本文に触れない）。本文はログにも誤りにも出さない。
#[derive(Debug, Clone)]
pub struct PgBookingPracticeRepository {
    pool: PgPool,
}

impl PgBookingPracticeRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

type Row = (
    Uuid,
    String,
    OffsetDateTime,
    OffsetDateTime,
    Option<OffsetDateTime>,
);

const SELECT_ONE: &str = "SELECT booking_id, body, created_at, updated_at, done_at \
     FROM scheduling.booking_practices WHERE booking_id = $1";

fn to_practice(
    (booking_id, body, created_at, updated_at, done_at): Row,
) -> Result<BookingPractice, Unavailable> {
    let body = BookingPracticeBody::parse(&body)
        .map_err(|_| Unavailable::new("保存された「次までの練習」の本文が規則に合わない"))?;
    Ok(BookingPractice::restore(
        booking_id_uuid::from_uuid(booking_id),
        body,
        SystemTime::from(created_at),
        SystemTime::from(updated_at),
        done_at.map(SystemTime::from),
    ))
}

/// 予約の行を `FOR UPDATE OF b` で読む。無ければ `None`。
async fn lock_booking(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
) -> Result<Option<Booking>, Unavailable> {
    let row: Option<BookingRow> =
        sqlx::query_as(select_bookings!("WHERE b.booking_id = $1 FOR UPDATE OF b"))
            .bind(id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(Unavailable::new)?;
    row.map(booking_from_row).transpose()
}

async fn read_practice(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
) -> Result<Option<BookingPractice>, Unavailable> {
    let row: Option<Row> = sqlx::query_as(SELECT_ONE)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(Unavailable::new)?;
    row.map(to_practice).transpose()
}

impl BookingPracticeRepository for PgBookingPracticeRepository {
    async fn find_many(
        &self,
        booking_ids: &BTreeSet<BookingId>,
    ) -> Result<BTreeMap<BookingId, BookingPractice>, Unavailable> {
        if booking_ids.is_empty() {
            return Ok(BTreeMap::new());
        }
        let ids: Vec<Uuid> = booking_ids
            .iter()
            .map(|id| booking_id_uuid::to_uuid(*id))
            .collect();
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT booking_id, body, created_at, updated_at, done_at \
             FROM scheduling.booking_practices WHERE booking_id = ANY($1)",
        )
        .bind(ids)
        .fetch_all(&self.pool)
        .await
        .map_err(Unavailable::new)?;
        rows.into_iter()
            .map(|row| to_practice(row).map(|p| (p.booking_id(), p)))
            .collect()
    }

    async fn save_body<F>(
        &self,
        booking_id: BookingId,
        write: F,
    ) -> Result<BookingPractice, SaveBookingPracticeError>
    where
        F: FnOnce(
                &Booking,
                Option<&BookingPractice>,
            ) -> Result<BookingPractice, BookingPracticeError>
            + Send,
    {
        use SaveBookingPracticeError::{BookingNotFound, Rejected, Unavailable as Down};
        let id = booking_id_uuid::to_uuid(booking_id);
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| Down(Unavailable::new(e)))?;
        let booking = lock_booking(&mut tx, id)
            .await
            .map_err(Down)?
            .ok_or(BookingNotFound)?;
        let previous = read_practice(&mut tx, id).await.map_err(Down)?;

        let practice = write(&booking, previous.as_ref()).map_err(Rejected)?;

        sqlx::query(
            "INSERT INTO scheduling.booking_practices (booking_id, body, created_at, updated_at) \
             VALUES ($1, $2, $3, $4) \
             ON CONFLICT (booking_id) DO UPDATE SET body = EXCLUDED.body, updated_at = EXCLUDED.updated_at",
        )
        .bind(id)
        .bind(practice.body().as_str())
        .bind(timestamp(practice.created_at()))
        .bind(timestamp(practice.updated_at()))
        .execute(&mut *tx)
        .await
        .map_err(|e| Down(Unavailable::new(e)))?;
        tx.commit().await.map_err(|e| Down(Unavailable::new(e)))?;
        Ok(practice)
    }

    async fn save_done<F>(
        &self,
        booking_id: BookingId,
        change: F,
    ) -> Result<BookingPractice, MarkBookingPracticeError>
    where
        F: FnOnce(&Booking, &BookingPractice) -> Result<BookingPractice, BookingPracticeError>
            + Send,
    {
        use MarkBookingPracticeError::{
            BookingNotFound, PracticeNotFound, Rejected, Unavailable as Down,
        };
        let id = booking_id_uuid::to_uuid(booking_id);
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| Down(Unavailable::new(e)))?;
        let booking = lock_booking(&mut tx, id)
            .await
            .map_err(Down)?
            .ok_or(BookingNotFound)?;
        let current = read_practice(&mut tx, id)
            .await
            .map_err(Down)?
            .ok_or(PracticeNotFound)?;

        let changed = change(&booking, &current).map_err(Rejected)?;

        sqlx::query("UPDATE scheduling.booking_practices SET done_at = $2 WHERE booking_id = $1")
            .bind(id)
            .bind(changed.done_at().map(timestamp))
            .execute(&mut *tx)
            .await
            .map_err(|e| Down(Unavailable::new(e)))?;
        tx.commit().await.map_err(|e| Down(Unavailable::new(e)))?;
        Ok(changed)
    }
}
