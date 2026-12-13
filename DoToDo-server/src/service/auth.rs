use crate::clock::Clock;
use crate::config::AuthConfig;
use crate::error::AppError;
use crate::events::EventHub;
use crate::security::{
    LoginRateLimiter, SessionRateLimiter, TOKEN_PREFIX_API, TOKEN_PREFIX_SESSION, generate_token,
    hash_token, verify_password,
};
use crate::store::traits::{ChannelRepo, NewSessionRecord, SessionRepo, StoredSessionRecord};
use dotodo_protocol::{
    DeviceKind, LoginRequest, LoginResponse, SessionId, SessionInfo, SessionKind, SseEvent,
    Timestamp, TokenInfo,
};
use std::sync::Arc;

pub struct AuthService {
    sessions: Arc<dyn SessionRepo>,
    channels: Arc<dyn ChannelRepo>,
    clock: Arc<dyn Clock>,
    hub: Arc<EventHub>,
    login_limiter: Arc<LoginRateLimiter>,
    session_limiter: Arc<SessionRateLimiter>,
    auth_config: AuthConfig,
}

impl AuthService {
    pub fn new(
        sessions: Arc<dyn SessionRepo>,
        channels: Arc<dyn ChannelRepo>,
        clock: Arc<dyn Clock>,
        hub: Arc<EventHub>,
        login_limiter: Arc<LoginRateLimiter>,
        session_limiter: Arc<SessionRateLimiter>,
        auth_config: AuthConfig,
    ) -> Self {
        Self {
            sessions,
            channels,
            clock,
            hub,
            login_limiter,
            session_limiter,
            auth_config,
        }
    }

    pub async fn login(&self, req: LoginRequest, ip: &str) -> Result<LoginResponse, AppError> {
        if let Err(retry_after_secs) = self.login_limiter.check(ip) {
            return Err(AppError::RateLimited { retry_after_secs });
        }

        if self.auth_config.password_hash.is_empty()
            || !verify_password(&req.password, &self.auth_config.password_hash)
        {
            self.login_limiter.record_failure(ip);
            return Err(AppError::InvalidPassword);
        }

        self.login_limiter.record_success(ip);

        let now = self.clock.now();
        let id = SessionId::new();
        let token = generate_token(TOKEN_PREFIX_SESSION, 32);
        let token_hash = hash_token(&token);
        let kind = match req.device.kind {
            DeviceKind::Web => SessionKind::Web,
            DeviceKind::Win => SessionKind::Win,
            DeviceKind::Cli => SessionKind::Cli,
        };
        let expires_at = Timestamp::from_millisecond(
            now.as_millisecond() + self.auth_config.session_ttl_days * 86_400_000,
        )
        .map_err(|e| AppError::Internal(e.to_string()))?;
        let epoch = self.sessions.password_epoch().await?;

        let session = self
            .sessions
            .insert_session(&NewSessionRecord {
                id,
                token_hash,
                kind,
                name: req.device.name.trim().to_string(),
                platform: req.device.platform,
                ip: Some(ip.to_string()),
                created_at: now,
                expires_at: Some(expires_at),
                password_epoch: epoch,
                current: true,
            })
            .await?;

        Ok(LoginResponse {
            token,
            token_type: "Bearer".to_string(),
            session,
        })
    }

    /// Authenticate a Bearer token, apply password-epoch and sliding renewal checks,
    /// and enforce per-session rate limiting.
    pub async fn authenticate_bearer_token(
        &self,
        token: &str,
    ) -> Result<StoredSessionRecord, AppError> {
        let now = self.clock.now();
        let token_hash = hash_token(token);
        let mut sess = self
            .sessions
            .find_session_by_token_hash(&token_hash)
            .await?
            .ok_or_else(|| AppError::Unauthorized("令牌无效或已过期".into()))?;

        if sess.revoked_at.is_some() {
            return Err(AppError::Unauthorized("令牌无效或已过期".into()));
        }
        if let Some(exp) = sess.expires_at
            && exp <= now
        {
            return Err(AppError::Unauthorized("令牌无效或已过期".into()));
        }

        let cur_epoch = self.sessions.password_epoch().await?;
        if sess.kind != SessionKind::Api && sess.password_epoch != cur_epoch {
            return Err(AppError::Unauthorized("令牌无效或已过期".into()));
        }

        if let Err(retry_after_secs) = self.session_limiter.check_and_take(&sess.id.to_string()) {
            return Err(AppError::RateLimited { retry_after_secs });
        }

        // Sliding renewal for non-API sessions when > 1 day since last seen
        if sess.kind != SessionKind::Api
            && now.as_millisecond() - sess.last_seen_at.as_millisecond() > 86_400_000
        {
            let new_exp = Timestamp::from_millisecond(
                now.as_millisecond() + self.auth_config.session_ttl_days * 86_400_000,
            )
            .map_err(|e| AppError::Internal(e.to_string()))?;
            self.sessions.touch_session(sess.id, now, new_exp).await?;
            sess.expires_at = Some(new_exp);
        }

        Ok(sess)
    }

    pub async fn list_sessions(&self, current_id: SessionId) -> Result<Vec<SessionInfo>, AppError> {
        self.sessions.list_sessions(current_id).await
    }

    pub async fn rename_session(
        &self,
        id: SessionId,
        name: &str,
        current_id: SessionId,
    ) -> Result<SessionInfo, AppError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(AppError::BadRequest("设备名称不能为空".into()));
        }
        self.sessions.rename_session(id, trimmed, current_id).await
    }

    pub async fn revoke_session(&self, id: SessionId) -> Result<(), AppError> {
        let now = self.clock.now();
        self.sessions.revoke_session(id, now).await?;
        self.channels
            .disable_desktop_channels_for_session(id, now)
            .await?;
        self.hub
            .publish_to(id, SseEvent::SessionRevoked { session_id: id });
        Ok(())
    }

    pub async fn create_api_token(
        &self,
        name: &str,
        expires_in_days: Option<u32>,
    ) -> Result<TokenInfo, AppError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(AppError::BadRequest("令牌名称不能为空".into()));
        }
        let now = self.clock.now();
        let id = SessionId::new();
        let token = generate_token(TOKEN_PREFIX_API, 32);
        let token_hash = hash_token(&token);
        let expires_at = expires_in_days
            .map(|d| Timestamp::from_millisecond(now.as_millisecond() + (d as i64) * 86_400_000))
            .transpose()
            .map_err(|e| AppError::Internal(e.to_string()))?;
        let epoch = self.sessions.password_epoch().await?;

        let session = self
            .sessions
            .insert_session(&NewSessionRecord {
                id,
                token_hash,
                kind: SessionKind::Api,
                name: trimmed.to_string(),
                platform: None,
                ip: None,
                created_at: now,
                expires_at,
                password_epoch: epoch,
                current: false,
            })
            .await?;

        Ok(TokenInfo { token, session })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::MockClock;
    use crate::store::traits::{NewStoredChannel, StoredChannel};
    use async_trait::async_trait;
    use dotodo_protocol::ChannelId;
    use std::sync::Mutex;

    struct MockSessionRepo {
        revoked: Mutex<Vec<SessionId>>,
    }

    #[async_trait]
    impl SessionRepo for MockSessionRepo {
        async fn insert_session(&self, _rec: &NewSessionRecord) -> Result<SessionInfo, AppError> { unreachable!() }
        async fn find_session_by_token_hash(&self, _h: &[u8]) -> Result<Option<StoredSessionRecord>, AppError> { Ok(None) }
        async fn touch_session(&self, _id: SessionId, _ls: Timestamp, _exp: Timestamp) -> Result<(), AppError> { Ok(()) }
        async fn list_sessions(&self, _cid: SessionId) -> Result<Vec<SessionInfo>, AppError> { Ok(vec![]) }
        async fn rename_session(&self, _id: SessionId, _n: &str, _cid: SessionId) -> Result<SessionInfo, AppError> { unreachable!() }
        async fn revoke_session(&self, id: SessionId, _now: Timestamp) -> Result<(), AppError> {
            self.revoked.lock().unwrap().push(id);
            Ok(())
        }
        async fn password_epoch(&self) -> Result<i64, AppError> { Ok(1) }
        async fn bump_password_epoch(&self) -> Result<i64, AppError> { Ok(2) }
    }

    struct MockChannelRepo {
        disabled_for_sessions: Mutex<Vec<SessionId>>,
    }

    #[async_trait]
    impl ChannelRepo for MockChannelRepo {
        async fn list_channels(&self) -> Result<Vec<StoredChannel>, AppError> { Ok(vec![]) }
        async fn get_channel(&self, _id: ChannelId) -> Result<StoredChannel, AppError> { unreachable!() }
        async fn find_desktop_channel_by_session(&self, _sid: SessionId) -> Result<Option<StoredChannel>, AppError> { Ok(None) }
        async fn insert_channel(&self, _rec: &NewStoredChannel) -> Result<StoredChannel, AppError> { unreachable!() }
        async fn update_channel(&self, _id: ChannelId, _n: &str, _e: bool, _c: &str, _now: Timestamp) -> Result<StoredChannel, AppError> { unreachable!() }
        async fn delete_channel(&self, _id: ChannelId) -> Result<(), AppError> { Ok(()) }
        async fn disable_desktop_channels_for_session(&self, session_id: SessionId, _now: Timestamp) -> Result<(), AppError> {
            self.disabled_for_sessions.lock().unwrap().push(session_id);
            Ok(())
        }
        async fn list_enabled_channel_ids(&self) -> Result<Vec<ChannelId>, AppError> { Ok(vec![]) }
    }

    #[tokio::test]
    async fn revoke_session_disables_desktop_channels_and_emits_sse() {
        let now: Timestamp = "2026-12-12T10:00:00+08:00".parse().unwrap();
        let sess_repo = Arc::new(MockSessionRepo { revoked: Mutex::new(vec![]) });
        let ch_repo = Arc::new(MockChannelRepo { disabled_for_sessions: Mutex::new(vec![]) });
        let hub = Arc::new(EventHub::new(8));
        let mut rx = hub.subscribe();
        let svc = AuthService::new(
            sess_repo.clone(),
            ch_repo.clone(),
            Arc::new(MockClock::new(now)),
            hub,
            Arc::new(LoginRateLimiter::new(10, 300)),
            Arc::new(SessionRateLimiter::new(600, 60)),
            AuthConfig::default(),
        );

        let sid = SessionId::new();
        svc.revoke_session(sid).await.unwrap();

        assert_eq!(*sess_repo.revoked.lock().unwrap(), vec![sid]);
        assert_eq!(*ch_repo.disabled_for_sessions.lock().unwrap(), vec![sid]);
        let ev = rx.try_recv().unwrap();
        assert_eq!(ev.target_session, Some(sid));
        assert!(matches!(ev.event, SseEvent::SessionRevoked { session_id } if session_id == sid));
    }
}
