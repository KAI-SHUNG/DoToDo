use crate::api::extract::AuthSession;
use crate::error::AppError;
use crate::state::AppState;
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use dotodo_protocol::{AckRequest, Notification, NotificationId, SnoozeRequest};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct NotifListQuery {
    #[serde(default = "default_limit")]
    pub limit: u32,
}

fn default_limit() -> u32 {
    50
}

#[utoipa::path(
    get,
    path = "/api/v1/notifications",
    responses((status = 200, description = "Recent notifications", body = [Notification]))
)]
pub async fn list_notifications(
    State(state): State<AppState>,
    _auth: AuthSession,
    Query(q): Query<NotifListQuery>,
) -> Result<Json<Vec<Notification>>, AppError> {
    let list = state.reminders.list_notifications(q.limit).await?;
    Ok(Json(list))
}

#[utoipa::path(
    post,
    path = "/api/v1/notifications/{id}/ack",
    request_body = AckRequest,
    responses((status = 204, description = "Notification acknowledged"))
)]
pub async fn ack(
    State(state): State<AppState>,
    _auth: AuthSession,
    Path(id): Path<NotificationId>,
    Json(req): Json<AckRequest>,
) -> Result<StatusCode, AppError> {
    state.reminders.ack_notification(id, &req).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/api/v1/notifications/{id}/snooze",
    request_body = SnoozeRequest,
    responses((status = 204, description = "Notification snoozed"))
)]
pub async fn snooze(
    State(state): State<AppState>,
    _auth: AuthSession,
    Path(id): Path<NotificationId>,
    Json(req): Json<SnoozeRequest>,
) -> Result<StatusCode, AppError> {
    state
        .reminders
        .snooze_notification(id, req.minutes)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
