use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

struct IpEntry {
    failures: Vec<Instant>,
    locked_until: Option<Instant>,
    lock_level: u32,
}

pub struct LoginRateLimiter {
    max_failures: u32,
    window: Duration,
    entries: Mutex<HashMap<String, IpEntry>>,
}

impl LoginRateLimiter {
    pub fn new(max_failures: u32, window_secs: u64) -> Self {
        Self {
            max_failures,
            window: Duration::from_secs(window_secs),
            entries: Mutex::new(HashMap::new()),
        }
    }

    /// Returns `Err(retry_after_secs)` if currently locked out.
    pub fn check(&self, ip: &str) -> Result<(), u64> {
        let now = Instant::now();
        let map = self.entries.lock().unwrap();
        if let Some(entry) = map.get(ip)
            && let Some(until) = entry.locked_until
            && until > now
        {
            return Err((until - now).as_secs().max(1));
        }
        Ok(())
    }

    pub fn record_failure(&self, ip: &str) {
        let now = Instant::now();
        let mut map = self.entries.lock().unwrap();
        let entry = map.entry(ip.to_string()).or_insert_with(|| IpEntry {
            failures: Vec::new(),
            locked_until: None,
            lock_level: 0,
        });
        entry.failures.retain(|&t| now.duration_since(t) < self.window);
        entry.failures.push(now);
        if entry.failures.len() as u32 >= self.max_failures {
            let lock_secs = (300u64 << entry.lock_level.min(4)).min(3600);
            entry.locked_until = Some(now + Duration::from_secs(lock_secs));
            entry.lock_level = entry.lock_level.saturating_add(1);
        }
    }

    pub fn record_success(&self, ip: &str) {
        self.entries.lock().unwrap().remove(ip);
    }
}

struct Bucket {
    tokens: f64,
    last_refill: Instant,
}

pub struct SessionRateLimiter {
    capacity: f64,
    refill_per_sec: f64,
    buckets: Mutex<HashMap<String, Bucket>>,
}

impl SessionRateLimiter {
    pub fn new(per_minute: u32, burst: u32) -> Self {
        Self {
            capacity: burst as f64,
            refill_per_sec: per_minute as f64 / 60.0,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    pub fn check_and_take(&self, key: &str) -> Result<(), u64> {
        let now = Instant::now();
        let mut map = self.buckets.lock().unwrap();
        let bucket = map.entry(key.to_string()).or_insert_with(|| Bucket {
            tokens: self.capacity,
            last_refill: now,
        });
        let elapsed = now.duration_since(bucket.last_refill).as_secs_f64();
        bucket.tokens = (bucket.tokens + elapsed * self.refill_per_sec).min(self.capacity);
        bucket.last_refill = now;

        if bucket.tokens >= 1.0 {
            bucket.tokens -= 1.0;
            Ok(())
        } else {
            let wait = ((1.0 - bucket.tokens) / self.refill_per_sec).ceil() as u64;
            Err(wait.max(1))
        }
    }
}
