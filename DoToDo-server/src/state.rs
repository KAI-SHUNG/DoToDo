use crate::clock::Clock;
use crate::config::Config;
use crate::events::{EventHub, TicketStore};
use crate::notify::dispatcher::Dispatcher;
use crate::scheduler::Scheduler;
use crate::security::{LoginRateLimiter, SecretBox, SessionRateLimiter};
use crate::service::{AuthService, ChannelService, ItemService, ReminderService, SettingsService};
use crate::store::SqliteStore;
use crate::store::traits::{
    ChannelRepo, IdempotencyRepo, ItemRepo, NotificationRepo, SessionRepo, SettingsRepo,
};
use std::sync::Arc;
use tokio::sync::Notify;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub clock: Arc<dyn Clock>,
    pub hub: Arc<EventHub>,
    pub tickets: Arc<TicketStore>,
    pub items: Arc<ItemService>,
    pub auth: Arc<AuthService>,
    pub channels: Arc<ChannelService>,
    pub settings: Arc<SettingsService>,
    pub reminders: Arc<ReminderService>,
    pub scheduler: Arc<Scheduler>,
}

impl AppState {
    pub fn new(
        config: Config,
        store: SqliteStore,
        clock: Arc<dyn Clock>,
        secret_box: SecretBox,
    ) -> Self {
        let store = Arc::new(store);
        Self::from_repos(
            config,
            store.clone(),
            store.clone(),
            store.clone(),
            store.clone(),
            store.clone(),
            store,
            clock,
            secret_box,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn from_repos(
        config: Config,
        item_repo: Arc<dyn ItemRepo>,
        session_repo: Arc<dyn SessionRepo>,
        channel_repo: Arc<dyn ChannelRepo>,
        notification_repo: Arc<dyn NotificationRepo>,
        settings_repo: Arc<dyn SettingsRepo>,
        idempotency_repo: Arc<dyn IdempotencyRepo>,
        clock: Arc<dyn Clock>,
        secret_box: SecretBox,
    ) -> Self {
        let hub = Arc::new(EventHub::new(256));
        let tickets = Arc::new(TicketStore::new(60));
        let scheduler_wake = Arc::new(Notify::new());

        let login_limiter = Arc::new(LoginRateLimiter::new(
            config.auth.login_max_failures,
            config.auth.login_window_secs,
        ));
        let session_limiter = Arc::new(SessionRateLimiter::new(600, 60));

        let dispatcher = Arc::new(Dispatcher::new(
            notification_repo.clone(),
            channel_repo.clone(),
            settings_repo.clone(),
            clock.clone(),
            hub.clone(),
            secret_box.clone(),
            config.notify.clone(),
        ));

        let reminders = Arc::new(ReminderService::new(
            notification_repo,
            item_repo.clone(),
            channel_repo.clone(),
            settings_repo.clone(),
            clock.clone(),
            scheduler_wake.clone(),
        ));

        let scheduler = Arc::new(Scheduler::new(
            reminders.clone(),
            clock.clone(),
            dispatcher.clone(),
            config.scheduler.clone(),
            scheduler_wake.clone(),
        ));

        let items = Arc::new(ItemService::new(
            item_repo.clone(),
            settings_repo.clone(),
            idempotency_repo,
            clock.clone(),
            hub.clone(),
            scheduler_wake.clone(),
        ));

        let auth = Arc::new(AuthService::new(
            session_repo,
            channel_repo.clone(),
            clock.clone(),
            hub.clone(),
            login_limiter,
            session_limiter,
            config.auth.clone(),
        ));

        let channels = Arc::new(ChannelService::new(
            channel_repo,
            clock.clone(),
            secret_box,
            dispatcher,
        ));

        let settings = Arc::new(SettingsService::new(
            settings_repo,
            item_repo,
            clock.clone(),
            hub.clone(),
            scheduler_wake,
        ));

        Self {
            config: Arc::new(config),
            clock,
            hub,
            tickets,
            items,
            auth,
            channels,
            settings,
            reminders,
            scheduler,
        }
    }
}
