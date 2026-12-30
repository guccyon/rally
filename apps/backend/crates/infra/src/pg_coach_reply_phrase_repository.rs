//! コーチの定型文の保存先（Postgres の `messaging.coach_reply_phrases`）。

use std::time::SystemTime;

use application::{
    Unavailable,
    identity::account_id_uuid,
    messaging::{
        CoachReplyPhraseRepository, NewCoachReplyPhrase, ReplyPhraseCreateError,
        ReplyPhraseSaveError, coach_reply_phrase_id_uuid,
    },
};
use domain::{
    identity::AccountId,
    messaging::{
        CoachReplyPhrase, CoachReplyPhraseBody, CoachReplyPhraseChange, CoachReplyPhraseId,
        CoachReplyPhraseRevision, CoachReplyPhraseTitle,
    },
};
use sqlx::{
    PgPool,
    types::{Uuid, time::OffsetDateTime},
};

use crate::pg_support::{lock, timestamp};

/// [`CoachReplyPhraseRepository`] の Postgres 実装。
///
/// 作るは 1 つのトランザクションの中で、コーチごとの advisory lock（`messaging.coach_reply_phrases:<コーチの ID>`。
/// 枠の `scheduling.slots:<コーチの ID>` とは名前空間を分ける）を取ってから件数を数え、domain の
/// `CoachReplyPhrase::decide_create` で判定して足す。直す・消すは `WHERE phrase_id AND coach_id AND revision = 前の版`
/// で、0 行なら [`ReplyPhraseSaveError::Conflict`]。題・本文はログにも誤りの文にも出さない。
#[derive(Debug, Clone)]
pub struct PgCoachReplyPhraseRepository {
    pool: PgPool,
}

impl PgCoachReplyPhraseRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

macro_rules! columns {
    () => {
        "phrase_id, coach_id, title, body, revision, created_at, updated_at"
    };
}

type Row = (
    Uuid,
    Uuid,
    String,
    String,
    i32,
    OffsetDateTime,
    OffsetDateTime,
);

fn to_phrase(row: Row) -> Result<CoachReplyPhrase, Unavailable> {
    let (phrase_id, coach_id, title, body, revision, created_at, updated_at) = row;
    // DB の値が domain の規則に合わないときも、題・本文は誤りの文に入れない
    let title = CoachReplyPhraseTitle::parse(&title)
        .map_err(|_| Unavailable::new("保存された定型文の題が domain の規則に合わない"))?;
    let body = CoachReplyPhraseBody::parse(&body)
        .map_err(|_| Unavailable::new("保存された定型文の本文が domain の規則に合わない"))?;
    let revision = u32::try_from(revision)
        .ok()
        .and_then(CoachReplyPhraseRevision::new)
        .ok_or_else(|| Unavailable::new("保存された定型文の版が 1 以上でない"))?;
    Ok(CoachReplyPhrase::restore(
        coach_reply_phrase_id_uuid::from_uuid(phrase_id),
        account_id_uuid::from_uuid(coach_id),
        title,
        body,
        revision,
        SystemTime::from(created_at),
        SystemTime::from(updated_at),
    ))
}

fn revision_value(revision: CoachReplyPhraseRevision) -> Result<i32, Unavailable> {
    i32::try_from(revision.get()).map_err(|_| Unavailable::new("定型文の版が大きすぎる"))
}

impl CoachReplyPhraseRepository for PgCoachReplyPhraseRepository {
    async fn list_by_coach(&self, coach: AccountId) -> Result<Vec<CoachReplyPhrase>, Unavailable> {
        let rows: Vec<Row> = sqlx::query_as(concat!(
            "SELECT ",
            columns!(),
            " FROM messaging.coach_reply_phrases
             WHERE coach_id = $1 ORDER BY created_at DESC, phrase_id"
        ))
        .bind(account_id_uuid::to_uuid(coach))
        .fetch_all(&self.pool)
        .await
        .map_err(Unavailable::new)?;
        rows.into_iter().map(to_phrase).collect()
    }

    async fn find(
        &self,
        coach: AccountId,
        id: CoachReplyPhraseId,
    ) -> Result<Option<CoachReplyPhrase>, Unavailable> {
        let row: Option<Row> = sqlx::query_as(concat!(
            "SELECT ",
            columns!(),
            " FROM messaging.coach_reply_phrases
             WHERE phrase_id = $1 AND coach_id = $2"
        ))
        .bind(coach_reply_phrase_id_uuid::to_uuid(id))
        .bind(account_id_uuid::to_uuid(coach))
        .fetch_optional(&self.pool)
        .await
        .map_err(Unavailable::new)?;
        row.map(to_phrase).transpose()
    }

    async fn create(
        &self,
        draft: NewCoachReplyPhrase,
    ) -> Result<CoachReplyPhrase, ReplyPhraseCreateError> {
        let coach_uuid = account_id_uuid::to_uuid(draft.coach);
        let mut tx = self.pool.begin().await.map_err(Unavailable::new)?;
        // トランザクションの終わりに解放される。数えてから足すまでをコーチごとに直列にする
        lock(
            &mut tx,
            &format!("messaging.coach_reply_phrases:{coach_uuid}"),
        )
        .await
        .map_err(Unavailable::new)?;
        let existing: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM messaging.coach_reply_phrases WHERE coach_id = $1",
        )
        .bind(coach_uuid)
        .fetch_one(&mut *tx)
        .await
        .map_err(Unavailable::new)?;
        let existing = usize::try_from(existing).map_err(Unavailable::new)?;
        let phrase = CoachReplyPhrase::decide_create(
            existing,
            draft.id,
            draft.coach,
            draft.title,
            draft.body,
            draft.now,
        )?;
        sqlx::query(concat!(
            "INSERT INTO messaging.coach_reply_phrases (",
            columns!(),
            ") VALUES ($1, $2, $3, $4, $5, $6, $7)"
        ))
        .bind(coach_reply_phrase_id_uuid::to_uuid(phrase.id()))
        .bind(coach_uuid)
        .bind(phrase.title().as_str())
        .bind(phrase.body().as_str())
        .bind(revision_value(phrase.revision())?)
        .bind(timestamp(phrase.created_at()))
        .bind(timestamp(phrase.updated_at()))
        .execute(&mut *tx)
        .await
        .map_err(Unavailable::new)?;
        tx.commit().await.map_err(Unavailable::new)?;
        Ok(phrase)
    }

    async fn apply(
        &self,
        coach: AccountId,
        change: &CoachReplyPhraseChange,
        previous: CoachReplyPhraseRevision,
    ) -> Result<(), ReplyPhraseSaveError> {
        let coach_uuid = account_id_uuid::to_uuid(coach);
        let affected = match change {
            CoachReplyPhraseChange::Update(phrase) => sqlx::query(
                "UPDATE messaging.coach_reply_phrases
                 SET title = $4, body = $5, revision = $6, updated_at = $7
                 WHERE phrase_id = $1 AND coach_id = $2 AND revision = $3",
            )
            .bind(coach_reply_phrase_id_uuid::to_uuid(phrase.id()))
            .bind(coach_uuid)
            .bind(revision_value(previous)?)
            .bind(phrase.title().as_str())
            .bind(phrase.body().as_str())
            .bind(revision_value(phrase.revision())?)
            .bind(timestamp(phrase.updated_at()))
            .execute(&self.pool)
            .await
            .map_err(Unavailable::new)?
            .rows_affected(),
            CoachReplyPhraseChange::Delete { id } => sqlx::query(
                "DELETE FROM messaging.coach_reply_phrases
                 WHERE phrase_id = $1 AND coach_id = $2 AND revision = $3",
            )
            .bind(coach_reply_phrase_id_uuid::to_uuid(*id))
            .bind(coach_uuid)
            .bind(revision_value(previous)?)
            .execute(&self.pool)
            .await
            .map_err(Unavailable::new)?
            .rows_affected(),
            CoachReplyPhraseChange::Unchanged => return Ok(()),
        };
        if affected == 0 {
            return Err(ReplyPhraseSaveError::Conflict);
        }
        Ok(())
    }
}
