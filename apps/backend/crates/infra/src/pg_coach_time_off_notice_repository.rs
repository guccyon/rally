//! コーチの休みの予告の保存先（Postgres の `scheduling.coach_time_off_notices`）。

use std::time::SystemTime;

use application::{
    Unavailable,
    identity::account_id_uuid,
    scheduling::{
        CoachTimeOffNoticeRepository, SaveCoachTimeOffNoticeError, TimeOffChange,
        coach_time_off_notice_id_uuid,
    },
};
use domain::{
    identity::AccountId,
    scheduling::{BookingPeriod, CoachTimeOffMessage, CoachTimeOffNotice, CoachTimeOffNoticeError},
};
use sqlx::{
    PgPool, Postgres, Transaction,
    types::{Uuid, time::OffsetDateTime},
};

use crate::pg_support::{lock, timestamp};

/// [`CoachTimeOffNoticeRepository`] の Postgres 実装。
///
/// `change` は 1 つのトランザクションの中で、コーチごとの advisory lock（`scheduling.coach_time_off_notices:<コーチの ID>`。
/// 枠の `scheduling.slots:<コーチの ID>` とは名前空間を分ける）を取ってから、そのコーチの予告を全部読み、`decide`（domain の
/// 判定）の答えを INSERT（同じ ID なら置き換え）/ DELETE する。重なりの不変条件は DB の制約でなく、この直列化で守る
/// （ADR 0028）。ひとことはログにも誤りの文にも出さない。
#[derive(Debug, Clone)]
pub struct PgCoachTimeOffNoticeRepository {
    pool: PgPool,
}

impl PgCoachTimeOffNoticeRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

macro_rules! columns {
    () => {
        "notice_id, coach_id, starts_at, ends_at, message, created_at, updated_at"
    };
}

type Row = (
    Uuid,
    Uuid,
    OffsetDateTime,
    OffsetDateTime,
    Option<String>,
    OffsetDateTime,
    OffsetDateTime,
);

fn to_notice(row: Row) -> Result<CoachTimeOffNotice, Unavailable> {
    let (notice_id, coach_id, starts_at, ends_at, message, created_at, updated_at) = row;
    let period = BookingPeriod::new(SystemTime::from(starts_at), SystemTime::from(ends_at))
        .map_err(|_| Unavailable::new("保存された休みの予告の期間が domain の規則に合わない"))?;
    // DB の値が domain の規則に合わないときも、ひとことは誤りの文に入れない
    let message = CoachTimeOffMessage::parse(message).map_err(|_| {
        Unavailable::new("保存された休みの予告のひとことが domain の規則に合わない")
    })?;
    Ok(CoachTimeOffNotice::restore(
        coach_time_off_notice_id_uuid::from_uuid(notice_id),
        account_id_uuid::from_uuid(coach_id),
        period,
        message,
        SystemTime::from(created_at),
        SystemTime::from(updated_at),
    ))
}

async fn write(
    tx: &mut Transaction<'_, Postgres>,
    coach: Uuid,
    change: &TimeOffChange,
) -> Result<(), sqlx::Error> {
    match change {
        TimeOffChange::Save(notice) => {
            // 同じ ID の行は置き換える。ほかのコーチの行は置き換えない（coach_id が違えば何もしない）
            sqlx::query(concat!(
                "INSERT INTO scheduling.coach_time_off_notices (",
                columns!(),
                ") VALUES ($1, $2, $3, $4, $5, $6, $7)
                 ON CONFLICT (notice_id) DO UPDATE
                 SET starts_at = EXCLUDED.starts_at, ends_at = EXCLUDED.ends_at,
                     message = EXCLUDED.message, updated_at = EXCLUDED.updated_at
                 WHERE scheduling.coach_time_off_notices.coach_id = EXCLUDED.coach_id"
            ))
            .bind(coach_time_off_notice_id_uuid::to_uuid(notice.id()))
            .bind(account_id_uuid::to_uuid(notice.coach_id()))
            .bind(timestamp(notice.period().starts_at()))
            .bind(timestamp(notice.period().ends_at()))
            .bind(notice.message().as_str())
            .bind(timestamp(notice.created_at()))
            .bind(timestamp(notice.updated_at()))
            .execute(&mut **tx)
            .await?;
        }
        TimeOffChange::Delete(id) => {
            sqlx::query(
                "DELETE FROM scheduling.coach_time_off_notices WHERE notice_id = $1 AND coach_id = $2",
            )
            .bind(coach_time_off_notice_id_uuid::to_uuid(*id))
            .bind(coach)
            .execute(&mut **tx)
            .await?;
        }
        TimeOffChange::Nothing => {}
    }
    Ok(())
}

impl CoachTimeOffNoticeRepository for PgCoachTimeOffNoticeRepository {
    async fn list_active(
        &self,
        coach: AccountId,
        now: SystemTime,
    ) -> Result<Vec<CoachTimeOffNotice>, Unavailable> {
        let rows: Vec<Row> = sqlx::query_as(concat!(
            "SELECT ",
            columns!(),
            " FROM scheduling.coach_time_off_notices
             WHERE coach_id = $1 AND ends_at > $2 ORDER BY starts_at, notice_id"
        ))
        .bind(account_id_uuid::to_uuid(coach))
        .bind(timestamp(now))
        .fetch_all(&self.pool)
        .await
        .map_err(Unavailable::new)?;
        rows.into_iter().map(to_notice).collect()
    }

    async fn change<F>(
        &self,
        coach: AccountId,
        decide: F,
    ) -> Result<TimeOffChange, SaveCoachTimeOffNoticeError>
    where
        F: FnOnce(&[CoachTimeOffNotice]) -> Result<TimeOffChange, CoachTimeOffNoticeError> + Send,
    {
        let coach_uuid = account_id_uuid::to_uuid(coach);
        let mut tx = self.pool.begin().await.map_err(Unavailable::new)?;
        // トランザクションの終わりに解放される。読んでから書くまでをコーチごとに直列にする
        lock(
            &mut tx,
            &format!("scheduling.coach_time_off_notices:{coach_uuid}"),
        )
        .await
        .map_err(Unavailable::new)?;
        let rows: Vec<Row> = sqlx::query_as(concat!(
            "SELECT ",
            columns!(),
            " FROM scheduling.coach_time_off_notices
             WHERE coach_id = $1 ORDER BY starts_at, notice_id"
        ))
        .bind(coach_uuid)
        .fetch_all(&mut *tx)
        .await
        .map_err(Unavailable::new)?;
        let notices = rows
            .into_iter()
            .map(to_notice)
            .collect::<Result<Vec<_>, _>>()?;
        // 断られたらトランザクションを捨てる（何も書かない）
        let change = decide(&notices)?;
        write(&mut tx, coach_uuid, &change)
            .await
            .map_err(Unavailable::new)?;
        tx.commit().await.map_err(Unavailable::new)?;
        Ok(change)
    }
}
