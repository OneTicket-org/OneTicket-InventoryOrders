use async_trait::async_trait;
use sqlx::{PgPool, prelude::FromRow};

use crate::{
    domain::seats::{SeatRecord, SeatStatus},
    service::{holds::StoreError, seats::SeatRepository},
};

pub struct PgSeats {
    pool: PgPool,
}

impl PgSeats {
    pub fn new(pool: PgPool) -> PgSeats {
        PgSeats { pool }
    }
}

#[derive(FromRow)]
struct SeatRow {
    id: i64,
    event_id: i64,
    label: String,
    sector: String,
    status: String,
    version: i64,
    amount: String,
    currency: String,
}

#[async_trait]
impl SeatRepository for PgSeats {
    async fn list_seats(
        &self,
        event_id: i64,
        after: Option<i64>,
        limit: i64,
    ) -> Result<Vec<SeatRecord>, StoreError> {
        // Keyset pagination on the primary key ([API-35]). `amount::text` keeps the scale of
        // NUMERIC(12,2), so the amount always has two fraction digits ([BIZ-23]).
        let rows = sqlx::query_as::<_, SeatRow>(
            "SELECT id, event_id, label, coalesce(sector, '') AS sector, status, version,
                    amount::text AS amount, currency
             FROM seats
             WHERE event_id = $1 AND id > $2
             ORDER BY id
             LIMIT $3",
        )
        .bind(event_id)
        .bind(after.unwrap_or(0))
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter()
            .map(|row| {
                let status =
                    SeatStatus::try_from(row.status.as_str()).map_err(StoreError::Failed)?;
                Ok(SeatRecord {
                    id: row.id,
                    event_id: row.event_id,
                    label: row.label,
                    sector: row.sector,
                    status,
                    version: row.version,
                    amount: row.amount,
                    currency: row.currency,
                })
            })
            .collect()
    }

    async fn event_has_seats(&self, event_id: i64) -> Result<bool, StoreError> {
        let exists = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM seats WHERE event_id = $1)",
        )
        .bind(event_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(exists)
    }
}
