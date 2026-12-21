use std::sync::Arc;

use axum::extract::rejection::PathRejection;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Json, Response};
use serde::{Deserialize, Serialize};
use time::{OffsetDateTime, UtcOffset};
use validator::Validate;

use crate::domain::{customers::Email, holds::HoldRecord, seats::SeatId};
use crate::error::{AppError, HoldError, ValidatedJson};
use crate::router::AppState;

#[derive(Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct HoldRequest {
    #[validate(length(min = 1, code = "required", message = "must not be empty"))]
    pub seat: String,
    customer_email: Option<String>,
}

/// The representation of a hold.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HoldResponse {
    pub hold_id: i64,
    pub event_id: i64,
    pub seat: String,
    pub expires_at: String,
}

pub async fn create_hold(
    State(app): State<Arc<AppState>>,
    id: Result<Path<i64>, PathRejection>,
    ValidatedJson(req): ValidatedJson<HoldRequest>,
) -> Result<Response, AppError> {
    let Path(id) = id?;
    let seat =
        SeatId::try_from(req.seat.clone()).map_err(|detail| AppError::field("seat", detail))?;

    let customer = match req.customer_email {
        Some(address) => {
            Some(Email::try_from(address).map_err(|detail| AppError::field("customer", detail))?)
        }
        None => None,
    };

    match app.holds.place_hold(id, &seat, customer.as_ref()).await {
        Ok(hold) => {
            let location = format!("/api/v1/holds/{}", hold.hold_id);
            Ok((
                StatusCode::CREATED,
                [(header::LOCATION, location)],
                Json(HoldResponse::from(hold)),
            )
                .into_response())
        }
        Err(HoldError::UnknownEvent) => Err(AppError::NotFound(format!("no event with id {id}"))),
        Err(HoldError::UnknownSeat) => Err(AppError::Invalid(format!(
            "event {id} has no seat {}",
            req.seat
        ))),
        Err(HoldError::SeatNotFree) => Err(AppError::Conflict(format!(
            "seat {} of event {id} is not free",
            req.seat
        ))),
        Err(HoldError::TooManyHolds(limit)) => Err(AppError::Conflict(format!(
            "customer {} already has {limit} active holds",
            customer.as_ref().map_or("", |c| c.as_str())
        ))),
        Err(HoldError::Store(e)) => Err(AppError::from(e)),
    }
}

impl From<HoldRecord> for HoldResponse {
    fn from(h: HoldRecord) -> HoldResponse {
        HoldResponse {
            hold_id: h.hold_id,
            event_id: h.event_id,
            seat: h.seat,
            expires_at: format_utc_seconds(h.expires_at),
        }
    }
}

/// RFC 3339 in UTC, truncated to whole seconds (`YYYY-MM-DDTHH:MM:SSZ`).
fn format_utc_seconds(time: OffsetDateTime) -> String {
    let time_offset = time.to_offset(UtcOffset::UTC);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        time_offset.year(),
        u8::from(time_offset.month()),
        time_offset.day(),
        time_offset.hour(),
        time_offset.minute(),
        time_offset.second()
    )
}
