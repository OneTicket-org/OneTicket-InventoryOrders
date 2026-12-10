use chrono::{DateTime, Utc};

#[derive(Debug, PartialEq, Eq)]
pub struct IllegalTransition {
    pub from: HoldState,
    pub attempted: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoldRecord {
    pub hold_id: i64,
    pub event_id: i64,
    pub seat: String,
    pub expires_at: DateTime<Utc>,
    pub state: HoldState,
    pub customer_email: Option<String>,
}

/// Data for creating a new hold (without the database-generated ID)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewHold {
    pub event_id: i64,
    pub seat: String,
    pub expires_at: DateTime<Utc>,
    pub state: HoldState,
    pub customer_email: Option<String>,
}

/// The states of a hold. A hold is placed Active; it can be released by the client, it
/// expires when its time is over, and it is converted when it becomes part of an order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldState {
    Active,
    Released,
    Expired,
    Converted,
}

impl HoldState {
    pub fn as_str(&self) -> &'static str {
        match self {
            HoldState::Active => "ACTIVE",
            HoldState::Released => "RELEASED",
            HoldState::Expired => "EXPIRED",
            HoldState::Converted => "CONVERTED",
        }
    }

    pub fn expire(self) -> Result<HoldState, IllegalTransition> {
        match self {
            HoldState::Active => Ok(HoldState::Expired),
            HoldState::Released | HoldState::Expired | HoldState::Converted => {
                Err(IllegalTransition {
                    from: self,
                    attempted: "expire",
                })
            }
        }
    }
}

impl TryFrom<&str> for HoldState {
    type Error = String;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value {
            "ACTIVE" => Ok(HoldState::Active),
            "RELEASED" => Ok(HoldState::Released),
            "EXPIRED" => Ok(HoldState::Expired),
            "CONVERTED" => Ok(HoldState::Converted),
            other => Err(format!("unknown hold state: {other}")),
        }
    }
}
