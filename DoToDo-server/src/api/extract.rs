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

fn is_trusted_proxy(ip: &str, trusted_proxies: &[String]) -> bool {
    let trimmed = ip.trim();
    if trimmed.is_empty() {
        return false;
    }
    if let Ok(parsed) = trimmed.parse::<std::net::IpAddr>() {
        let canonical = match parsed {
            std::net::IpAddr::V6(v6) => v6
                .to_ipv4_mapped()
                .map(std::net::IpAddr::V4)
                .unwrap_or(std::net::IpAddr::V6(v6)),
            v4 => v4,
        };
        return trusted_proxies.iter().any(|tp| {
            tp.trim()
                .parse::<std::net::IpAddr>()
                .map(|t| match t {
                    std::net::IpAddr::V6(v6) => v6
                        .to_ipv4_mapped()
                        .map(std::net::IpAddr::V4)
                        .unwrap_or(std::net::IpAddr::V6(v6)),
                    v4 => v4,
                })
                .is_ok_and(|t| t == canonical)
        });
    }
    trusted_proxies.iter().any(|tp| tp.trim() == trimmed)
}

/// Extract the real client IP for rate limiting.
/// Only trusts `X-Forwarded-For` when the direct TCP peer IP is in `trusted_proxies`,
/// and picks the rightmost non-trusted hop to prevent client-injected XFF spoofing.
pub fn extract_client_ip(
    peer_ip: Option<std::net::IpAddr>,
    headers: &HeaderMap,
    trusted_proxies: &[String],
) -> String {
    let peer = peer_ip
        .map(|ip| match ip {
            std::net::IpAddr::V6(v6) => v6
                .to_ipv4_mapped()
                .map(|v4| v4.to_string())
                .unwrap_or_else(|| v6.to_string()),
            v4 => v4.to_string(),
        })
        .unwrap_or_else(|| "127.0.0.1".to_string());

    if is_trusted_proxy(&peer, trusted_proxies)
        && let Some(xff) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok())
    {
        for hop in xff.split(',').rev().map(str::trim).filter(|s| !s.is_empty()) {
            if !is_trusted_proxy(hop, trusted_proxies) {
                return hop.to_string();
            }
        }
    }

    peer
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;
    use std::net::{IpAddr, Ipv4Addr};

    #[test]
    fn ignores_xff_from_untrusted_peer() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-for",
            HeaderValue::from_static("203.0.113.99"),
        );
        let trusted = vec!["127.0.0.1".to_string(), "::1".to_string()];
        let ip = extract_client_ip(
            Some(IpAddr::V4(Ipv4Addr::new(198, 51, 100, 10))),
            &headers,
            &trusted,
        );
        assert_eq!(ip, "198.51.100.10");
    }

    #[test]
    fn picks_rightmost_untrusted_hop_from_trusted_proxy() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-for",
            HeaderValue::from_static("1.2.3.4, 203.0.113.7, 127.0.0.1"),
        );
        let trusted = vec!["127.0.0.1".to_string(), "::1".to_string()];
        let ip = extract_client_ip(
            Some(IpAddr::V4(Ipv4Addr::LOCALHOST)),
            &headers,
            &trusted,
        );
        assert_eq!(ip, "203.0.113.7");
    }
}
