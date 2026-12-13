use crate::security::{TOKEN_PREFIX_TICKET, generate_token};
use dotodo_protocol::SessionId;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

struct TicketEntry {
    session_id: SessionId,
    expires_at: Instant,
}

pub struct TicketStore {
    ttl: Duration,
    entries: Mutex<HashMap<String, TicketEntry>>,
}

impl TicketStore {
    pub fn new(ttl_secs: u64) -> Self {
        Self {
            ttl: Duration::from_secs(ttl_secs),
            entries: Mutex::new(HashMap::new()),
        }
    }

    pub fn issue(&self, session_id: SessionId) -> (String, u64) {
        let now = Instant::now();
        let ticket = generate_token(TOKEN_PREFIX_TICKET, 24);
        let mut map = self.entries.lock().unwrap();
        map.retain(|_, v| v.expires_at > now);
        map.insert(
            ticket.clone(),
            TicketEntry {
                session_id,
                expires_at: now + self.ttl,
            },
        );
        (ticket, self.ttl.as_secs())
    }

    /// Consume a ticket once; returns `None` if invalid, expired, or already used.
    pub fn consume(&self, ticket: &str) -> Option<SessionId> {
        let now = Instant::now();
        let mut map = self.entries.lock().unwrap();
        let entry = map.remove(ticket)?;
        if entry.expires_at > now {
            Some(entry.session_id)
        } else {
            None
        }
    }
}
