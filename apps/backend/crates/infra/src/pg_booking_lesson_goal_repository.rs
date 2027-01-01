//! 予約の「やりたいこと」の保存先（Postgres の `scheduling.booking_lesson_goals`）。

use std::{
    collections::{BTreeMap, BTreeSet},
    time::SystemTime,
};

use application::{
    Unavailable,
    scheduling::{BookingLessonGoalRepository, SaveBookingLessonGoalError, booking_id_uuid},
};
use domain::scheduling::{
    Booking, BookingId, BookingLessonGoal, BookingLessonGoalBody, BookingLessonGoalError,
};
use sqlx::{
    PgPool,
    types::{Uuid, time::OffsetDateTime},
};

use crate::{
    pg_booking_repository::{BookingRow, booking_from_row, select_bookings},
    pg_slot_repository::slot_columns,
    pg_support::timestamp,
};

/// [`BookingLessonGoalRepository`] の Postgres 実装。
///
/// `save` は 1 つのトランザクションの中で、予約の行を [`crate::PgBookingRepository`] の `update` と同じ
/// `FOR UPDATE OF b` で読んで（キャンセルと同時に保存が通らない）、今の行を読み、`write` を呼び、
/// `INSERT … ON CONFLICT (booking_id) DO UPDATE` で置き換える。本文はログにも誤りにも出さない。
#[derive(Debug, Clone)]
pub struct PgBookingLessonGoalRepository {
    pool: PgPool,
}

impl PgBookingLessonGoalRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

type Row = (Uuid, String, OffsetDateTime, OffsetDateTime);

fn to_goal(
    (booking_id, body, created_at, updated_at): Row,
) -> Result<BookingLessonGoal, Unavailable> {
    let body = BookingLessonGoalBody::parse(&body)
        .map_err(|_| Unavailable::new("保存された「やりたいこと」の本文が規則に合わない"))?;
    Ok(BookingLessonGoal::restore(
        booking_id_uuid::from_uuid(booking_id),
        body,
        SystemTime::from(created_at),
        SystemTime::from(updated_at),
    ))
}

fn unavailable(error: sqlx::Error) -> SaveBookingLessonGoalError {
    SaveBookingLessonGoalError::Unavailable(Unavailable::new(error))
}

impl BookingLessonGoalRepository for PgBookingLessonGoalRepository {
    async fn find_many(
        &self,
        booking_ids: &BTreeSet<BookingId>,
    ) -> Result<BTreeMap<BookingId, BookingLessonGoal>, Unavailable> {
        if booking_ids.is_empty() {
            return Ok(BTreeMap::new());
        }
        let ids: Vec<Uuid> = booking_ids
            .iter()
            .map(|id| booking_id_uuid::to_uuid(*id))
            .collect();
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT booking_id, body, created_at, updated_at \
             FROM scheduling.booking_lesson_goals WHERE booking_id = ANY($1)",
        )
        .bind(ids)
        .fetch_all(&self.pool)
        .await
        .map_err(Unavailable::new)?;
        rows.into_iter()
            .map(|row| to_goal(row).map(|goal| (goal.booking_id(), goal)))
            .collect()
    }

    async fn save<F>(
        &self,
        booking_id: BookingId,
        write: F,
    ) -> Result<BookingLessonGoal, SaveBookingLessonGoalError>
    where
        F: FnOnce(
                &Booking,
                Option<&BookingLessonGoal>,
            ) -> Result<BookingLessonGoal, BookingLessonGoalError>
            + Send,
    {
        let id = booking_id_uuid::to_uuid(booking_id);
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let booking_row: Option<BookingRow> =
            sqlx::query_as(select_bookings!("WHERE b.booking_id = $1 FOR UPDATE OF b"))
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(unavailable)?;
        let Some(booking_row) = booking_row else {
            return Err(SaveBookingLessonGoalError::BookingNotFound);
        };
        let booking =
            booking_from_row(booking_row).map_err(SaveBookingLessonGoalError::Unavailable)?;
        let previous: Option<Row> = sqlx::query_as(
            "SELECT booking_id, body, created_at, updated_at \
             FROM scheduling.booking_lesson_goals WHERE booking_id = $1",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(unavailable)?;
        let previous = previous
            .map(to_goal)
            .transpose()
            .map_err(SaveBookingLessonGoalError::Unavailable)?;

        let goal =
            write(&booking, previous.as_ref()).map_err(SaveBookingLessonGoalError::Rejected)?;

        sqlx::query(
            "INSERT INTO scheduling.booking_lesson_goals (booking_id, body, created_at, updated_at) \
             VALUES ($1, $2, $3, $4) \
             ON CONFLICT (booking_id) DO UPDATE SET body = EXCLUDED.body, updated_at = EXCLUDED.updated_at",
        )
        .bind(id)
        .bind(goal.body().as_str())
        .bind(timestamp(goal.created_at()))
        .bind(timestamp(goal.updated_at()))
        .execute(&mut *tx)
        .await
        .map_err(unavailable)?;
        tx.commit().await.map_err(unavailable)?;
        Ok(goal)
    }
}
