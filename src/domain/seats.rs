use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum SeatStatus {
    Free,
    Held,
    Sold,
}

impl SeatStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            SeatStatus::Free => "FREE",
            SeatStatus::Held => "HELD",
            SeatStatus::Sold => "SOLD",
        }
    }
}

impl TryFrom<&str> for SeatStatus {
    type Error = String;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value {
            "FREE" => Ok(SeatStatus::Free),
            "HELD" => Ok(SeatStatus::Held),
            "SOLD" => Ok(SeatStatus::Sold),
            other => Err(format!("unknown seat status: {other}")),
        }
    }
}

/// A seat of the inventory of an event, as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatRecord {
    pub id: i64,
    pub event_id: i64,
    pub label: String,
    pub sector: String,
    pub status: SeatStatus,
    pub version: i64,
    /// The decimal amount with exactly two fraction digits, as NUMERIC(12,2) prints it ([BIZ-23]).
    pub amount: String,
    pub currency: String,
}

/// One page of the seats of an event, by ascending seat id ([API-35]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatPage {
    pub items: Vec<SeatRecord>,
    pub next_cursor: Option<String>,
    pub limit: u32,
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
