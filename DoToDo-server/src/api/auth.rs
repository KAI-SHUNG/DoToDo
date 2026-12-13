use crate::api::extract::{AuthSession, extract_client_ip};
use crate::error::AppError;
use crate::security::verify_password;
use crate::state::AppState;
use axum::{Json, extract::State, http::HeaderMap};
use dotodo_protocol::{LoginRequest, LoginResponse, SessionInfo, SseEvent};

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
    if let Err(retry_after_secs) = state.login_limiter.check(&ip) {
        return Err(AppError::RateLimited { retry_after_secs });
    }

    if state.config.auth.password_hash.is_empty()
        || !verify_password(&req.password, &state.config.auth.password_hash)
    {
        state.login_limiter.record_failure(&ip);
        return Err(AppError::InvalidPassword);
    }

    state.login_limiter.record_success(&ip);

    let now = state.clock.now();
    let (token, session) = state
        .store
        .create_session(
            req.device.name.trim(),
            req.device.kind,
            req.device.platform.as_deref(),
            Some(&ip),
            state.config.auth.session_ttl_days,
            now,
        )
        .await?;

    Ok(Json(LoginResponse {
        token,
        token_type: "Bearer".to_string(),
        session,
    }))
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
) -> Result<axum::http::StatusCode, AppError> {
    let now = state.clock.now();
    state.store.revoke_session(sess.id, now).await?;
    state
        .hub
        .publish_to(sess.id, SseEvent::SessionRevoked { session_id: sess.id });
    Ok(axum::http::StatusCode::NO_CONTENT)
}
