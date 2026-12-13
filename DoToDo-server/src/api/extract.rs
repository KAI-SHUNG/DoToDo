use crate::error::AppError;
use crate::state::AppState;
use crate::store::traits::StoredSessionRecord;
use axum::{
    extract::FromRequestParts,
    http::{HeaderMap, header, request::Parts},
};
use dotodo_protocol::SessionKind;

#[derive(Debug, Clone)]
pub struct AuthSession(pub StoredSessionRecord);

impl AuthSession {
    pub fn require_non_api(&self) -> Result<(), AppError> {
        if self.0.kind == SessionKind::Api {
            return Err(AppError::Forbidden("API 令牌无权执行此操作".into()));
        }
        Ok(())
    }
}

pub async fn authenticate_bearer_token(
    state: &AppState,
    token: &str,
) -> Result<StoredSessionRecord, AppError> {
    state.auth.authenticate_bearer_token(token).await
}

impl FromRequestParts<AppState> for AuthSession {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let auth_header = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| AppError::Unauthorized("缺少 Authorization 头".into()))?;

        let token = auth_header
            .strip_prefix("Bearer ")
            .ok_or_else(|| AppError::Unauthorized("Authorization 格式必须为 Bearer <token>".into()))?;

        let sess = authenticate_bearer_token(state, token).await?;
        Ok(AuthSession(sess))
    }
}

pub fn parse_if_match(headers: &HeaderMap) -> Result<Option<u32>, AppError> {
    let Some(val) = headers.get(header::IF_MATCH) else {
        return Ok(None);
    };
    let s = val
        .to_str()
        .map_err(|_| AppError::BadRequest("无效的 If-Match 头".into()))?
        .trim()
        .trim_matches('"');
    let v: u32 = s
        .parse()
        .map_err(|_| AppError::BadRequest("If-Match 必须为整数版本号".into()))?;
    Ok(Some(v))
}

pub fn parse_idempotency_key(headers: &HeaderMap) -> Option<String> {
    headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s.len() <= 128)
}

pub fn extract_client_ip(headers: &HeaderMap, trusted_proxies: &[String]) -> String {
    if !trusted_proxies.is_empty()
        && let Some(xff) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok())
        && let Some(first) = xff.split(',').next().map(str::trim).filter(|s| !s.is_empty())
    {
        return first.to_string();
    }
    "127.0.0.1".to_string()
}
