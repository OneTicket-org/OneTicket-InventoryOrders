use async_trait::async_trait;
use sqlx::{
    PgPool, Postgres, Transaction,
    migrate::{MigrateError, Migrator},
    postgres::PgDatabaseError,
};

use crate::{
    domain::{HoldRecord, SeatStatus},
    service::{HoldRepository, HoldTransaction, StoreError},
};

pub fn migrator() -> Migrator {
    let mut migrator = sqlx::migrate!();
    migrator.set_ignore_missing(true);
    migrator
}

pub fn migration_failure(e: &MigrateError) -> String {
    let MigrateError::ExecuteMigration(sqlx::Error::Database(db), version) = e else {
        return e.to_string();
    };
    let detail = db
        .try_downcast_ref::<PgDatabaseError>()
        .and_then(|pg| pg.detail())
        .unwrap_or("");
    format!("migration {version}: {}\n{detail}", db.message())
}

pub async fn schema_version(pool: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT coalesce(max(version), 0) FROM _sqlx_migrations WHERE success")
        .fetch_one(pool)
        .await
}

pub struct PgHolds {
    pool: PgPool,
}

impl PgHolds {
    pub fn new(pool: PgPool) -> PgHolds {
        PgHolds { pool }
    }
}

#[async_trait]
impl HoldRepository for PgHolds {
    async fn begin(&self) -> Result<Box<dyn HoldTransaction>, StoreError> {
        Ok(Box::new(PgTransaction {
            tx: self.pool.begin().await?,
        }))
    }
}

impl From<sqlx::Error> for StoreError {
    fn from(e: sqlx::Error) -> StoreError {
        StoreError::Failed(e.to_string())
    }
}

/// A transaction of PostgreSQL: every statement runs on its connection, through `&mut *self.tx`.
/// SQLx rolls it back when it is dropped without `commit`.
pub struct PgTransaction {
    tx: Transaction<'static, Postgres>,
}

#[async_trait]
impl HoldTransaction for PgTransaction {
    async fn change_seat_status(
        &mut self,
        event_id: i64,
        label: &str,
        from: SeatStatus,
        to: SeatStatus,
    ) -> Result<bool, StoreError> {
        let status: Option<String> =
            sqlx::query_scalar("SELECT status FROM seats WHERE event_id = $1 AND label = $2")
                .bind(event_id)
                .bind(label)
                .fetch_optional(&mut *self.tx)
                .await?;
        if status.as_deref() != Some(text_of(from)) {
            return Ok(false);
        }
        sqlx::query("UPDATE seats SET status = $1, version = version + 1 WHERE event_id = $2 AND label = $3")
            .bind(text_of(to))
            .bind(event_id)
            .bind(label)
            .execute(&mut *self.tx)
            .await?;
        Ok(true)
    }

    // The ids of new holds come from the sequence hold_ids (TODO(lab03a) task 1).
    async fn next_id(&mut self) -> Result<i64, StoreError> {
        todo!("TODO(lab03a) task 2")
    }

    async fn save(&mut self, hold: &HoldRecord) -> Result<(), StoreError> {
        todo!("TODO(lab03a) task 2")
    }

    async fn commit(self: Box<Self>) -> Result<(), StoreError> {
        Ok(self.tx.commit().await?)
    }
}

fn text_of(status: SeatStatus) -> &'static str {
    match status {
        SeatStatus::Free => "FREE",
        SeatStatus::Held => "HELD",
        SeatStatus::Sold => "SOLD",
    }
}
