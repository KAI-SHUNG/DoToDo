use dotodo_protocol::Timestamp;
use std::sync::{Arc, RwLock};

pub trait Clock: Send + Sync {
    fn now(&self) -> Timestamp;
}

#[derive(Debug, Default, Clone)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        Timestamp::now()
    }
}

#[derive(Debug, Clone)]
pub struct MockClock {
    inner: Arc<RwLock<Timestamp>>,
}

impl MockClock {
    pub fn new(ts: Timestamp) -> Self {
        Self {
            inner: Arc::new(RwLock::new(ts)),
        }
    }

    pub fn set(&self, ts: Timestamp) {
        *self.inner.write().unwrap() = ts;
    }

    pub fn advance_secs(&self, secs: i64) {
        let mut guard = self.inner.write().unwrap();
        let next_ms = guard.as_millisecond() + secs * 1000;
        *guard = Timestamp::from_millisecond(next_ms).unwrap_or(*guard);
    }
}

impl Clock for MockClock {
    fn now(&self) -> Timestamp {
        *self.inner.read().unwrap()
    }
}
