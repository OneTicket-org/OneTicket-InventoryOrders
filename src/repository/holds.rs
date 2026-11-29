use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{
    PgPool, Postgres, Transaction,
    migrate::{MigrateError, Migrator},
    postgres::PgDatabaseError,
    prelude::FromRow,
};

use crate::{
    domain::{HoldRecord, HoldState, SeatStatus},
    service::holds::{HoldRepository, HoldTransaction, StoreError},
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

#[derive(FromRow)]
pub struct HoldRow {
    id: i64,
    event_id: i64,
    seat: String,
    state: String,
    expires_at: DateTime<Utc>,
    customer_email: Option<String>,
}

#[async_trait]
impl HoldRepository for PgHolds {
    async fn begin(&self) -> Result<Box<dyn HoldTransaction>, StoreError> {
        Ok(Box::new(PgTransaction {
            tx: self.pool.begin().await?,
        }))
    }

    async fn list_active_holds(&self) -> Result<Vec<HoldRecord>, StoreError> {
        let rows = sqlx::query_as::<_, HoldRow>(
            "SELECT id, event_id, seat, state, expires_at, customer_email
             FROM holds
             WHERE state = 'ACTIVE'",
        )
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter()
            .map(|row| {
                let state = HoldState::try_from(row.state.as_str()).map_err(StoreError::Failed)?;
                Ok(HoldRecord {
                    hold_id: row.id,
                    event_id: row.event_id,
                    seat: row.seat,
                    expires_at: row.expires_at,
                    state,
                    customer_email: row.customer_email,
                })
            })
            .collect()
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
        let result = sqlx::query(
            "UPDATE seats
             SET status = $1, version = version + 1
             WHERE event_id = $2 AND label = $3 AND status = $4",
        )
        .bind(text_of(to))
        .bind(event_id)
        .bind(label)
        .bind(text_of(from))
        .execute(&mut *self.tx)
        .await?;

        Ok(result.rows_affected() == 1)
    }

    async fn next_id(&mut self) -> Result<i64, StoreError> {
        let id = sqlx::query_scalar("SELECT nextval(pg_get_serial_sequence('holds', 'id'))")
            .fetch_one(&mut *self.tx)
            .await?;
        Ok(id)
    }

    async fn save(&mut self, hold: &HoldRecord) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO holds (id, event_id, seat, state, expires_at, created_at, customer_email)
             OVERRIDING SYSTEM VALUE
             VALUES ($1, $2, $3, $4, $5, NOW(), $6)
             ON CONFLICT (id) DO UPDATE SET
                 state = EXCLUDED.state,
                 expires_at = EXCLUDED.expires_at,
                 customer_email = EXCLUDED.customer_email,
                 version = holds.version + 1",
        )
        .bind(hold.hold_id)
        .bind(hold.event_id)
        .bind(&hold.seat)
        .bind(hold.state.as_str())
        .bind(hold.expires_at)
        .bind(&hold.customer_email)
        .execute(&mut *self.tx)
        .await?;

        Ok(())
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
