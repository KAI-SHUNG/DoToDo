use crate::auth::{StoredCredential, clear_credential, load_credential};
use crate::backend::HttpBackend;
use crate::config::RuntimeConfig;
use crate::pages::{
    list::ListPage, login::LoginPage, new_item::ItemFormPage, settings::SettingsPage,
};
use crate::router::{WebRoute, current_route, sync_browser_url};
use crate::services::WebServices;
use crate::store::AppStore;
use crate::sync::SyncController;
use dotodo_protocol::Item;
use dotodo_ui::{
    IconButton, UiError,
    icons::{IconLogout, IconSettings},
};
use leptos::prelude::*;

async fn bootstrap_session(
    services: WebServices,
    store: AppStore,
    sync_ctrl: SyncController,
    on_revoked: Callback<()>,
) {
    let _ = services.settings.refresh().await;
    let _ = SyncController::run_sync(services.sync_gateway.as_ref(), store).await;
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
    provide_context(services);

    let navigate = move |next: WebRoute| {
        sync_browser_url(&next);
        set_route.set(next);
    };

    view! {
        <div class="web-shell">
            <Show when=move || !matches!(route.get(), WebRoute::NewItem | WebRoute::EditItem(_))>
                <header class="web-topbar">
                    <span class="web-brand">{app_name.clone()}</span>
                    <div class="web-topbar-actions desktop-only-actions">
                        <IconButton
                            label="设置"
                            on_click=Callback::new(move |_| navigate(WebRoute::Settings))
                        >
                            <IconSettings size=18 />
                        </IconButton>
                        <IconButton label="退出登录" on_click=on_logout>
                            <IconLogout size=18 />
                        </IconButton>
                    </div>
                </header>
            </Show>

            {move || match route.get() {
                WebRoute::List => view! {
                    <ListPage
                        on_open_new=Callback::new(move |_| navigate(WebRoute::NewItem))
                        on_open_edit=Callback::new(move |it: Item| navigate(WebRoute::EditItem(it.id)))
                        on_open_settings=Callback::new(move |_| navigate(WebRoute::Settings))
                    />
                }
                .into_any(),
                WebRoute::NewItem => view! {
                    <ItemFormPage
                        item=None
                        on_close=Callback::new(move |_| navigate(WebRoute::List))
                    />
                }
                .into_any(),
                WebRoute::EditItem(id) => {
                    let existing = store.items.get().get(&id).cloned();
                    match existing {
                        Some(it) => view! {
                            <ItemFormPage
                                item=Some(it)
                                on_close=Callback::new(move |_| navigate(WebRoute::List))
                            />
                        }
                        .into_any(),
                        None => view! {
                            <div class="dtd-empty">"正在加载事项…"</div>
                        }
                        .into_any(),
                    }
                }
                WebRoute::Settings => view! {
                    <SettingsPage
                        on_back=Callback::new(move |_| navigate(WebRoute::List))
                        on_logout=on_logout
                    />
                }
                .into_any(),
            }}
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

    let clear_local_session = Callback::new(move |()| {
        sync_ctrl.with_value(|c| c.disconnect());
        clear_credential();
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
                store.restore_snapshot();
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
                    Err(_) => {}
                }
            }
        });
    });

    let on_logged_in = Callback::new(move |cred: StoredCredential| {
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
        if let (Some(cfg), Some(cred)) = (config.get_untracked(), credential.get_untracked()) {
            let services =
                HttpBackend::new(cfg.api_base, Some(cred.token)).into_services(store);
            wasm_bindgen_futures::spawn_local(async move {
                services.auth.logout().await;
            });
        } else {
            clear_credential();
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
