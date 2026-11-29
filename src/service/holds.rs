use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};

use crate::{
    domain::{Email, HoldRecord, HoldState, SeatId, SeatStatus},
    error::HoldError,
};

pub struct HoldsService {
    holds: Arc<dyn HoldRepository>,
    clock: Arc<dyn Clock>,
    hold_ttl_seconds: i64,
    max_holds_per_customer: usize,
}

impl HoldsService {
    pub fn new(
        holds: Arc<dyn HoldRepository>,
        clock: Arc<dyn Clock>,
        hold_ttl_seconds: i64,
        max_holds_per_customer: usize,
    ) -> HoldsService {
        HoldsService {
            holds,
            clock,
            hold_ttl_seconds,
            max_holds_per_customer,
        }
    }

    pub async fn place_hold(
        &self,
        event_id: i64,
        seat: &SeatId,
        customer: Option<&Email>,
    ) -> Result<HoldRecord, HoldError> {
        let now = self.clock.now();
        let expires_at = now + Duration::seconds(self.hold_ttl_seconds);

        if let Some(customer) = customer {
            let active_holds = self.holds.list_active_holds().await?;
            let count = active_holds
                .iter()
                .filter(|h| {
                    h.state == HoldState::Active
                        && h.expires_at > now
                        && h.customer_email.as_deref() == Some(customer.as_str())
                })
                .count();
            if count >= self.max_holds_per_customer {
                return Err(HoldError::TooManyHolds(self.max_holds_per_customer));
            }
        }

        let mut tx = self.holds.begin().await?;

        let seat_reserved = tx
            .change_seat_status(event_id, seat.as_str(), SeatStatus::Free, SeatStatus::Held)
            .await?;
        if !seat_reserved {
            return Err(HoldError::SeatNotFree);
        }

        let hold_id = tx.next_id().await?;
        let hold = HoldRecord {
            hold_id,
            event_id,
            seat: seat.as_str().to_string(),
            expires_at,
            state: HoldState::Active,
            customer_email: customer.map(|c| c.as_str().to_string()),
        };

        tx.save(&hold).await?;
        tx.commit().await?;

        Ok(hold)
    }

    pub async fn expire_due(&self) -> Result<usize, StoreError> {
        let now = self.clock.now();
        let due: Vec<HoldRecord> = self
            .holds
            .list_active_holds()
            .await?
            .into_iter()
            .filter(|h| h.expires_at <= now)
            .collect();
        if due.is_empty() {
            return Ok(0);
        }
        let mut tx = self.holds.begin().await?;
        for hold in &due {
            let Ok(state) = hold.state.expire() else {
                continue;
            };
            tx.save(&HoldRecord {
                state,
                ..hold.clone()
            })
            .await?;
            tx.change_seat_status(
                hold.event_id,
                &hold.seat,
                SeatStatus::Held,
                SeatStatus::Free,
            )
            .await?;
        }
        tx.commit().await?;
        Ok(due.len())
    }
}

#[async_trait]
pub trait HoldRepository: Send + Sync {
    async fn begin(&self) -> Result<Box<dyn HoldTransaction>, StoreError>;
    async fn list_active_holds(&self) -> Result<Vec<HoldRecord>, StoreError>;
}

#[async_trait]
pub trait HoldTransaction: Send {
    async fn change_seat_status(
        &mut self,
        event_id: i64,
        label: &str,
        from: SeatStatus,
        to: SeatStatus,
    ) -> Result<bool, StoreError>;

    async fn next_id(&mut self) -> Result<i64, StoreError>;
    async fn save(&mut self, hold: &HoldRecord) -> Result<(), StoreError>;
    async fn commit(self: Box<Self>) -> Result<(), StoreError>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum StoreError {
    Failed(String),
}

pub trait Clock: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
}

/// The clock of the running service.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}
