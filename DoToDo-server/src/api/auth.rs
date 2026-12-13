use crate::api::extract::{AuthSession, extract_client_ip};
use crate::error::AppError;
use crate::state::AppState;
use axum::{Json, extract::State, http::HeaderMap, http::StatusCode};
use dotodo_protocol::{LoginRequest, LoginResponse, SessionInfo};

#[utoipa::path(
    post,
    path = "/api/v1/auth/login",
    request_body = LoginRequest,
    responses(
        (status = 200, description = "Login succeeded", body = LoginResponse),
        (status = 401, description = "Invalid password"),
        (status = 429, description = "Rate limited")
    )
)]
pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, AppError> {
    let ip = extract_client_ip(&headers, &state.config.server.trusted_proxies);
    let resp = state.auth.login(req, &ip).await?;
    Ok(Json(resp))
}

#[utoipa::path(
    get,
    path = "/api/v1/auth/session",
    responses((status = 200, description = "Current session info", body = SessionInfo))
)]
pub async fn session(AuthSession(sess): AuthSession) -> Json<SessionInfo> {
    Json(sess.to_info(true))
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/logout",
    responses((status = 204, description = "Logged out"))
)]
pub async fn logout(
    State(state): State<AppState>,
    AuthSession(sess): AuthSession,
) -> Result<StatusCode, AppError> {
    state.auth.revoke_session(sess.id).await?;
    Ok(StatusCode::NO_CONTENT)
}
