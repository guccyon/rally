//! コーチの「自分の生徒」とレッスンの日時を読む（Postgres の `scheduling.bookings`・`scheduling.slots`・
//! `async_lesson.videos` を読むだけ）。

use std::time::SystemTime;

use application::{
    Unavailable,
    identity::account_id_uuid,
    matching::{CoachStudentContact, CoachStudentLookup, NoteLesson},
    scheduling::booking_id_uuid,
};
use domain::{identity::AccountId, scheduling::BookingStatus};
use sqlx::{
    PgPool,
    types::{Uuid, time::OffsetDateTime},
};

use crate::{pg_support::timestamp, scheduling_values::booking_status_value};

/// [`CoachStudentLookup`] の Postgres 実装。
///
/// 「自分の生徒」は、そのコーチのスロットへの予約（状態を問わない）があるか、そのコーチに動画を送った生徒。
/// 直近の接点はスロットの開始と動画を送った時刻のうち最も遅いもの。`lessons_around` はキャンセル済みを除く。
#[derive(Debug, Clone)]
pub struct PgCoachStudentLookup {
    pool: PgPool,
}

impl PgCoachStudentLookup {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// 開始が `now` 以降（`next`）か `now` より前（前回）の、キャンセル済みでないレッスン 1 件。
    async fn lesson(
        &self,
        coach: AccountId,
        student: AccountId,
        now: SystemTime,
        next: bool,
    ) -> Result<Option<NoteLesson>, Unavailable> {
        let sql = if next {
            "SELECT b.booking_id, s.starts_at, s.ends_at
             FROM scheduling.bookings b JOIN scheduling.slots s ON s.slot_id = b.slot_id
             WHERE s.coach_id = $1 AND b.student_id = $2 AND b.status <> $4 AND s.starts_at >= $3
             ORDER BY s.starts_at ASC, b.booking_id LIMIT 1"
        } else {
            "SELECT b.booking_id, s.starts_at, s.ends_at
             FROM scheduling.bookings b JOIN scheduling.slots s ON s.slot_id = b.slot_id
             WHERE s.coach_id = $1 AND b.student_id = $2 AND b.status <> $4 AND s.starts_at < $3
             ORDER BY s.starts_at DESC, b.booking_id LIMIT 1"
        };
        let row: Option<(Uuid, OffsetDateTime, OffsetDateTime)> = sqlx::query_as(sql)
            .bind(account_id_uuid::to_uuid(coach))
            .bind(account_id_uuid::to_uuid(student))
            .bind(timestamp(now))
            .bind(booking_status_value(BookingStatus::Cancelled))
            .fetch_optional(&self.pool)
            .await
            .map_err(Unavailable::new)?;
        Ok(row.map(|(booking_id, starts_at, ends_at)| NoteLesson {
            booking_id: booking_id_uuid::from_uuid(booking_id),
            starts_at: SystemTime::from(starts_at),
            ends_at: SystemTime::from(ends_at),
        }))
    }
}

impl CoachStudentLookup for PgCoachStudentLookup {
    async fn list_students(
        &self,
        coach: AccountId,
    ) -> Result<Vec<CoachStudentContact>, Unavailable> {
        let rows: Vec<(Uuid, OffsetDateTime)> = sqlx::query_as(
            "SELECT student_id, max(contact_at) FROM (
                 SELECT b.student_id, s.starts_at AS contact_at
                 FROM scheduling.bookings b JOIN scheduling.slots s ON s.slot_id = b.slot_id
                 WHERE s.coach_id = $1
                 UNION ALL
                 SELECT student_id, submitted_at FROM async_lesson.videos WHERE coach_id = $1
             ) contacts
             GROUP BY student_id
             ORDER BY student_id",
        )
        .bind(account_id_uuid::to_uuid(coach))
        .fetch_all(&self.pool)
        .await
        .map_err(Unavailable::new)?;
        Ok(rows
            .into_iter()
            .map(|(student_id, last)| CoachStudentContact {
                student_id: account_id_uuid::from_uuid(student_id),
                last_contact_at: SystemTime::from(last),
            })
            .collect())
    }

    async fn is_student_of(
        &self,
        coach: AccountId,
        student: AccountId,
    ) -> Result<bool, Unavailable> {
        sqlx::query_scalar(
            "SELECT EXISTS (
                 SELECT 1 FROM scheduling.bookings b JOIN scheduling.slots s ON s.slot_id = b.slot_id
                 WHERE s.coach_id = $1 AND b.student_id = $2
             ) OR EXISTS (
                 SELECT 1 FROM async_lesson.videos WHERE coach_id = $1 AND student_id = $2
             )",
        )
        .bind(account_id_uuid::to_uuid(coach))
        .bind(account_id_uuid::to_uuid(student))
        .fetch_one(&self.pool)
        .await
        .map_err(Unavailable::new)
    }

    async fn lessons_around(
        &self,
        coach: AccountId,
        student: AccountId,
        now: SystemTime,
    ) -> Result<(Option<NoteLesson>, Option<NoteLesson>), Unavailable> {
        let next = self.lesson(coach, student, now, true).await?;
        let previous = self.lesson(coach, student, now, false).await?;
        Ok((next, previous))
    }
}
