use crate::api::extract::AuthSession;
use crate::error::AppError;
use crate::state::AppState;
use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, header},
    response::sse::{Event, KeepAlive, Sse},
};
use dotodo_protocol::{SessionId, SseEvent, SseTicketResponse};
use futures::stream::Stream;
use serde::Deserialize;
use std::convert::Infallible;
use std::time::Duration;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::BroadcastStream;

#[utoipa::path(
    post,
    path = "/api/v1/events/ticket",
    responses((status = 200, description = "One-time SSE ticket", body = SseTicketResponse))
)]
pub async fn issue_ticket(
    State(state): State<AppState>,
    auth: AuthSession,
) -> Json<SseTicketResponse> {
    let (ticket, expires_in) = state.tickets.issue(auth.0.id);
    Json(SseTicketResponse { ticket, expires_in })
}

#[derive(Debug, Deserialize)]
pub struct EventsQuery {
    pub ticket: Option<String>,
}

struct PresenceGuard {
    hub: std::sync::Arc<crate::events::EventHub>,
    session_id: SessionId,
}

impl Drop for PresenceGuard {
    fn drop(&mut self) {
        self.hub.mark_disconnected(self.session_id);
    }
}

pub async fn sse_stream(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<EventsQuery>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, AppError> {
    let session_id = if let Some(ticket) = q.ticket {
        state
            .tickets
            .consume(&ticket)
            .ok_or_else(|| AppError::Unauthorized("SSE 票据无效或已过期".into()))?
    } else if let Some(auth_val) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
    {
        let now = state.clock.now();
        let sess = state
            .store
            .find_valid_session_by_token(auth_val, now, state.config.auth.session_ttl_days)
            .await?
            .ok_or_else(|| AppError::Unauthorized("令牌无效或已过期".into()))?;
        sess.id
    } else {
        return Err(AppError::Unauthorized("缺少鉴权凭据或 SSE 票据".into()));
    };

    let rev = state.store.current_rev().await.unwrap_or(0);
    let server_time = state.clock.now();
    state.hub.mark_connected(session_id);
    let guard = PresenceGuard {
        hub: state.hub.clone(),
        session_id,
    };

    let hello_json = serde_json::json!({
        "session_id": session_id,
        "rev": rev,
        "server_time": server_time,
    })
    .to_string();
    let hello_event = Event::default().event("hello").data(hello_json);

    let rx = state.hub.subscribe();
    let live_stream = BroadcastStream::new(rx).filter_map(move |msg| {
        let _keep_alive = &guard;
        let Ok(srv_ev) = msg else {
            return None;
        };
        if let Some(target) = srv_ev.target_session
            && target != session_id
        {
            return None;
        }
        let (event_name, data) = match &srv_ev.event {
            SseEvent::Hello { .. } => ("hello", serde_json::to_string(&srv_ev.event).ok()?),
            SseEvent::Changed { rev, item_ids, origin_session } => (
                "changed",
                serde_json::json!({
                    "rev": rev,
                    "item_ids": item_ids,
                    "origin_session": origin_session,
                })
                .to_string(),
            ),
            SseEvent::Notification {
                id,
                item_id,
                title,
                body,
                fire_at,
                level,
                actions,
            } => (
                "notification",
                serde_json::json!({
                    "id": id,
                    "item_id": item_id,
                    "title": title,
                    "body": body,
                    "fire_at": fire_at,
                    "level": level,
                    "actions": actions,
                })
                .to_string(),
            ),
            SseEvent::SettingsChanged { updated_at } => (
                "settings_changed",
                serde_json::json!({ "updated_at": updated_at }).to_string(),
            ),
            SseEvent::SessionRevoked { session_id } => (
                "session_revoked",
                serde_json::json!({ "session_id": session_id }).to_string(),
            ),
        };
        Some(Ok::<_, Infallible>(Event::default().event(event_name).data(data)))
    });

    let stream = futures::stream::once(async move { Ok::<_, Infallible>(hello_event) })
        .chain(live_stream);

    Ok(Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(25))
            .text("ping"),
    ))
}
