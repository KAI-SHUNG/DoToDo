use crate::clock::Clock;
use crate::config::SchedulerConfig;
use crate::notify::dispatcher::Dispatcher;
use crate::service::ReminderService;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;

pub struct Scheduler {
    reminders: Arc<ReminderService>,
    clock: Arc<dyn Clock>,
    dispatcher: Arc<Dispatcher>,
    config: SchedulerConfig,
    wake: Arc<Notify>,
}

impl Scheduler {
    pub fn new(
        reminders: Arc<ReminderService>,
        clock: Arc<dyn Clock>,
        dispatcher: Arc<Dispatcher>,
        config: SchedulerConfig,
        wake: Arc<Notify>,
    ) -> Self {
        Self {
            reminders,
            clock,
            dispatcher,
            config,
            wake,
        }
    }

    pub fn wake_handle(&self) -> Arc<Notify> {
        self.wake.clone()
    }

    /// Execute one tick of reminder claiming and delivery dispatching.
    pub async fn tick_once(&self) -> usize {
        let claimed = match self
            .reminders
            .claim_due_reminders(self.config.missed_grace_minutes, 100)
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

            let next_rem = self
                .reminders
                .next_pending_reminder_fire_at()
                .await
                .ok()
                .flatten();
            let next_deliv = self
                .reminders
                .next_due_delivery_at()
                .await
                .ok()
                .flatten();
            let earliest = match (next_rem, next_deliv) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
            let sleep_dur = match earliest {
                Some(next) => {
                    let diff_ms =
                        (next.as_millisecond() - self.clock.now().as_millisecond()).max(0);
                    Duration::from_millis(diff_ms as u64)
                        .min(Duration::from_secs(self.config.tick_max_secs))
                }
                None => Duration::from_secs(self.config.tick_max_secs),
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
