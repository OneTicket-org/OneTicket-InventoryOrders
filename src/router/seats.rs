use std::sync::Arc;

use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Json, Response};
use serde::{Deserialize, Serialize};

use crate::domain::seats::{SeatPage, SeatRecord, SeatStatus};
use crate::error::{AppError, SeatsError};
use crate::router::AppState;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeatsQuery {
    limit: Option<u32>,
    cursor: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeatPageResponse {
    pub items: Vec<SeatResponse>,
    pub next_cursor: Option<String>,
    pub limit: u32,
}

/// The representation of a seat.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeatResponse {
    pub id: i64,
    pub event_id: i64,
    pub label: String,
    pub sector: String,
    pub state: SeatStatus,
    pub price: Money,
    /// The row version as a strong ETag ([API-29]).
    pub etag: String,
}

/// Money is a string amount with its ISO 4217 currency ([BIZ-24]).
#[derive(Serialize)]
pub struct Money {
    pub amount: String,
    pub currency: String,
}

pub async fn list_seats(
    State(app): State<Arc<AppState>>,
    id: Result<Path<i64>, PathRejection>,
    query: Result<Query<SeatsQuery>, QueryRejection>,
) -> Result<Response, AppError> {
    let Path(id) = id?;
    let Query(query) = query?;

    match app
        .seats
        .list_seats(id, query.limit, query.cursor.as_deref())
        .await
    {
        // [API-31] the seat map is not cacheable.
        Ok(page) => Ok((
            [(header::CACHE_CONTROL, "no-store")],
            Json(SeatPageResponse::from(page)),
        )
            .into_response()),
        Err(SeatsError::UnknownEvent) => Err(AppError::EventNotFound(id)),
        Err(SeatsError::BadLimit) => {
            Err(AppError::Malformed("limit must be at least 1".to_string()))
        }
        Err(SeatsError::BadCursor) => Err(AppError::Malformed(
            "cursor was not issued by this service".to_string(),
        )),
        Err(SeatsError::Store(e)) => Err(AppError::from(e)),
    }
}

impl From<SeatPage> for SeatPageResponse {
    fn from(page: SeatPage) -> SeatPageResponse {
        SeatPageResponse {
            items: page.items.into_iter().map(SeatResponse::from).collect(),
            next_cursor: page.next_cursor,
            limit: page.limit,
        }
    }
}

impl From<SeatRecord> for SeatResponse {
    fn from(s: SeatRecord) -> SeatResponse {
        SeatResponse {
            id: s.id,
            event_id: s.event_id,
            label: s.label,
            sector: s.sector,
            state: s.status,
            price: Money {
                // Two fraction digits, whatever the scale of the value ([BIZ-23]).
                amount: format!("{:.2}", s.amount),
                currency: s.currency,
            },
            etag: format!("\"v{}\"", s.version),
        }
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use axum::body::{Body, to_bytes};
    use axum::http::{HeaderValue, Request, StatusCode};
    use chrono::{DateTime, Utc};
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::*;
    use crate::domain::holds::HoldRecord;
    use crate::router::create_router;
    use crate::service::holds::{Clock, HoldRepository, HoldTransaction, HoldsService, StoreError};
    use crate::service::seats::{SeatRepository, SeatsService};

    struct NoHolds;

    #[async_trait]
    impl HoldRepository for NoHolds {
        async fn begin(&self) -> Result<Box<dyn HoldTransaction>, StoreError> {
            Err(StoreError::Failed("not used".to_string()))
        }
        async fn list_active_holds(&self) -> Result<Vec<HoldRecord>, StoreError> {
            Ok(vec![])
        }
    }

    struct FixedClock;

    impl Clock for FixedClock {
        fn now(&self) -> DateTime<Utc> {
            DateTime::<Utc>::UNIX_EPOCH
        }
    }

    struct OneHeldSeat;

    #[async_trait]
    impl SeatRepository for OneHeldSeat {
        async fn list_seats(
            &self,
            event_id: i64,
            after: Option<i64>,
            _limit: i64,
        ) -> Result<Vec<SeatRecord>, StoreError> {
            if event_id != 413 || after.is_some() {
                return Ok(vec![]);
            }
            Ok(vec![SeatRecord {
                id: 9002,
                event_id: 413,
                label: "A14".to_string(),
                sector: "Stalls".to_string(),
                status: SeatStatus::Held,
                version: 7,
                amount: rust_decimal::Decimal::new(4510, 2),
                currency: "EUR".to_string(),
            }])
        }

        async fn event_has_seats(&self, event_id: i64) -> Result<bool, StoreError> {
            Ok(event_id == 413)
        }
    }

    async fn get(uri: &str) -> (StatusCode, Option<HeaderValue>, Value) {
        let state = Arc::new(AppState {
            holds: HoldsService::new(Arc::new(NoHolds), Arc::new(FixedClock), 120, 4),
            seats: SeatsService::new(Arc::new(OneHeldSeat), 50),
        });
        let app = create_router(
            state,
            vec![HeaderValue::from_static("http://localhost:5173")],
        );
        let request = Request::get(uri).body(Body::empty());
        let Ok(request) = request else {
            panic!("bad request {uri}");
        };
        let Ok(response) = app.oneshot(request).await;
        let status = response.status();
        let cache = response.headers().get(header::CACHE_CONTROL).cloned();
        let bytes = to_bytes(response.into_body(), usize::MAX).await;
        let Ok(bytes) = bytes else {
            panic!("unreadable body");
        };
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, cache, body)
    }

    #[tokio::test]
    async fn lists_the_seats_as_the_contract_shows() {
        let (status, cache, body) = get("/api/v1/events/413/seats?limit=2").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(cache, Some(HeaderValue::from_static("no-store")));
        assert_eq!(
            body,
            json!({
                "items": [{
                    "id": 9002,
                    "eventId": 413,
                    "label": "A14",
                    "sector": "Stalls",
                    "state": "HELD",
                    "price": {"amount": "45.10", "currency": "EUR"},
                    "etag": "\"v7\"",
                }],
                "nextCursor": null,
                "limit": 2,
            })
        );
    }

    #[tokio::test]
    async fn an_event_without_seats_is_not_found() {
        let (status, _, body) = get("/api/v1/events/1/seats").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["code"], "EVENT_NOT_FOUND");
    }

    #[tokio::test]
    async fn bad_query_values_are_malformed() {
        for uri in [
            "/api/v1/events/413/seats?limit=0",
            "/api/v1/events/413/seats?limit=x",
            "/api/v1/events/413/seats?cursor=zz",
            "/api/v1/events/413/seats?sort=id",
            "/api/v1/events/x/seats",
        ] {
            let (status, _, _) = get(uri).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}");
        }
    }
}
