//! コーチの生徒のメモの保存先（Postgres の `matching.coach_student_notes`）。

use std::time::SystemTime;

use application::{
    Unavailable,
    identity::account_id_uuid,
    matching::{CoachStudentNoteRepository, NoteSaveError},
};
use domain::{
    identity::AccountId,
    matching::{
        CoachStudentNote, CoachStudentNoteBody, CoachStudentNoteChange, CoachStudentNoteRevision,
    },
};
use sqlx::{
    PgPool,
    types::{Uuid, time::OffsetDateTime},
};

use crate::pg_support::timestamp;

/// [`CoachStudentNoteRepository`] の Postgres 実装。
///
/// コーチと生徒の組で 1 行（`coach_student_notes_pkey`）。Create は `ON CONFLICT DO NOTHING`、Update・Delete は
/// `WHERE revision = 前の版` で、0 行なら [`NoteSaveError::Conflict`]。本文はログにも誤りの文にも出さない。
#[derive(Debug, Clone)]
pub struct PgCoachStudentNoteRepository {
    pool: PgPool,
}

impl PgCoachStudentNoteRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

type Row = (Uuid, Uuid, String, i32, OffsetDateTime, OffsetDateTime);

fn to_note(row: Row) -> Result<CoachStudentNote, Unavailable> {
    let (coach_id, student_id, body, revision, created_at, updated_at) = row;
    // DB の値が domain の規則に合わないときも、本文は誤りの文に入れない
    let body = CoachStudentNoteBody::parse(&body)
        .ok()
        .flatten()
        .ok_or_else(|| Unavailable::new("保存されたメモの本文が domain の規則に合わない"))?;
    let revision = u32::try_from(revision)
        .ok()
        .and_then(CoachStudentNoteRevision::new)
        .ok_or_else(|| Unavailable::new("保存されたメモの版が 1 以上でない"))?;
    Ok(CoachStudentNote::restore(
        account_id_uuid::from_uuid(coach_id),
        account_id_uuid::from_uuid(student_id),
        body,
        revision,
        SystemTime::from(created_at),
        SystemTime::from(updated_at),
    ))
}

fn revision_value(revision: CoachStudentNoteRevision) -> Result<i32, Unavailable> {
    i32::try_from(revision.get()).map_err(|_| Unavailable::new("メモの版が大きすぎる"))
}

impl CoachStudentNoteRepository for PgCoachStudentNoteRepository {
    async fn find(
        &self,
        coach: AccountId,
        student: AccountId,
    ) -> Result<Option<CoachStudentNote>, Unavailable> {
        let row: Option<Row> = sqlx::query_as(
            "SELECT coach_id, student_id, body, revision, created_at, updated_at
             FROM matching.coach_student_notes WHERE coach_id = $1 AND student_id = $2",
        )
        .bind(account_id_uuid::to_uuid(coach))
        .bind(account_id_uuid::to_uuid(student))
        .fetch_optional(&self.pool)
        .await
        .map_err(Unavailable::new)?;
        row.map(to_note).transpose()
    }

    async fn list_by_coach(&self, coach: AccountId) -> Result<Vec<CoachStudentNote>, Unavailable> {
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT coach_id, student_id, body, revision, created_at, updated_at
             FROM matching.coach_student_notes WHERE coach_id = $1 ORDER BY student_id",
        )
        .bind(account_id_uuid::to_uuid(coach))
        .fetch_all(&self.pool)
        .await
        .map_err(Unavailable::new)?;
        rows.into_iter().map(to_note).collect()
    }

    async fn apply(
        &self,
        coach: AccountId,
        student: AccountId,
        change: &CoachStudentNoteChange,
        previous: Option<CoachStudentNoteRevision>,
    ) -> Result<(), NoteSaveError> {
        let coach_uuid = account_id_uuid::to_uuid(coach);
        let student_uuid = account_id_uuid::to_uuid(student);
        let affected = match change {
            CoachStudentNoteChange::Create(note) => sqlx::query(
                "INSERT INTO matching.coach_student_notes
                         (coach_id, student_id, body, revision, created_at, updated_at)
                     VALUES ($1, $2, $3, $4, $5, $6)
                     ON CONFLICT ON CONSTRAINT coach_student_notes_pkey DO NOTHING",
            )
            .bind(coach_uuid)
            .bind(student_uuid)
            .bind(note.body().as_str())
            .bind(revision_value(note.revision())?)
            .bind(timestamp(note.created_at()))
            .bind(timestamp(note.updated_at()))
            .execute(&self.pool)
            .await
            .map_err(Unavailable::new)?
            .rows_affected(),
            CoachStudentNoteChange::Update(note) => {
                let Some(previous) = previous else {
                    return Err(NoteSaveError::Conflict);
                };
                sqlx::query(
                    "UPDATE matching.coach_student_notes
                     SET body = $4, revision = $5, updated_at = $6
                     WHERE coach_id = $1 AND student_id = $2 AND revision = $3",
                )
                .bind(coach_uuid)
                .bind(student_uuid)
                .bind(revision_value(previous)?)
                .bind(note.body().as_str())
                .bind(revision_value(note.revision())?)
                .bind(timestamp(note.updated_at()))
                .execute(&self.pool)
                .await
                .map_err(Unavailable::new)?
                .rows_affected()
            }
            CoachStudentNoteChange::Delete => {
                let Some(previous) = previous else {
                    return Err(NoteSaveError::Conflict);
                };
                sqlx::query(
                    "DELETE FROM matching.coach_student_notes
                     WHERE coach_id = $1 AND student_id = $2 AND revision = $3",
                )
                .bind(coach_uuid)
                .bind(student_uuid)
                .bind(revision_value(previous)?)
                .execute(&self.pool)
                .await
                .map_err(Unavailable::new)?
                .rows_affected()
            }
            CoachStudentNoteChange::Unchanged => return Ok(()),
        };
        if affected == 0 {
            return Err(NoteSaveError::Conflict);
        }
        Ok(())
    }
}
