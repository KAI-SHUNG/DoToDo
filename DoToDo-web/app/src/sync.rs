use crate::backend::HttpBackend;
use crate::store::AppStore;
use dotodo_client::ClientError;
use dotodo_protocol::ErrorCode;
use dotodo_ui::ConnState;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

/// Perform incremental sync against `GET /sync?since=...`.
/// Automatically falls back to full resync on HTTP 410 (`resync_required`).
pub async fn run_sync(backend: &HttpBackend, store: AppStore) -> Result<(), ClientError> {
    store.conn.set(ConnState::Syncing);
    let since = store.rev.get_untracked();
    match backend.client().sync(since, Some(500)).await {
        Ok(resp) => {
            store.apply_changes(resp.changes, resp.next_rev);
            let tz = store.tz.get_untracked();
            store.today.set(resp.server_time.to_civil_date(&tz));
            store.conn.set(ConnState::Connected);
            Ok(())
        }
        Err(ClientError::Api(env)) if env.error.code == ErrorCode::ResyncRequired => {
            store.clear_all();
            let resp = backend.client().sync(0, Some(500)).await?;
            store.apply_changes(resp.changes, resp.next_rev);
            store.conn.set(ConnState::Connected);
            Ok(())
        }
        Err(err) => {
            store.conn.set(ConnState::Offline);
            Err(err)
        }
    }
}

/// Request a 60s one-time SSE ticket and open an `EventSource` listening for `changed`.
pub async fn connect_sse(
    backend: HttpBackend,
    api_base: String,
    store: AppStore,
) -> Option<web_sys::EventSource> {
    let ticket = backend.client().events_ticket().await.ok()?;
    let url = format!(
        "{}/events?ticket={}",
        api_base.trim_end_matches('/'),
        ticket.ticket
    );
    let es = web_sys::EventSource::new(&url).ok()?;

    let b_clone = backend.clone();
    let on_changed = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |_ev| {
        let b = b_clone.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let _ = run_sync(&b, store).await;
        });
    });
    let _ = es.add_event_listener_with_callback("changed", on_changed.as_ref().unchecked_ref());
    on_changed.forget();

    Some(es)
}
