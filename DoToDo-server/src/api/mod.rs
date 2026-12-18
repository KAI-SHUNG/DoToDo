pub mod auth;
pub mod channels;
pub mod events;
pub mod extract;
pub mod items;
pub mod notifications;
pub mod openapi;
pub mod sessions;
pub mod settings;
pub mod sync;
pub mod system;

use crate::state::AppState;
use axum::{
    Router,
    routing::{get, patch, post},
};

pub fn api_router() -> Router<AppState> {
    Router::new()
        // System
        .route("/healthz", get(system::healthz))
        .route("/readyz", get(system::readyz))
        .route("/meta", get(system::meta))
        .route("/openapi.json", get(system::openapi_json))
        // Auth
        .route("/auth/login", post(auth::login))
        .route("/auth/session", get(auth::session))
        .route("/auth/logout", post(auth::logout))
        // Sessions & API tokens
        .route("/sessions", get(sessions::list_sessions))
        .route(
            "/sessions/{id}",
            patch(sessions::rename_session).delete(sessions::revoke_session),
        )
        .route("/tokens", post(sessions::create_token))
        // Items
        .route("/items", get(items::list_items).post(items::create_item))
        .route("/items/quick", post(items::quick_create))
        .route("/items/batch", post(items::batch_items))
        .route(
            "/items/{id}",
            get(items::get_item)
                .patch(items::patch_item)
                .delete(items::delete_item),
        )
        .route("/items/{id}/complete", post(items::complete_item))
        .route("/items/{id}/reopen", post(items::reopen_item))
        .route("/items/{id}/restore", post(items::restore_item))
        .route("/items/{id}/move", post(items::move_item))
        // Sync & SSE ticket (REST)
        .route("/sync", get(sync::sync_changes))
        .route("/events/ticket", post(events::issue_ticket))
        // Notifications
        .route("/notifications", get(notifications::list_notifications))
        .route("/notifications/{id}/ack", post(notifications::ack))
        .route("/notifications/{id}/snooze", post(notifications::snooze))
        // Channels
        .route(
            "/channels",
            get(channels::list_channels).post(channels::create_channel),
        )
        .route(
            "/channels/{id}",
            patch(channels::patch_channel).delete(channels::delete_channel),
        )
        .route("/channels/{id}/test", post(channels::test_channel))
        // Settings
        .route(
            "/settings",
            get(settings::get_settings).patch(settings::patch_settings),
        )
}

/// Separate router for long-lived SSE connections so global request timeouts
/// and response compression layers do not terminate or buffer the event stream.
pub fn sse_router() -> Router<AppState> {
    Router::new().route("/events", get(events::sse_stream))
}
