mod config;
mod domain;
mod error;
mod repository;
mod router;
mod service;

use axum::Router;
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::{sync::Arc, time::Duration};

use config::Config;
use repository::holds_repository as store;
use repository::seats_repository::PgSeats;
use router::{AppState, create_router};
use service::holds_service::{HoldRepository, HoldsService, SystemClock};
use service::seats_service::{SeatRepository, SeatsService};

#[tokio::main]
async fn main() {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let cfg = match Config::from_env() {
        Ok(cfg) => cfg,
        Err(msg) => {
            eprintln!("configuration error: {msg}");
            std::process::exit(1);
        }
    };

    let pool = match PgPoolOptions::new()
        .max_connections(10)
        .min_connections(10)
        .acquire_timeout(Duration::from_secs(3))
        .connect(&cfg.database_url)
        .await
    {
        Ok(pool) => pool,
        Err(e) => {
            eprintln!("Cannot connect to the database: {e}");
            eprintln!("Is the database running?");
            std::process::exit(1);
        }
    };

    if let Err(e) = store::migrator().run(&pool).await {
        eprintln!("the migrations failed: {}", store::migration_failure(&e));
        std::process::exit(1);
    }
    match store::schema_version(&pool).await {
        Ok(version) => tracing::info!("migrations checked, the database is at version {version}"),
        Err(e) => tracing::warn!("cannot read the version of the database: {e}"),
    }

    let app_state = create_app_state(&cfg, pool);

    let sweeper = app_state.clone();
    tokio::spawn(async move {
        let mut every = tokio::time::interval(Duration::from_secs(5));
        loop {
            every.tick().await;
            match sweeper.holds.expire_due().await {
                Ok(0) => {}
                Ok(expired) => tracing::info!("expired {expired} holds"),
                // The database is not reachable, or it has no table holds yet: try again later.
                Err(e) => tracing::warn!("could not expire the holds: {e:?}"),
            }
        }
    });

    let app = create_router(app_state, cfg.cors_origins.clone());
    listen(app, cfg).await;
}

async fn listen(app: Router, cfg: Config) {
    let addr = std::net::SocketAddr::from(([0, 0, 0, 0], cfg.port));
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("cannot listen on {addr}: {e}");
            std::process::exit(1);
        }
    };

    tracing::info!("listening on http://{addr}");
    if let Err(e) = axum::serve(listener, app).await {
        eprintln!("the server stopped: {e}");
        std::process::exit(1);
    }
}

fn create_app_state(cfg: &Config, pool: PgPool) -> Arc<AppState> {
    let holds_repo: Arc<dyn HoldRepository> = Arc::new(store::PgHolds::new(pool.clone()));
    let seats_repo: Arc<dyn SeatRepository> = Arc::new(PgSeats::new(pool));
    let clock = Arc::new(SystemClock);
    let holds = HoldsService::new(
        holds_repo,
        clock,
        cfg.hold_ttl_seconds,
        cfg.max_holds_per_customer,
    );
    let seats = SeatsService::new(seats_repo, cfg.page_size);
    Arc::new(AppState { holds, seats })
}
