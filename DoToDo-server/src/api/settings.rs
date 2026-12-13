use crate::api::extract::AuthSession;
use crate::error::AppError;
use crate::state::AppState;
use axum::{Json, extract::State};
use dotodo_protocol::{PatchSettings, Settings, SseEvent};

#[utoipa::path(
    get,
    path = "/api/v1/settings",
    responses((status = 200, description = "Global settings", body = Settings))
)]
pub async fn get_settings(
    State(state): State<AppState>,
    _auth: AuthSession,
) -> Result<Json<Settings>, AppError> {
    let now = state.clock.now();
    let s = state.store.get_settings(now).await?;
    Ok(Json(s))
}

#[utoipa::path(
    patch,
    path = "/api/v1/settings",
    request_body = PatchSettings,
    responses((status = 200, description = "Updated settings", body = Settings))
)]
pub async fn patch_settings(
    State(state): State<AppState>,
    auth: AuthSession,
    Json(patch): Json<PatchSettings>,
) -> Result<Json<Settings>, AppError> {
    auth.require_non_api()?;
    let now = state.clock.now();
    let s = state.store.patch_settings(patch, now).await?;
    state.hub.publish_all(SseEvent::SettingsChanged {
        updated_at: s.updated_at,
    });
    state.scheduler_wake.notify_one();
    Ok(Json(s))
}
