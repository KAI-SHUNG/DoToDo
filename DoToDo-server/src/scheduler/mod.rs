use crate::clock::Clock;
use crate::config::SchedulerConfig;
use crate::notify::dispatcher::Dispatcher;
use crate::store::SqliteStore;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;

pub struct Scheduler {
    store: SqliteStore,
    clock: Arc<dyn Clock>,
    dispatcher: Arc<Dispatcher>,
    config: SchedulerConfig,
    wake: Arc<Notify>,
}

impl Scheduler {
    pub fn new(
        store: SqliteStore,
        clock: Arc<dyn Clock>,
        dispatcher: Arc<Dispatcher>,
        config: SchedulerConfig,
    ) -> Self {
        Self {
            store,
            clock,
            dispatcher,
            config,
            wake: Arc::new(Notify::new()),
        }
    }

    pub fn wake_handle(&self) -> Arc<Notify> {
        self.wake.clone()
    }

    /// Execute one tick of reminder claiming and delivery dispatching.
    pub async fn tick_once(&self) -> usize {
        let now = self.clock.now();
        let settings = match self.store.get_settings(now).await {
            Ok(s) => s,
            Err(e) => {
                tracing::error!(error = %e, "scheduler failed to load settings");
                return 0;
            }
        };

        let claimed = match self
            .store
            .claim_due_reminders(now, self.config.missed_grace_minutes, &settings, 100)
            .await
        {
            Ok(ids) => ids.len(),
            Err(e) => {
                tracing::error!(error = %e, "scheduler failed to claim due reminders");
                0
            }
        };

        self.dispatcher.process_due_once().await;
        claimed
    }

    /// Run the event-driven scheduler loop until `shutdown` resolves.
    pub async fn run(self: Arc<Self>, mut shutdown: tokio::sync::watch::Receiver<bool>) {
        loop {
            if *shutdown.borrow() {
                break;
            }

            self.tick_once().await;

            let sleep_dur = match self.store.next_pending_reminder_fire_at().await {
                Ok(Some(next)) => {
                    let diff_ms = (next.as_millisecond() - self.clock.now().as_millisecond()).max(0);
                    Duration::from_millis(diff_ms as u64)
                        .min(Duration::from_secs(self.config.tick_max_secs))
                }
                _ => Duration::from_secs(self.config.tick_max_secs),
            };

            tokio::select! {
                _ = tokio::time::sleep(sleep_dur) => {}
                _ = self.wake.notified() => {}
                _ = shutdown.changed() => {
                    if *shutdown.borrow() {
                        break;
                    }
                }
            }
        }
    }
}
