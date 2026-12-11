use std::sync::Arc;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use crate::{
    domain::seats::{SeatPage, SeatRecord},
    error::SeatsError,
    service::holds_service::StoreError,
};

/// The largest page served, whatever the client asks ([API-37]).
pub const MAX_PAGE_SIZE: u32 = 200;

pub struct SeatsService {
    seats: Arc<dyn SeatRepository>,
    default_limit: u32,
}

impl SeatsService {
    pub fn new(seats: Arc<dyn SeatRepository>, default_limit: u32) -> SeatsService {
        SeatsService {
            seats,
            default_limit,
        }
    }

    /// One page of the seats of the event, by ascending seat id, after the seat named by `cursor`
    /// ([API-35]). The state is the stored status of the seat, which `place_hold` turns to HELD
    /// in the same transaction that saves the hold, and the expiry of the hold turns back to FREE.
    pub async fn list_seats(
        &self,
        event_id: i64,
        limit: Option<u32>,
        cursor: Option<&str>,
    ) -> Result<SeatPage, SeatsError> {
        let limit = match limit {
            Some(0) => return Err(SeatsError::BadLimit),
            Some(requested) => requested.min(MAX_PAGE_SIZE),
            None => self.default_limit.min(MAX_PAGE_SIZE),
        };
        let after = cursor.map(decode_cursor).transpose()?;

        // One row more than the page tells whether a next page exists.
        let mut items = self
            .seats
            .list_seats(event_id, after, i64::from(limit) + 1)
            .await?;
        if items.is_empty() && !self.seats.event_has_seats(event_id).await? {
            // Inventory knows an event only through its seats.
            return Err(SeatsError::UnknownEvent);
        }
        let next_cursor = if items.len() > limit as usize {
            items.truncate(limit as usize);
            items.last().map(|seat| encode_cursor(seat.id))
        } else {
            None
        };

        Ok(SeatPage {
            items,
            next_cursor,
            limit,
        })
    }
}

/// The cursor is opaque to clients ([API-36]): the id of the last seat served, encoded.
fn encode_cursor(last_seat_id: i64) -> String {
    URL_SAFE_NO_PAD.encode(format!("seat:{last_seat_id}"))
}

fn decode_cursor(cursor: &str) -> Result<i64, SeatsError> {
    let bytes = URL_SAFE_NO_PAD
        .decode(cursor)
        .map_err(|_| SeatsError::BadCursor)?;
    let text = String::from_utf8(bytes).map_err(|_| SeatsError::BadCursor)?;
    text.strip_prefix("seat:")
        .and_then(|id| id.parse::<i64>().ok())
        .ok_or(SeatsError::BadCursor)
}

#[async_trait]
pub trait SeatRepository: Send + Sync {
    /// At most `limit` seats of the event with an id greater than `after`, by ascending id.
    async fn list_seats(
        &self,
        event_id: i64,
        after: Option<i64>,
        limit: i64,
    ) -> Result<Vec<SeatRecord>, StoreError>;

    async fn event_has_seats(&self, event_id: i64) -> Result<bool, StoreError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::seats::SeatStatus;

    struct FakeSeats {
        seats: Vec<SeatRecord>,
    }

    impl FakeSeats {
        fn with(event_id: i64, count: i64) -> FakeSeats {
            let seats = (1..=count)
                .map(|id| SeatRecord {
                    id,
                    event_id,
                    label: format!("A{id}"),
                    sector: "Stalls".to_string(),
                    status: SeatStatus::Free,
                    version: 0,
                    amount: rust_decimal::Decimal::new(4510, 2),
                    currency: "EUR".to_string(),
                })
                .collect();
            FakeSeats { seats }
        }
    }

    #[async_trait]
    impl SeatRepository for FakeSeats {
        async fn list_seats(
            &self,
            event_id: i64,
            after: Option<i64>,
            limit: i64,
        ) -> Result<Vec<SeatRecord>, StoreError> {
            Ok(self
                .seats
                .iter()
                .filter(|s| s.event_id == event_id && s.id > after.unwrap_or(0))
                .take(usize::try_from(limit).unwrap_or(0))
                .cloned()
                .collect())
        }

        async fn event_has_seats(&self, event_id: i64) -> Result<bool, StoreError> {
            Ok(self.seats.iter().any(|s| s.event_id == event_id))
        }
    }

    fn service(count: i64, default_limit: u32) -> SeatsService {
        SeatsService::new(Arc::new(FakeSeats::with(7, count)), default_limit)
    }

    #[tokio::test]
    async fn pages_follow_the_cursor_until_the_last_one() {
        let service = service(5, 2);
        let mut cursor: Option<String> = None;
        let mut seen = Vec::new();
        loop {
            let page = service
                .list_seats(7, None, cursor.as_deref())
                .await
                .map_err(|e| format!("{e:?}"));
            let Ok(page) = page else {
                panic!("page failed: {page:?}");
            };
            assert_eq!(page.limit, 2);
            seen.extend(page.items.iter().map(|s| s.id));
            match page.next_cursor {
                Some(next) => cursor = Some(next),
                None => break,
            }
        }
        assert_eq!(seen, vec![1, 2, 3, 4, 5]);
    }

    #[tokio::test]
    async fn an_exact_last_page_has_no_next_cursor() {
        let page = service(4, 2).list_seats(7, Some(4), None).await;
        assert!(
            matches!(page, Ok(SeatPage { ref items, next_cursor: None, limit: 4 }) if items.len() == 4)
        );
    }

    #[tokio::test]
    async fn limit_is_clamped_to_the_maximum() {
        let page = service(250, 50).list_seats(7, Some(500), None).await;
        let Ok(page) = page else {
            panic!("page failed: {page:?}");
        };
        assert_eq!(page.limit, MAX_PAGE_SIZE);
        assert_eq!(page.items.len(), 200);
        assert!(page.next_cursor.is_some());
    }

    #[tokio::test]
    async fn zero_limit_is_refused() {
        let page = service(3, 50).list_seats(7, Some(0), None).await;
        assert_eq!(page, Err(SeatsError::BadLimit));
    }

    #[tokio::test]
    async fn an_event_without_seats_is_unknown() {
        let page = service(3, 50).list_seats(8, None, None).await;
        assert_eq!(page, Err(SeatsError::UnknownEvent));
    }

    #[tokio::test]
    async fn a_cursor_past_the_end_gives_an_empty_page() {
        let page = service(3, 50)
            .list_seats(7, None, Some(&encode_cursor(3)))
            .await;
        assert_eq!(
            page,
            Ok(SeatPage {
                items: vec![],
                next_cursor: None,
                limit: 50
            })
        );
    }

    #[tokio::test]
    async fn a_forged_cursor_is_refused() {
        let service = service(3, 50);
        for cursor in ["not base64!", "MTIz", &URL_SAFE_NO_PAD.encode("seat:x")] {
            let page = service.list_seats(7, None, Some(cursor)).await;
            assert_eq!(page, Err(SeatsError::BadCursor), "cursor {cursor}");
        }
    }
}
