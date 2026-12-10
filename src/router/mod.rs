pub mod holds_router;
pub mod seats_router;

use std::sync::Arc;

use axum::{
    Router,
    http::{HeaderValue, Method, header},
    routing::{get, post},
};
use tower_http::cors::CorsLayer;

use crate::error;
use crate::service::holds_service::HoldsService;
use crate::service::seats_service::SeatsService;

pub struct AppState {
    pub holds: HoldsService,
    pub seats: SeatsService,
}

pub fn create_router(state: Arc<AppState>, cors_origins: Vec<HeaderValue>) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(cors_origins)
        .allow_methods([Method::GET, Method::POST])
        .allow_headers([header::CONTENT_TYPE])
        .expose_headers([header::LOCATION, header::ETAG])
        .allow_credentials(true);

    Router::new()
        .route("/api/v1/events/{id}/holds", post(holds_router::create_hold))
        // Public seat map ([ADR-0002]): no token required.
        .route("/api/v1/events/{id}/seats", get(seats_router::list_seats))
        .fallback(error::not_found_route)
        .method_not_allowed_fallback(error::wrong_method)
        .layer(cors)
        .with_state(state)
}
