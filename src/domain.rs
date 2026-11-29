use chrono::{DateTime, Utc};
use serde::Serialize;

#[derive(Debug, PartialEq, Eq)]
pub struct IllegalTransition {
    pub from: HoldState,
    pub attempted: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum SeatStatus {
    Free,
    Held,
    Sold,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatId(String);

impl SeatId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SeatId {
    type Error = String;

    fn try_from(label: String) -> Result<SeatId, String> {
        let mut chars = label.chars();
        let row = chars.next().is_some_and(|c| c.is_ascii_uppercase());
        let number = chars.as_str();
        let number_ok = (1..=2).contains(&number.len())
            && number.chars().all(|c| c.is_ascii_digit())
            && !number.starts_with('0');
        if row && number_ok {
            Ok(SeatId(label))
        } else {
            Err("must be a capital letter and a number from 1 to 99, such as E14".to_string())
        }
    }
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Email(String);

impl Email {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Email {
    type Error = String;

    fn try_from(address: String) -> Result<Email, String> {
        if address.chars().count() > 254 {
            return Err("must have at most 254 characters".to_string());
        }
        if address.chars().any(char::is_whitespace) {
            return Err("must not contain spaces".to_string());
        }
        let Some((local, domain)) = address.split_once('@') else {
            return Err("must have one @, with a name before it".to_string());
        };
        if local.is_empty() || domain.contains('@') {
            return Err("must have one @, with a name before it".to_string());
        }
        if !domain.contains('.') || domain.starts_with('.') || domain.ends_with('.') {
            return Err(
                "must have a domain with a dot after the @, such as example.test".to_string(),
            );
        }
        Ok(Email(address.to_lowercase()))
    }
}
