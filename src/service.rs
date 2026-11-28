use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};

use crate::{
    domain::{Email, HoldRecord, SeatId, SeatStatus},
    error::{AppError, HoldError},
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
        id: i64,
        seat: &SeatId,
        customer: Option<&Email>,
    ) -> Result<HoldRecord, HoldError> {
        unimplemented!();
    }
}

#[async_trait]
pub trait HoldRepository: Send + Sync {
    async fn begin(&self) -> Result<Box<dyn HoldTransaction>, StoreError>;
    // One hold, or `None` if the id does not exist.
    // async fn find(&self, hold_id: i64) -> Result<Option<HoldRecord>, StoreError>;

    // The holds whose state is Active.
    // async fn active(&self) -> Result<Vec<HoldRecord>, StoreError>;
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

    // The id of a new hold.
    async fn next_id(&mut self) -> Result<i64, StoreError>;

    // Stores a hold, replacing the one that has the same id, if any.
    async fn save(&mut self, hold: &HoldRecord) -> Result<(), StoreError>;

    // Ends the transaction, and keeps its changes.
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
