use crate::api::extract::AuthSession;
use crate::error::AppError;
use crate::notify::NotifyError;
use crate::state::AppState;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use dotodo_protocol::{Channel, ChannelId, ChannelTestResponse, NewChannel, PatchChannel};

#[utoipa::path(
    get,
    path = "/api/v1/channels",
    responses((status = 200, description = "List notification channels", body = [Channel]))
)]
pub async fn list_channels(
    State(state): State<AppState>,
    _auth: AuthSession,
) -> Result<Json<Vec<Channel>>, AppError> {
    let list = state.store.list_channels(&state.secret_box, true).await?;
    Ok(Json(list))
}

#[utoipa::path(
    post,
    path = "/api/v1/channels",
    request_body = NewChannel,
    responses((status = 201, description = "Created channel", body = Channel))
)]
pub async fn create_channel(
    State(state): State<AppState>,
    auth: AuthSession,
    Json(input): Json<NewChannel>,
) -> Result<(StatusCode, Json<Channel>), AppError> {
    let now = state.clock.now();
    let ch = state
        .store
        .create_channel(input, auth.0.id, &state.secret_box, now)
        .await?;
    Ok((StatusCode::CREATED, Json(ch)))
}

#[utoipa::path(
    patch,
    path = "/api/v1/channels/{id}",
    request_body = PatchChannel,
    responses((status = 200, description = "Updated channel", body = Channel))
)]
pub async fn patch_channel(
    State(state): State<AppState>,
    _auth: AuthSession,
    Path(id): Path<ChannelId>,
    Json(patch): Json<PatchChannel>,
) -> Result<Json<Channel>, AppError> {
    let now = state.clock.now();
    let ch = state
        .store
        .patch_channel(id, patch, &state.secret_box, now)
        .await?;
    Ok(Json(ch))
}

#[utoipa::path(
    delete,
    path = "/api/v1/channels/{id}",
    responses((status = 204, description = "Deleted channel"))
)]
pub async fn delete_channel(
    State(state): State<AppState>,
    _auth: AuthSession,
    Path(id): Path<ChannelId>,
) -> Result<StatusCode, AppError> {
    state.store.delete_channel(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/api/v1/channels/{id}/test",
    responses(
        (status = 200, description = "Test notification sent", body = ChannelTestResponse),
        (status = 502, description = "Upstream failed")
    )
)]
pub async fn test_channel(
    State(state): State<AppState>,
    _auth: AuthSession,
    Path(id): Path<ChannelId>,
) -> Result<Json<ChannelTestResponse>, AppError> {
    let ch = state
        .store
        .get_channel(id, &state.secret_box, false)
        .await?;
    match state.dispatcher.send_test(ch).await {
        Ok(latency_ms) => Ok(Json(ChannelTestResponse {
            ok: true,
            latency_ms,
        })),
        Err(NotifyError::Permanent(msg) | NotifyError::Transient(msg)) => {
            Err(AppError::UpstreamFailed(msg))
        }
    }
}
