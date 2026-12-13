use dotodo_protocol::{SessionId, SseEvent};
use std::collections::HashMap;
use std::sync::Mutex;
use tokio::sync::broadcast;

#[derive(Debug, Clone)]
pub struct ServerEvent {
    /// If `Some(id)`, only deliver to SSE connections belonging to that session.
    pub target_session: Option<SessionId>,
    pub event: SseEvent,
}

pub struct EventHub {
    tx: broadcast::Sender<ServerEvent>,
    online_sessions: Mutex<HashMap<SessionId, usize>>,
}

impl EventHub {
    pub fn new(capacity: usize) -> Self {
        let (tx, _) = broadcast::channel(capacity);
        Self {
            tx,
            online_sessions: Mutex::new(HashMap::new()),
        }
    }

    pub fn publish_all(&self, event: SseEvent) {
        let _ = self.tx.send(ServerEvent {
            target_session: None,
            event,
        });
    }

    pub fn publish_to(&self, session_id: SessionId, event: SseEvent) {
        let _ = self.tx.send(ServerEvent {
            target_session: Some(session_id),
            event,
        });
    }

    pub fn subscribe(&self) -> broadcast::Receiver<ServerEvent> {
        self.tx.subscribe()
    }

    pub fn mark_connected(&self, session_id: SessionId) {
        let mut map = self.online_sessions.lock().unwrap();
        *map.entry(session_id).or_insert(0) += 1;
    }

    pub fn mark_disconnected(&self, session_id: SessionId) {
        let mut map = self.online_sessions.lock().unwrap();
        if let Some(count) = map.get_mut(&session_id) {
            if *count <= 1 {
                map.remove(&session_id);
            } else {
                *count -= 1;
            }
        }
    }

    pub fn is_session_online(&self, session_id: SessionId) -> bool {
        self.online_sessions
            .lock()
            .unwrap()
            .get(&session_id)
            .copied()
            .unwrap_or(0)
            > 0
    }
}
