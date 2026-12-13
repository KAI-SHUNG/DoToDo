use crate::api::extract::AuthSession;
use crate::error::AppError;
use crate::state::AppState;
use axum::{Json, extract::State};
use dotodo_protocol::{PatchSettings, Settings};

#[utoipa::path(
    get,
    path = "/api/v1/settings",
    responses((status = 200, description = "Global settings", body = Settings))
)]
pub async fn get_settings(
    State(state): State<AppState>,
    _auth: AuthSession,
) -> Result<Json<Settings>, AppError> {
    Ok(Json(state.settings.get_settings().await?))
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
    Ok(Json(state.settings.patch_settings(patch).await?))
}
