use crate::auth::{StoredCredential, clear_credential, load_credential};
use crate::backend::HttpBackend;
use crate::config::RuntimeConfig;
use crate::pages::{
    list::ListPage, login::LoginPage, new_item::NewItemPage, settings::SettingsPage,
};
use crate::store::AppStore;
use crate::sync::{connect_sse, run_sync};
use dotodo_client::ClientError;
use dotodo_ui::{
    IconButton, Toast,
    icons::{IconLogout, IconSettings},
};
use leptos::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActivePage {
    List,
    NewItem,
    Settings,
}

#[component]
pub fn App() -> impl IntoView {
    let store = AppStore::new();
    let (config, set_config) = signal(Option::<RuntimeConfig>::None);
    let (credential, set_credential) = signal(Option::<StoredCredential>::None);
    let (active_page, set_active_page) = signal(ActivePage::List);

    Effect::new(move |_| {
        wasm_bindgen_futures::spawn_local(async move {
            let cfg = RuntimeConfig::load().await;
            let cached = load_credential(&cfg.api_base);
            set_config.set(Some(cfg.clone()));

            if let Some(cred) = cached {
                store.restore_snapshot();
                set_credential.set(Some(cred.clone()));
                let backend = HttpBackend::new(cfg.client_origin(), Some(cred.token.clone()));
                match backend.client().session().await {
                    Ok(_) => {
                        if let Ok(s) = backend.client().get_settings().await {
                            store.tz.set(s.timezone.clone());
                            store.settings.set(Some(s));
                        }
                        let _ = run_sync(&backend, store).await;
                        let _ = connect_sse(backend, cfg.api_base, store).await;
                    }
                    Err(ClientError::Unauthorized) => {
                        clear_credential();
                        store.clear_all();
                        set_credential.set(None);
                        store.toast.set(Some("登录已失效，请重新登录".to_string()));
                    }
                    Err(_) => {}
                }
            }
        });
    });

    let on_logged_in = Callback::new(move |cred: StoredCredential| {
        set_credential.set(Some(cred.clone()));
        if let Some(cfg) = config.get_untracked() {
            let backend = HttpBackend::new(cfg.client_origin(), Some(cred.token));
            wasm_bindgen_futures::spawn_local(async move {
                if let Ok(s) = backend.client().get_settings().await {
                    store.tz.set(s.timezone.clone());
                    store.settings.set(Some(s));
                }
                let _ = run_sync(&backend, store).await;
                let _ = connect_sse(backend, cfg.api_base, store).await;
            });
        }
    });

    let handle_logout = Callback::new(move |_| {
        if let (Some(cfg), Some(cred)) = (config.get_untracked(), credential.get_untracked()) {
            let backend = HttpBackend::new(cfg.client_origin(), Some(cred.token));
            wasm_bindgen_futures::spawn_local(async move {
                let _ = backend.client().logout().await;
            });
        }
        clear_credential();
        store.clear_all();
        set_credential.set(None);
        set_active_page.set(ActivePage::List);
    });

    view! {
        {move || {
            let Some(cfg) = config.get() else {
                return view! { <div class="dtd-empty">"加载中…"</div> }.into_any();
            };
            let Some(cred) = credential.get() else {
                return view! {
                    <LoginPage config=cfg on_logged_in=on_logged_in />
                }
                .into_any();
            };

            let backend = HttpBackend::new(cfg.client_origin(), Some(cred.token));

            view! {
                <div class="web-shell">
                    <Show when=move || active_page.get() != ActivePage::NewItem>
                        <header class="web-topbar">
                            <span class="web-brand">{cfg.app_name.clone()}</span>
                            <div class="web-topbar-actions desktop-only-actions">
                                <IconButton
                                    label="设置"
                                    on_click=Callback::new(move |_| set_active_page.set(ActivePage::Settings))
                                >
                                    <IconSettings size=18 />
                                </IconButton>
                                <IconButton label="退出登录" on_click=handle_logout>
                                    <IconLogout size=18 />
                                </IconButton>
                            </div>
                        </header>
                    </Show>

                    {move || match active_page.get() {
                        ActivePage::List => view! {
                            <ListPage
                                backend=backend.clone()
                                store=store
                                on_open_new=Callback::new(move |_| set_active_page.set(ActivePage::NewItem))
                                on_open_settings=Callback::new(move |_| set_active_page.set(ActivePage::Settings))
                            />
                        }
                        .into_any(),
                        ActivePage::NewItem => view! {
                            <NewItemPage
                                backend=backend.clone()
                                store=store
                                on_close=Callback::new(move |_| set_active_page.set(ActivePage::List))
                            />
                        }
                        .into_any(),
                        ActivePage::Settings => view! {
                            <SettingsPage
                                backend=backend.clone()
                                store=store
                                on_back=Callback::new(move |_| set_active_page.set(ActivePage::List))
                                on_logout=handle_logout
                            />
                        }
                        .into_any(),
                    }}

                    <Toast
                        message=Signal::derive(move || store.toast.get())
                        on_dismiss=Callback::new(move |_| store.toast.set(None))
                    />
                </div>
            }
            .into_any()
        }}
    }
}
