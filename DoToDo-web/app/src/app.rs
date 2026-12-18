use crate::auth::{StoredCredential, clear_credential, load_credential};
use crate::backend::HttpBackend;
use crate::components::FloatingUndoRedoBar;
use crate::config::RuntimeConfig;
use crate::pages::{
    all::AllPage, done::DonePage, list::ListPage, login::LoginPage, new_item::ItemFormPage,
    settings::SettingsPage, trash::TrashPage,
};
use crate::router::{WebRoute, current_route, sync_browser_url};
use crate::services::WebServices;
use crate::store::AppStore;
use crate::sync::SyncController;
use crate::theme::set_page_surface;
use dotodo_protocol::{Item, ItemId};
use dotodo_ui::{Button, ConnState, UiError};
use leptos::prelude::*;

async fn bootstrap_session(
    services: WebServices,
    store: AppStore,
    sync_ctrl: SyncController,
    on_revoked: Callback<()>,
) {
    let _ = services.settings.refresh().await;
    if let Err(crate::services::SyncError::Unauthorized) =
        SyncController::run_sync(services.sync_gateway.as_ref(), store).await
    {
        on_revoked.run(());
        return;
    }
    sync_ctrl.connect(services.sync_gateway, services.settings, store, on_revoked);
}

#[component]
fn AuthenticatedShell(
    app_name: String,
    services: WebServices,
    route: ReadSignal<WebRoute>,
    set_route: WriteSignal<WebRoute>,
    on_logout: Callback<()>,
) -> impl IntoView {
    let store = expect_context::<AppStore>();
    let items_svc = StoredValue::new(services.items.clone());
    provide_context(services);

    let (return_route, set_return_route) = signal(WebRoute::List);
    let (deep_link_error, set_deep_link_error) = signal(Option::<(ItemId, String)>::None);

    Effect::new(move |_| {
        if let WebRoute::EditItem(id) = route.get() {
            if store.items.get_untracked().contains_key(&id) {
                set_deep_link_error.set(None);
                return;
            }
            set_deep_link_error.set(None);
            let svc = items_svc.get_value();
            wasm_bindgen_futures::spawn_local(async move {
                if let Err(err) = svc.fetch_item(id).await {
                    let msg = match err {
                        UiError::NotFound => "未找到该事项，可能已被删除".to_string(),
                        other => other.to_string(),
                    };
                    set_deep_link_error.set(Some((id, msg)));
                }
            });
        } else {
            set_deep_link_error.set(None);
        }
    });

    let navigate = move |next: WebRoute| {
        sync_browser_url(&next);
        set_route.set(next);
    };

    Effect::new(move |_| {
        let surface = matches!(
            route.get(),
            WebRoute::Done | WebRoute::All | WebRoute::Trash
        )
        .then_some("plain");
        set_page_surface(surface);
    });
    on_cleanup(|| set_page_surface(None));

    // Shell-scoped callbacks survive List <-> Done route transitions so pending completions commit cleanly.
    let on_toggle_item = Callback::new(move |(id, done): (ItemId, bool)| {
        let svc = items_svc.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            let _ = svc.toggle_complete(id, done).await;
        });
    });

    let on_delete_item = Callback::new(move |id: ItemId| {
        let svc = items_svc.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            let _ = svc.delete_item(id).await;
        });
    });

    let on_restore_item = Callback::new(move |id: ItemId| {
        let svc = items_svc.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            let _ = svc.restore_item(id).await;
        });
    });

    let (history_busy, set_history_busy) = signal(false);
    let on_undo = Callback::new(move |()| {
        if history_busy.get_untracked() {
            return;
        }
        set_history_busy.set(true);
        let svc = items_svc.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            let _ = svc.undo().await;
            set_history_busy.set(false);
        });
    });
    let on_redo = Callback::new(move |()| {
        if history_busy.get_untracked() {
            return;
        }
        set_history_busy.set(true);
        let svc = items_svc.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            let _ = svc.redo().await;
            set_history_busy.set(false);
        });
    });

    let show_undo_redo = Signal::derive(move || {
        matches!(
            route.get(),
            WebRoute::List | WebRoute::All | WebRoute::Done | WebRoute::Trash
        )
    });

    view! {
        <div class="web-shell">
            {move || match route.get() {
                WebRoute::List => view! {
                    <ListPage
                        app_name=app_name.clone()
                        on_open_new=Callback::new(move |_| {
                            set_return_route.set(WebRoute::List);
                            navigate(WebRoute::NewItem);
                        })
                        on_open_edit=Callback::new(move |it: Item| {
                            set_return_route.set(WebRoute::List);
                            navigate(WebRoute::EditItem(it.id));
                        })
                        on_open_done=Callback::new(move |_| navigate(WebRoute::Done))
                        on_open_all=Callback::new(move |_| navigate(WebRoute::All))
                        on_open_trash=Callback::new(move |_| navigate(WebRoute::Trash))
                        on_open_settings=Callback::new(move |_| navigate(WebRoute::Settings))
                        on_logout=on_logout
                        on_toggle_item=on_toggle_item
                        on_delete_item=on_delete_item
                    />
                }
                .into_any(),
                WebRoute::All => view! {
                    <AllPage
                        on_back=Callback::new(move |_| navigate(WebRoute::List))
                        on_open_edit=Callback::new(move |it: Item| {
                            set_return_route.set(WebRoute::All);
                            navigate(WebRoute::EditItem(it.id));
                        })
                        on_toggle_item=on_toggle_item
                        on_delete_item=on_delete_item
                    />
                }
                .into_any(),
                WebRoute::Done => view! {
                    <DonePage
                        on_back=Callback::new(move |_| navigate(WebRoute::List))
                        on_open_edit=Callback::new(move |it: Item| {
                            set_return_route.set(WebRoute::Done);
                            navigate(WebRoute::EditItem(it.id));
                        })
                        on_toggle_item=on_toggle_item
                        on_delete_item=on_delete_item
                    />
                }
                .into_any(),
                WebRoute::Trash => view! {
                    <TrashPage
                        on_back=Callback::new(move |_| navigate(WebRoute::List))
                        on_restore_item=on_restore_item
                    />
                }
                .into_any(),
                WebRoute::NewItem => view! {
                    <ItemFormPage
                        item=None
                        on_close=Callback::new(move |_| navigate(return_route.get_untracked()))
                    />
                }
                .into_any(),
                WebRoute::EditItem(id) => {
                    let existing = store.items.get().get(&id).cloned();
                    match existing {
                        Some(it) => view! {
                            <ItemFormPage
                                item=Some(it)
                                on_close=Callback::new(move |_| navigate(return_route.get_untracked()))
                            />
                        }
                        .into_any(),
                        None => {
                            let err_msg = deep_link_error
                                .get()
                                .and_then(|(eid, msg)| (eid == id).then_some(msg));
                            match err_msg {
                                Some(msg) => view! {
                                    <div class="dtd-empty">
                                        <p>{msg}</p>
                                        <Button on_click=Callback::new(move |_| navigate(WebRoute::List))>
                                            "返回首页"
                                        </Button>
                                    </div>
                                }
                                .into_any(),
                                None => view! {
                                    <div class="dtd-empty">"正在加载事项…"</div>
                                }
                                .into_any(),
                            }
                        }
                    }
                }
                WebRoute::Settings => view! {
                    <SettingsPage
                        on_back=Callback::new(move |_| navigate(WebRoute::List))
                    />
                }
                .into_any(),
            }}
            <Show when=move || show_undo_redo.get()>
                <FloatingUndoRedoBar
                    can_undo=Signal::derive(move || store.history.get().can_undo())
                    can_redo=Signal::derive(move || store.history.get().can_redo())
                    busy=history_busy
                    on_undo=on_undo
                    on_redo=on_redo
                />
            </Show>
        </div>
    }
}

#[component]
pub fn App() -> impl IntoView {
    let store = AppStore::new();
    provide_context(store);

    let (config, set_config) = signal(Option::<RuntimeConfig>::None);
    let (credential, set_credential) = signal(Option::<StoredCredential>::None);
    let (route, set_route) = signal(current_route());
    let sync_ctrl = StoredValue::new_local(SyncController::new());

    // Keep a deep-linked plain surface from leaking onto the loading/login screens.
    Effect::new(move |_| {
        if config.get().is_some() && credential.get().is_none() {
            set_page_surface(None);
        }
    });

    let clear_local_session = Callback::new(move |()| {
        sync_ctrl.with_value(|c| c.disconnect());
        clear_credential();
        store.set_persist_snapshot(false);
        store.clear_all();
        set_credential.set(None);
        sync_browser_url(&WebRoute::List);
        set_route.set(WebRoute::List);
    });

    Effect::new(move |_| {
        let ctrl = sync_ctrl.with_value(|c| c.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let cfg = RuntimeConfig::load().await;
            let cached = load_credential(&cfg.api_base);
            set_config.set(Some(cfg.clone()));

            if let Some(cred) = cached {
                store.set_persist_snapshot(!cred.public_device);
                if !cred.public_device {
                    store.restore_snapshot();
                }
                set_credential.set(Some(cred.clone()));
                let services =
                    HttpBackend::new(cfg.api_base, Some(cred.token)).into_services(store);
                match services.auth.verify_session().await {
                    Ok(_) => {
                        bootstrap_session(services, store, ctrl, clear_local_session).await;
                    }
                    Err(UiError::Unauthorized) => {
                        clear_local_session.run(());
                    }
                    Err(_) => {
                        store.conn.set(ConnState::Offline);
                        ctrl.connect(
                            services.sync_gateway,
                            services.settings,
                            store,
                            clear_local_session,
                        );
                    }
                }
            }
        });
    });

    let on_logged_in = Callback::new(move |cred: StoredCredential| {
        store.set_persist_snapshot(!cred.public_device);
        set_credential.set(Some(cred.clone()));
        if let Some(cfg) = config.get_untracked() {
            let services =
                HttpBackend::new(cfg.api_base, Some(cred.token)).into_services(store);
            let ctrl = sync_ctrl.with_value(|c| c.clone());
            wasm_bindgen_futures::spawn_local(async move {
                bootstrap_session(services, store, ctrl, clear_local_session).await;
            });
        }
    });

    let handle_logout = Callback::new(move |()| {
        sync_ctrl.with_value(|c| c.disconnect());
        clear_credential();
        store.set_persist_snapshot(false);
        if let (Some(cfg), Some(cred)) = (config.get_untracked(), credential.get_untracked()) {
            let services =
                HttpBackend::new(cfg.api_base, Some(cred.token)).into_services(store);
            wasm_bindgen_futures::spawn_local(async move {
                services.auth.logout().await;
            });
        }
        store.clear_all();
        set_credential.set(None);
        sync_browser_url(&WebRoute::List);
        set_route.set(WebRoute::List);
    });

    view! {
        {move || {
            let Some(cfg) = config.get() else {
                return view! { <div class="dtd-empty">"加载中…"</div> }.into_any();
            };
            let Some(cred) = credential.get() else {
                let auth = HttpBackend::new(cfg.api_base.clone(), None)
                    .into_services(store)
                    .auth;
                return view! {
                    <LoginPage api_base=cfg.api_base auth=auth on_logged_in=on_logged_in />
                }
                .into_any();
            };

            let services = HttpBackend::new(cfg.api_base, Some(cred.token)).into_services(store);
            view! {
                <AuthenticatedShell
                    app_name=cfg.app_name
                    services=services
                    route=route
                    set_route=set_route
                    on_logout=handle_logout
                />
            }
            .into_any()
        }}
    }
}
