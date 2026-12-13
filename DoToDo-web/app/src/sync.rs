use crate::services::{SettingsService, SyncError, SyncGateway};
use crate::store::AppStore;
use dotodo_ui::ConnState;
use leptos::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

struct ActiveSse {
    es: web_sys::EventSource,
    _on_changed: Closure<dyn FnMut(web_sys::MessageEvent)>,
    _on_settings_changed: Closure<dyn FnMut(web_sys::MessageEvent)>,
    _on_session_revoked: Closure<dyn FnMut(web_sys::MessageEvent)>,
    _on_error: Closure<dyn FnMut(web_sys::Event)>,
}

impl Drop for ActiveSse {
    fn drop(&mut self) {
        self.es.close();
    }
}

/// Manages incremental sync and SSE lifecycle (connection ownership, listener cleanup,
/// exponential backoff reconnection with fresh tickets, and logout teardown).
#[derive(Clone)]
pub struct SyncController {
    active: Rc<RefCell<Option<ActiveSse>>>,
    generation: Rc<Cell<u64>>,
}

impl SyncController {
    pub fn new() -> Self {
        Self {
            active: Rc::new(RefCell::new(None)),
            generation: Rc::new(Cell::new(0)),
        }
    }

    /// Close any open SSE connection, drop all JS closures, and cancel pending reconnect timers.
    pub fn disconnect(&self) {
        self.generation
            .set(self.generation.get().wrapping_add(1));
        self.active.borrow_mut().take();
    }

    /// Perform incremental sync against `GET /sync?since=...`, falling back to full resync on 410.
    pub async fn run_sync(
        gateway: &dyn SyncGateway,
        store: AppStore,
    ) -> Result<(), SyncError> {
        store.conn.set(ConnState::Syncing);
        let since = store.rev.get_untracked();
        match gateway.sync(since, Some(500)).await {
            Ok(resp) => {
                store.apply_changes(resp.changes, resp.next_rev);
                let tz = store.tz.get_untracked();
                store.today.set(resp.server_time.to_civil_date(&tz));
                store.conn.set(ConnState::Connected);
                Ok(())
            }
            Err(SyncError::ResyncRequired) => {
                store.clear_all();
                let resp = gateway.sync(0, Some(500)).await?;
                store.apply_changes(resp.changes, resp.next_rev);
                let tz = store.tz.get_untracked();
                store.today.set(resp.server_time.to_civil_date(&tz));
                store.conn.set(ConnState::Connected);
                Ok(())
            }
            Err(err) => {
                store.conn.set(ConnState::Offline);
                Err(err)
            }
        }
    }

    /// Open a managed SSE connection (replacing any previous one) with automatic reconnect.
    pub fn connect(
        &self,
        gateway: Arc<dyn SyncGateway>,
        settings: SettingsService,
        store: AppStore,
        on_session_revoked: Callback<()>,
    ) {
        self.disconnect();
        let epoch = self.generation.get();
        let ctrl = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            ctrl.connect_attempt(epoch, 0, gateway, settings, store, on_session_revoked)
                .await;
        });
    }

    async fn connect_attempt(
        self,
        epoch: u64,
        attempt: u32,
        gateway: Arc<dyn SyncGateway>,
        settings: SettingsService,
        store: AppStore,
        on_session_revoked: Callback<()>,
    ) {
        if self.generation.get() != epoch {
            return;
        }

        let ticket = match gateway.events_ticket().await {
            Ok(t) => t,
            Err(dotodo_ui::UiError::Unauthorized) => {
                on_session_revoked.run(());
                return;
            }
            Err(_) => {
                store.conn.set(ConnState::Offline);
                self.schedule_reconnect(epoch, attempt + 1, gateway, settings, store, on_session_revoked);
                return;
            }
        };

        if self.generation.get() != epoch {
            return;
        }

        let url = gateway.events_url(&ticket.ticket);
        let Ok(es) = web_sys::EventSource::new(&url) else {
            store.conn.set(ConnState::Offline);
            self.schedule_reconnect(epoch, attempt + 1, gateway, settings, store, on_session_revoked);
            return;
        };

        let gw_changed = gateway.clone();
        let on_changed = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |_ev| {
            let gw = gw_changed.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let _ = SyncController::run_sync(gw.as_ref(), store).await;
            });
        });

        let settings_svc = settings.clone();
        let on_settings_changed = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |_ev| {
            let svc = settings_svc.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let _ = svc.refresh().await;
            });
        });

        let on_session_revoked_cb = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |_ev| {
            on_session_revoked.run(());
        });

        let ctrl_err = self.clone();
        let gw_err = gateway.clone();
        let settings_err = settings.clone();
        let on_error = Closure::<dyn FnMut(web_sys::Event)>::new(move |_ev| {
            if ctrl_err.generation.get() != epoch {
                return;
            }
            // Drop broken EventSource (closing it) and reconnect with a fresh one-time ticket
            ctrl_err.active.borrow_mut().take();
            store.conn.set(ConnState::Offline);
            ctrl_err.schedule_reconnect(
                epoch,
                attempt + 1,
                gw_err.clone(),
                settings_err.clone(),
                store,
                on_session_revoked,
            );
        });

        let _ = es.add_event_listener_with_callback("changed", on_changed.as_ref().unchecked_ref());
        let _ = es.add_event_listener_with_callback(
            "settings_changed",
            on_settings_changed.as_ref().unchecked_ref(),
        );
        let _ = es.add_event_listener_with_callback(
            "session_revoked",
            on_session_revoked_cb.as_ref().unchecked_ref(),
        );
        let _ = es.add_event_listener_with_callback("error", on_error.as_ref().unchecked_ref());

        *self.active.borrow_mut() = Some(ActiveSse {
            es,
            _on_changed: on_changed,
            _on_settings_changed: on_settings_changed,
            _on_session_revoked: on_session_revoked_cb,
            _on_error: on_error,
        });
    }

    fn schedule_reconnect(
        &self,
        epoch: u64,
        next_attempt: u32,
        gateway: Arc<dyn SyncGateway>,
        settings: SettingsService,
        store: AppStore,
        on_session_revoked: Callback<()>,
    ) {
        let delay_secs = (2u64.saturating_pow(next_attempt.min(5))).min(30);
        let ctrl = self.clone();
        set_timeout(
            move || {
                if ctrl.generation.get() != epoch {
                    return;
                }
                let ctrl2 = ctrl.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let _ = SyncController::run_sync(gateway.as_ref(), store).await;
                    ctrl2
                        .connect_attempt(epoch, next_attempt, gateway, settings, store, on_session_revoked)
                        .await;
                });
            },
            Duration::from_secs(delay_secs),
        );
    }
}
