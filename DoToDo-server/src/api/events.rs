use crate::api::extract::{AuthSession, authenticate_bearer_token};
use crate::error::AppError;
use crate::state::AppState;
use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, header},
    response::sse::{Event, KeepAlive, Sse},
};
use dotodo_protocol::{SessionId, SseEvent, SseTicketResponse};
use futures::stream::{Stream, StreamExt};
use serde::Deserialize;
use std::convert::Infallible;
use std::time::Duration;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::wrappers::errors::BroadcastStreamRecvError;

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

fn to_sse_event(ev: &SseEvent) -> Option<Event> {
    let payload = ev.payload_json().ok()?;
    let mut sse = Event::default().event(ev.event_name()).data(payload);
    if let SseEvent::Changed { rev, .. } = ev {
        sse = sse.id(rev.to_string());
    }
    Some(sse)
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
    } else if let Some(token) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
    {
        authenticate_bearer_token(&state, token).await?.id
    } else {
        return Err(AppError::Unauthorized("缺少鉴权凭据或 SSE 票据".into()));
    };

    let rev = state.items.current_rev().await.unwrap_or(0);
    let server_time = state.clock.now();
    state.hub.mark_connected(session_id);
    let guard = PresenceGuard {
        hub: state.hub.clone(),
        session_id,
    };

    let hello = SseEvent::Hello {
        session_id,
        rev,
        server_time,
    };
    let hello_event = to_sse_event(&hello)
        .ok_or_else(|| AppError::Internal("failed to serialize hello event".into()))?;

    let rx = state.hub.subscribe();
    // Flush any queued offline desktop notifications immediately now that this session is subscribed.
    state.reminders.on_session_connected(session_id).await;

    let items = state.items.clone();
    let live_stream = futures::StreamExt::filter_map(BroadcastStream::new(rx), move |msg| {
        let items = items.clone();
        let guard_ref = &guard;
        let _keep_alive = guard_ref.session_id;
        async move {
            match msg {
                Ok(srv_ev) => {
                    if let Some(target) = srv_ev.target_session
                        && target != session_id
                    {
                        return None;
                    }
                    to_sse_event(&srv_ev.event).map(Ok::<_, Infallible>)
                }
                Err(BroadcastStreamRecvError::Lagged(_)) => {
                    let latest = items.current_rev().await.unwrap_or(0);
                    let catchup = SseEvent::Changed {
                        rev: latest,
                        item_ids: vec![],
                        origin_session: None,
                    };
                    to_sse_event(&catchup).map(Ok::<_, Infallible>)
                }
            }
        }
    });

    let stream = futures::stream::once(async move { Ok::<_, Infallible>(hello_event) })
        .chain(live_stream);

    Ok(Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(25))
            .text("ping"),
    ))
}
