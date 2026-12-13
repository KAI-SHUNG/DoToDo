use crate::api::extract::AuthSession;
use crate::error::AppError;
use crate::state::AppState;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use dotodo_protocol::{
    CreateTokenRequest, RenameSessionRequest, SessionId, SessionInfo, TokenInfo,
};

#[utoipa::path(
    get,
    path = "/api/v1/sessions",
    responses((status = 200, description = "List active sessions", body = [SessionInfo]))
)]
pub async fn list_sessions(
    State(state): State<AppState>,
    auth: AuthSession,
) -> Result<Json<Vec<SessionInfo>>, AppError> {
    auth.require_non_api()?;
    let list = state.auth.list_sessions(auth.0.id).await?;
    Ok(Json(list))
}

#[utoipa::path(
    patch,
    path = "/api/v1/sessions/{id}",
    request_body = RenameSessionRequest,
    responses((status = 200, description = "Renamed session", body = SessionInfo))
)]
pub async fn rename_session(
    State(state): State<AppState>,
    auth: AuthSession,
    Path(id): Path<SessionId>,
    Json(req): Json<RenameSessionRequest>,
) -> Result<Json<SessionInfo>, AppError> {
    auth.require_non_api()?;
    let updated = state.auth.rename_session(id, &req.name, auth.0.id).await?;
    Ok(Json(updated))
}

#[utoipa::path(
    delete,
    path = "/api/v1/sessions/{id}",
    responses((status = 204, description = "Session revoked"))
)]
pub async fn revoke_session(
    State(state): State<AppState>,
    auth: AuthSession,
    Path(id): Path<SessionId>,
) -> Result<StatusCode, AppError> {
    auth.require_non_api()?;
    state.auth.revoke_session(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/api/v1/tokens",
    request_body = CreateTokenRequest,
    responses((status = 201, description = "Created API token", body = TokenInfo))
)]
pub async fn create_token(
    State(state): State<AppState>,
    auth: AuthSession,
    Json(req): Json<CreateTokenRequest>,
) -> Result<(StatusCode, Json<TokenInfo>), AppError> {
    auth.require_non_api()?;
    let info = state
        .auth
        .create_api_token(&req.name, req.expires_in_days)
        .await?;
    Ok((StatusCode::CREATED, Json(info)))
}
