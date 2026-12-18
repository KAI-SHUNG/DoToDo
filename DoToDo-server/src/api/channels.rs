use crate::api::extract::AuthSession;
use crate::error::AppError;
use crate::security::redact_secret;
use crate::state::AppState;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use dotodo_protocol::{
    Channel, ChannelConfig, ChannelId, ChannelTestResponse, NewChannel, PatchChannel,
};

fn redact_channel_config(cfg: ChannelConfig) -> ChannelConfig {
    match cfg {
        ChannelConfig::Bark(mut b) => {
            b.device_key = redact_secret(&b.device_key);
            if let Some(enc) = &mut b.encryption {
                enc.key = redact_secret(&enc.key);
            }
            ChannelConfig::Bark(b)
        }
        ChannelConfig::Webhook(mut w) => {
            if let Some(sec) = &mut w.secret {
                *sec = redact_secret(sec);
            }
            ChannelConfig::Webhook(w)
        }
        ChannelConfig::Desktop(d) => ChannelConfig::Desktop(d),
    }
}

fn redact_channel(mut ch: Channel) -> Channel {
    ch.config = redact_channel_config(ch.config);
    ch
}

#[utoipa::path(
    get,
    path = "/api/v1/channels",
    responses((status = 200, description = "List notification channels", body = [Channel]))
)]
pub async fn list_channels(
    State(state): State<AppState>,
    _auth: AuthSession,
) -> Result<Json<Vec<Channel>>, AppError> {
    let list = state
        .channels
        .list_channels()
        .await?
        .into_iter()
        .map(redact_channel)
        .collect();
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
    auth.require_non_api()?;
    let ch = state.channels.create_channel(input, auth.0.id).await?;
    Ok((StatusCode::CREATED, Json(redact_channel(ch))))
}

#[utoipa::path(
    patch,
    path = "/api/v1/channels/{id}",
    request_body = PatchChannel,
    responses((status = 200, description = "Updated channel", body = Channel))
)]
pub async fn patch_channel(
    State(state): State<AppState>,
    auth: AuthSession,
    Path(id): Path<ChannelId>,
    Json(patch): Json<PatchChannel>,
) -> Result<Json<Channel>, AppError> {
    auth.require_non_api()?;
    let ch = state.channels.patch_channel(id, patch).await?;
    Ok(Json(redact_channel(ch)))
}

#[utoipa::path(
    delete,
    path = "/api/v1/channels/{id}",
    responses((status = 204, description = "Deleted channel"))
)]
pub async fn delete_channel(
    State(state): State<AppState>,
    auth: AuthSession,
    Path(id): Path<ChannelId>,
) -> Result<StatusCode, AppError> {
    auth.require_non_api()?;
    state.channels.delete_channel(id).await?;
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
    auth: AuthSession,
    Path(id): Path<ChannelId>,
) -> Result<Json<ChannelTestResponse>, AppError> {
    auth.require_non_api()?;
    Ok(Json(state.channels.test_channel(id).await?))
}
