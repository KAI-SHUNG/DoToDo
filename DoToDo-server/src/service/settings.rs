use crate::clock::Clock;
use crate::domain::compute_fire_at;
use crate::error::AppError;
use crate::events::EventHub;
use crate::store::traits::{ItemRepo, SettingsRepo};
use dotodo_protocol::{
    PatchSettings, ReminderState, Settings, SseEvent, parse_hhmm,
};
use std::sync::Arc;
use tokio::sync::Notify;

pub struct SettingsService {
    settings: Arc<dyn SettingsRepo>,
    items: Arc<dyn ItemRepo>,
    clock: Arc<dyn Clock>,
    hub: Arc<EventHub>,
    scheduler_wake: Arc<Notify>,
}

impl SettingsService {
    pub fn new(
        settings: Arc<dyn SettingsRepo>,
        items: Arc<dyn ItemRepo>,
        clock: Arc<dyn Clock>,
        hub: Arc<EventHub>,
        scheduler_wake: Arc<Notify>,
    ) -> Self {
        Self {
            settings,
            items,
            clock,
            hub,
            scheduler_wake,
        }
    }

    pub async fn get_settings(&self) -> Result<Settings, AppError> {
        let now = self.clock.now();
        self.settings.get_settings(now).await
    }

    pub async fn patch_settings(&self, patch: PatchSettings) -> Result<Settings, AppError> {
        let now = self.clock.now();
        let mut current = self.settings.get_settings(now).await?;
        let mut recalc_reminders = false;

        if let Some(tz) = patch.timezone {
            if !tz.is_valid() {
                return Err(AppError::BadRequest("无效的时区名称".into()));
            }
            if tz != current.timezone {
                recalc_reminders = true;
                current.timezone = tz;
            }
        }
        if let Some(ws) = patch.week_start {
            if !(1..=7).contains(&ws) {
                return Err(AppError::BadRequest("week_start 必须在 1 到 7 之间".into()));
            }
            current.week_start = ws;
        }
        if let Some(t) = patch.all_day_reminder_time {
            if parse_hhmm(&t).is_none() {
                return Err(AppError::BadRequest(
                    "all_day_reminder_time 格式必须为 HH:MM".into(),
                ));
            }
            if t != current.all_day_reminder_time {
                recalc_reminders = true;
                current.all_day_reminder_time = t;
            }
        }
        if let Some(dr) = patch.default_reminders {
            current.default_reminders = dr;
        }
        if let Some(qh) = patch.quiet_hours {
            current.quiet_hours = qh;
        }
        if let Some(url) = patch.web_base_url {
            current.web_base_url = url;
        }
        current.updated_at = now;

        self.settings.save_settings(&current).await?;

        if recalc_reminders {
            let items = self.items.list_non_deleted_items().await?;
            let mut updates = Vec::new();
            for item in items {
                for rem in &item.reminders {
                    if rem.state != ReminderState::Pending {
                        continue;
                    }
                    if let Some(fire_at) =
                        compute_fire_at(item.schedule.as_ref(), &rem.trigger, &current)
                    {
                        let state = if fire_at <= now {
                            ReminderState::Missed
                        } else {
                            ReminderState::Pending
                        };
                        updates.push((rem.id, fire_at, state));
                    }
                }
            }
            self.items.update_reminder_fire_times(&updates).await?;
        }

        self.hub.publish_all(SseEvent::SettingsChanged {
            updated_at: current.updated_at,
        });
        self.scheduler_wake.notify_one();

        Ok(current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::MockClock;
    use crate::store::traits::{
        ItemQueryFilter, NewItemRecord, PreparedBatchOp, UpdateItemRecord,
    };
    use async_trait::async_trait;
    use dotodo_protocol::{
        CivilDate, DefaultReminders, Item, ItemId, ItemKind, ItemStatus, MoveTarget, Priority,
        QuietHours, Reminder, ReminderId, Schedule, SortKey, Timestamp, Trigger, TzName,
    };
    use std::sync::Mutex;

    struct MockSettingsRepo(Mutex<Settings>);

    #[async_trait]
    impl SettingsRepo for MockSettingsRepo {
        async fn get_settings(&self, _now: Timestamp) -> Result<Settings, AppError> {
            Ok(self.0.lock().unwrap().clone())
        }
        async fn save_settings(&self, settings: &Settings) -> Result<(), AppError> {
            *self.0.lock().unwrap() = settings.clone();
            Ok(())
        }
    }

    struct MockItemRepo {
        items: Vec<Item>,
        updated_reminders: Mutex<Vec<(ReminderId, Timestamp, ReminderState)>>,
    }

    #[async_trait]
    impl ItemRepo for MockItemRepo {
        async fn ping(&self) -> Result<(), AppError> { Ok(()) }
        async fn current_rev(&self) -> Result<u64, AppError> { Ok(1) }
        async fn get_item(&self, _id: ItemId) -> Result<Item, AppError> { unreachable!() }
        async fn query_items(&self, _f: &ItemQueryFilter) -> Result<Vec<Item>, AppError> { Ok(vec![]) }
        async fn list_non_deleted_items(&self) -> Result<Vec<Item>, AppError> {
            Ok(self.items.clone())
        }
        async fn insert_item(&self, _rec: &NewItemRecord) -> Result<Item, AppError> { unreachable!() }
        async fn update_item(&self, _id: ItemId, _u: &UpdateItemRecord, _m: Option<u32>) -> Result<Item, AppError> { unreachable!() }
        async fn soft_delete_item(&self, _id: ItemId, _m: Option<u32>, _now: Timestamp) -> Result<u64, AppError> { unreachable!() }
        async fn complete_item(&self, _id: ItemId, _now: Timestamp) -> Result<Item, AppError> { unreachable!() }
        async fn reopen_item(&self, _id: ItemId, _now: Timestamp) -> Result<Item, AppError> { unreachable!() }
        async fn restore_item(&self, _id: ItemId, _now: Timestamp) -> Result<Item, AppError> { unreachable!() }
        async fn move_item(&self, _id: ItemId, _t: MoveTarget, _now: Timestamp) -> Result<Item, AppError> { unreachable!() }
        async fn apply_batch(&self, _ops: &[PreparedBatchOp], _now: Timestamp) -> Result<(Vec<Item>, u64), AppError> { unreachable!() }
        async fn sync_changes(&self, _s: u64, _l: u32) -> Result<(Vec<Item>, u64, bool), AppError> { unreachable!() }
        async fn update_reminder_fire_times(
            &self,
            updates: &[(ReminderId, Timestamp, ReminderState)],
        ) -> Result<(), AppError> {
            self.updated_reminders.lock().unwrap().extend_from_slice(updates);
            Ok(())
        }
    }

    #[tokio::test]
    async fn patch_settings_validates_recalculates_and_publishes_event() {
        let now: Timestamp = "2026-12-12T08:00:00+08:00".parse().unwrap();
        let init = Settings {
            timezone: TzName::new("Asia/Shanghai").unwrap(),
            week_start: 1,
            all_day_reminder_time: "09:00".into(),
            default_reminders: DefaultReminders::default(),
            quiet_hours: QuietHours::default(),
            web_base_url: None,
            updated_at: now,
        };
        let rid = ReminderId::new();
        let item = Item {
            id: ItemId::new(),
            kind: ItemKind::Todo,
            title: "体检".into(),
            notes: String::new(),
            status: ItemStatus::Open,
            schedule: Some(Schedule::Date {
                date: CivilDate::new(2026, 12, 18).unwrap(),
            }),
            reminders: vec![Reminder {
                id: rid,
                trigger: Trigger::Before { minutes: 0 },
                fire_at: "2026-12-18T09:00:00+08:00".parse().unwrap(),
                state: ReminderState::Pending,
            }],
            priority: Priority::NONE,
            tags: vec![],
            sort_key: SortKey::default(),
            completed_at: None,
            deleted_at: None,
            created_at: now,
            updated_at: now,
            version: 1,
            rev: 1,
        };

        let settings_repo = Arc::new(MockSettingsRepo(Mutex::new(init)));
        let item_repo = Arc::new(MockItemRepo {
            items: vec![item],
            updated_reminders: Mutex::new(vec![]),
        });
        let clock = Arc::new(MockClock::new(now));
        let hub = Arc::new(EventHub::new(8));
        let mut rx = hub.subscribe();
        let wake = Arc::new(Notify::new());

        let svc = SettingsService::new(settings_repo, item_repo.clone(), clock, hub, wake);

        // Reject invalid week_start & invalid all_day_reminder_time
        assert!(svc.patch_settings(PatchSettings { week_start: Some(9), ..Default::default() }).await.is_err());
        assert!(svc.patch_settings(PatchSettings { all_day_reminder_time: Some("99:99".into()), ..Default::default() }).await.is_err());

        // Valid change to 10:30 recalculates reminder and emits SettingsChanged
        let updated = svc
            .patch_settings(PatchSettings {
                all_day_reminder_time: Some("10:30".into()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(updated.all_day_reminder_time, "10:30");

        let rem_updates = item_repo.updated_reminders.lock().unwrap();
        assert_eq!(rem_updates.len(), 1);
        assert_eq!(rem_updates[0].0, rid);
        assert_eq!(rem_updates[0].1, "2026-12-18T10:30:00+08:00".parse().unwrap());
        assert_eq!(rem_updates[0].2, ReminderState::Pending);

        let ev = rx.try_recv().unwrap();
        assert!(matches!(ev.event, SseEvent::SettingsChanged { .. }));
    }
}
