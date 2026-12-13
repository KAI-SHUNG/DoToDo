use crate::clock::Clock;
use crate::config::Config;
use crate::events::{EventHub, TicketStore};
use crate::notify::dispatcher::Dispatcher;
use crate::scheduler::Scheduler;
use crate::security::{LoginRateLimiter, SecretBox, SessionRateLimiter};
use crate::store::SqliteStore;
use std::sync::Arc;
use tokio::sync::Notify;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub store: SqliteStore,
    pub clock: Arc<dyn Clock>,
    pub hub: Arc<EventHub>,
    pub tickets: Arc<TicketStore>,
    pub secret_box: SecretBox,
    pub login_limiter: Arc<LoginRateLimiter>,
    pub session_limiter: Arc<SessionRateLimiter>,
    pub dispatcher: Arc<Dispatcher>,
    pub scheduler: Arc<Scheduler>,
    pub scheduler_wake: Arc<Notify>,
}

impl AppState {
    pub fn new(
        config: Config,
        store: SqliteStore,
        clock: Arc<dyn Clock>,
        secret_box: SecretBox,
    ) -> Self {
        let hub = Arc::new(EventHub::new(256));
        let tickets = Arc::new(TicketStore::new(60));
        let login_limiter = Arc::new(LoginRateLimiter::new(
            config.auth.login_max_failures,
            config.auth.login_window_secs,
        ));
        let session_limiter = Arc::new(SessionRateLimiter::new(600, 60));
        let dispatcher = Arc::new(Dispatcher::new(
            store.clone(),
            clock.clone(),
            hub.clone(),
            secret_box.clone(),
            config.notify.clone(),
        ));
        let scheduler = Arc::new(Scheduler::new(
            store.clone(),
            clock.clone(),
            dispatcher.clone(),
            config.scheduler.clone(),
        ));
        let scheduler_wake = scheduler.wake_handle();

        Self {
            config: Arc::new(config),
            store,
            clock,
            hub,
            tickets,
            secret_box,
            login_limiter,
            session_limiter,
            dispatcher,
            scheduler,
            scheduler_wake,
        }
    }
}
