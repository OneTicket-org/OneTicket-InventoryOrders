# OneTicket-InventoryOrders

Inventory & Orders service of the OneTicket platform: manages the ticket catalogue, inventory holds, and orders.

Full project documentation (architecture, other services, conventions) lives in the main repository:
https://github.com/OneTicket-org/OneTicket-Main

## Layout

- `src/` — Rust service (axum + sqlx/Postgres)
- `migrations/` — SQL schema migrations (catalogue, holds/orders)
- `docs/inventory_orders_api.yaml` — OpenAPI spec of this service

## Conventions

- Enable hooks after cloning: `git config core.hooksPath .githooks` (runs `cargo fmt` on commit).
- `clippy::unwrap_used` is denied; handle errors explicitly.
