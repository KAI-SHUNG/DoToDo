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

const SYNC_PAGE_LIMIT: u32 = 500;
const SYNC_MAX_PAGES: usize = 50;

struct ActiveSse {
    es: web_sys::EventSource,
    _on_open: Closure<dyn FnMut(web_sys::Event)>,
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

struct LifecycleGuards {
    window: web_sys::Window,
    document: Option<web_sys::Document>,
    on_visibility: Option<Closure<dyn FnMut(web_sys::Event)>>,
    on_pageshow: Closure<dyn FnMut(web_sys::Event)>,
    on_online: Closure<dyn FnMut(web_sys::Event)>,
}

impl Drop for LifecycleGuards {
    fn drop(&mut self) {
        if let (Some(doc), Some(cb)) = (&self.document, &self.on_visibility) {
            let _ = doc.remove_event_listener_with_callback(
                "visibilitychange",
                cb.as_ref().unchecked_ref(),
            );
        }
        let _ = self.window.remove_event_listener_with_callback(
            "pageshow",
            self.on_pageshow.as_ref().unchecked_ref(),
        );
        let _ = self.window.remove_event_listener_with_callback(
            "online",
            self.on_online.as_ref().unchecked_ref(),
        );
    }
}

/// Manages incremental sync and SSE lifecycle (connection ownership, listener cleanup,
/// single-flight sync coalescing, browser wake-up hooks, exponential backoff reconnection
/// with fresh tickets, and logout teardown).
#[derive(Clone)]
pub struct SyncController {
    active: Rc<RefCell<Option<ActiveSse>>>,
    lifecycle: Rc<RefCell<Option<LifecycleGuards>>>,
    generation: Rc<Cell<u64>>,
    backoff_attempt: Rc<Cell<u32>>,
    sync_in_flight: Rc<Cell<bool>>,
    sync_pending: Rc<Cell<bool>>,
}

impl SyncController {
    pub fn new() -> Self {
        Self {
            active: Rc::new(RefCell::new(None)),
            lifecycle: Rc::new(RefCell::new(None)),
            generation: Rc::new(Cell::new(0)),
            backoff_attempt: Rc::new(Cell::new(0)),
            sync_in_flight: Rc::new(Cell::new(false)),
            sync_pending: Rc::new(Cell::new(false)),
        }
    }

    /// Close any open SSE connection, detach browser lifecycle listeners, drop all JS closures,
    /// and cancel pending reconnect timers.
    pub fn disconnect(&self) {
        self.generation
            .set(self.generation.get().wrapping_add(1));
        self.backoff_attempt.set(0);
        self.sync_pending.set(false);
        self.active.borrow_mut().take();
        self.lifecycle.borrow_mut().take();
    }

    /// Perform paginated incremental sync against `GET /sync?since=...`,
    /// falling back to a full resync on 410 `resync_required`.
    pub async fn run_sync(
        gateway: &dyn SyncGateway,
        store: AppStore,
    ) -> Result<(), SyncError> {
        store.conn.set(ConnState::Syncing);
        let mut since = store.rev.get_untracked();
        let mut did_full_reset = false;

        for _ in 0..SYNC_MAX_PAGES {
            match gateway.sync(since, Some(SYNC_PAGE_LIMIT)).await {
                Ok(resp) => {
                    let next_rev = resp.next_rev;
                    let has_more = resp.has_more;
                    store.apply_changes(resp.changes, next_rev);
                    let tz = store.tz.get_untracked();
                    store.today.set(resp.server_time.to_civil_date(&tz));
                    if !has_more || next_rev <= since {
                        store.conn.set(ConnState::Connected);
                        return Ok(());
                    }
                    since = next_rev;
                }
                Err(SyncError::ResyncRequired) if !did_full_reset => {
                    did_full_reset = true;
                    store.clear_all();
                    since = 0;
                }
                Err(err) => {
                    store.conn.set(ConnState::Offline);
                    return Err(err);
                }
            }
        }

        store.conn.set(ConnState::Connected);
        Ok(())
    }

    /// Trigger a coalesced single-flight incremental sync; invokes `on_session_revoked` on 401.
    pub fn trigger_sync(
        &self,
        epoch: u64,
        gateway: Arc<dyn SyncGateway>,
        store: AppStore,
        on_session_revoked: Callback<()>,
    ) {
        if self.generation.get() != epoch {
            return;
        }
        if self.sync_in_flight.get() {
            self.sync_pending.set(true);
            return;
        }

        let ctrl = self.clone();
        self.sync_in_flight.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            loop {
                ctrl.sync_pending.set(false);
                if ctrl.generation.get() != epoch {
                    break;
                }
                if let Err(SyncError::Unauthorized) =
                    SyncController::run_sync(gateway.as_ref(), store).await
                {
                    on_session_revoked.run(());
                    break;
                }
                if !ctrl.sync_pending.get() {
                    break;
                }
            }
            ctrl.sync_in_flight.set(false);
        });
    }

    /// Open a managed SSE connection (replacing any previous one) with automatic reconnect
    /// and browser wake-up listeners (`visibilitychange`, `pageshow`, `online`).
    pub fn connect(
        &self,
        gateway: Arc<dyn SyncGateway>,
        settings: SettingsService,
        store: AppStore,
        on_session_revoked: Callback<()>,
    ) {
        self.disconnect();
        let epoch = self.generation.get();
        self.install_lifecycle_hooks(
            epoch,
            gateway.clone(),
            settings.clone(),
            store,
            on_session_revoked,
        );
        let ctrl = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            ctrl.connect_attempt(epoch, gateway, settings, store, on_session_revoked)
                .await;
        });
    }

    fn install_lifecycle_hooks(
        &self,
        epoch: u64,
        gateway: Arc<dyn SyncGateway>,
        settings: SettingsService,
        store: AppStore,
        on_session_revoked: Callback<()>,
    ) {
        let Some(window) = web_sys::window() else {
            return;
        };
        let document = window.document();

        let make_resume = |ctrl: SyncController,
                           gw: Arc<dyn SyncGateway>,
                           svc: SettingsService| {
            move || {
                if ctrl.generation.get() != epoch {
                    return;
                }
                ctrl.trigger_sync(epoch, gw.clone(), store, on_session_revoked);
                if ctrl.active.borrow().is_none() {
                    ctrl.backoff_attempt.set(0);
                    let ctrl2 = ctrl.clone();
                    let gw2 = gw.clone();
                    let svc2 = svc.clone();
                    wasm_bindgen_futures::spawn_local(async move {
                        ctrl2
                            .connect_attempt(epoch, gw2, svc2, store, on_session_revoked)
                            .await;
                    });
                }
            }
        };

        let on_visibility = document.as_ref().map(|doc| {
            let doc_clone = doc.clone();
            let resume = make_resume(self.clone(), gateway.clone(), settings.clone());
            let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |_ev| {
                if doc_clone.visibility_state() == web_sys::VisibilityState::Visible {
                    resume();
                }
            });
            let _ = doc.add_event_listener_with_callback(
                "visibilitychange",
                cb.as_ref().unchecked_ref(),
            );
            cb
        });

        let resume_pageshow = make_resume(self.clone(), gateway.clone(), settings.clone());
        let on_pageshow = Closure::<dyn FnMut(web_sys::Event)>::new(move |_ev| {
            resume_pageshow();
        });
        let _ = window
            .add_event_listener_with_callback("pageshow", on_pageshow.as_ref().unchecked_ref());

        let resume_online = make_resume(self.clone(), gateway, settings);
        let on_online = Closure::<dyn FnMut(web_sys::Event)>::new(move |_ev| {
            resume_online();
        });
        let _ =
            window.add_event_listener_with_callback("online", on_online.as_ref().unchecked_ref());

        *self.lifecycle.borrow_mut() = Some(LifecycleGuards {
            window,
            document,
            on_visibility,
            on_pageshow,
            on_online,
        });
    }

    async fn connect_attempt(
        self,
        epoch: u64,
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
                self.schedule_reconnect(epoch, gateway, settings, store, on_session_revoked);
                return;
            }
        };

        if self.generation.get() != epoch {
            return;
        }

        let url = gateway.events_url(&ticket.ticket);
        let Ok(es) = web_sys::EventSource::new(&url) else {
            store.conn.set(ConnState::Offline);
            self.schedule_reconnect(epoch, gateway, settings, store, on_session_revoked);
            return;
        };

        let ctrl_open = self.clone();
        let on_open = Closure::<dyn FnMut(web_sys::Event)>::new(move |_ev| {
            if ctrl_open.generation.get() != epoch {
                return;
            }
            ctrl_open.backoff_attempt.set(0);
            store.conn.set(ConnState::Connected);
        });

        let ctrl_changed = self.clone();
        let gw_changed = gateway.clone();
        let on_changed = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |_ev| {
            ctrl_changed.trigger_sync(epoch, gw_changed.clone(), store, on_session_revoked);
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
                gw_err.clone(),
                settings_err.clone(),
                store,
                on_session_revoked,
            );
        });

        let _ = es.add_event_listener_with_callback("open", on_open.as_ref().unchecked_ref());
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
            _on_open: on_open,
            _on_changed: on_changed,
            _on_settings_changed: on_settings_changed,
            _on_session_revoked: on_session_revoked_cb,
            _on_error: on_error,
        });
    }

    fn schedule_reconnect(
        &self,
        epoch: u64,
        gateway: Arc<dyn SyncGateway>,
        settings: SettingsService,
        store: AppStore,
        on_session_revoked: Callback<()>,
    ) {
        let next_attempt = self.backoff_attempt.get().saturating_add(1);
        self.backoff_attempt.set(next_attempt);
        let delay_secs = (2u64.saturating_pow(next_attempt.min(5))).min(30);
        let ctrl = self.clone();
        set_timeout(
            move || {
                if ctrl.generation.get() != epoch {
                    return;
                }
                let ctrl2 = ctrl.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    if let Err(SyncError::Unauthorized) =
                        SyncController::run_sync(gateway.as_ref(), store).await
                    {
                        on_session_revoked.run(());
                        return;
                    }
                    ctrl2
                        .connect_attempt(epoch, gateway, settings, store, on_session_revoked)
                        .await;
                });
            },
            Duration::from_secs(delay_secs),
        );
    }
}
