use crate::api::extract::AuthSession;
use crate::error::AppError;
use crate::state::AppState;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use dotodo_protocol::{
    CreateTokenRequest, RenameSessionRequest, SessionId, SessionInfo, SseEvent, TokenInfo,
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
    let list = state.store.list_sessions(auth.0.id).await?;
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
    if req.name.trim().is_empty() {
        return Err(AppError::BadRequest("设备名称不能为空".into()));
    }
    let updated = state
        .store
        .rename_session(id, req.name.trim(), auth.0.id)
        .await?;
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
    let now = state.clock.now();
    state.store.revoke_session(id, now).await?;
    state
        .hub
        .publish_to(id, SseEvent::SessionRevoked { session_id: id });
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
    if req.name.trim().is_empty() {
        return Err(AppError::BadRequest("令牌名称不能为空".into()));
    }
    let now = state.clock.now();
    let (token, session) = state
        .store
        .create_api_token(req.name.trim(), req.expires_in_days, now)
        .await?;
    Ok((StatusCode::CREATED, Json(TokenInfo { token, session })))
}
