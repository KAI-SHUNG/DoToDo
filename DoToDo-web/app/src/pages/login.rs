use crate::auth::{StoredCredential, save_credential};
use crate::backend::HttpBackend;
use crate::config::RuntimeConfig;
use dotodo_client::ClientError;
use dotodo_protocol::{DeviceInfo, DeviceKind, LoginRequest};
use dotodo_ui::{LoginCard, LoginSubmit};
use leptos::prelude::*;

#[component]
pub fn LoginPage(
    config: RuntimeConfig,
    on_logged_in: Callback<StoredCredential>,
) -> impl IntoView {
    let (loading, set_loading) = signal(false);
    let (error, set_error) = signal(Option::<String>::None);

    let handle_submit = Callback::new(move |sub: LoginSubmit| {
        if sub.password.is_empty() {
            set_error.set(Some("请输入访问密码".to_string()));
            return;
        }
        let cfg = config.clone();
        set_loading.set(true);
        set_error.set(None);

        wasm_bindgen_futures::spawn_local(async move {
            let backend = HttpBackend::new(cfg.client_origin(), None);
            let req = LoginRequest {
                password: sub.password,
                device: DeviceInfo {
                    name: "DoToDo Web".to_string(),
                    kind: DeviceKind::Web,
                    platform: Some("Browser".to_string()),
                },
            };
            match backend.client().login(&req).await {
                Ok(resp) => {
                    let cred = StoredCredential {
                        token: resp.token,
                        session_id: resp.session.id,
                        expires_at: resp.session.expires_at,
                        api_base: cfg.api_base.clone(),
                        public_device: sub.public_device,
                    };
                    save_credential(&cred);
                    set_loading.set(false);
                    on_logged_in.run(cred);
                }
                Err(ClientError::Unauthorized) => {
                    set_loading.set(false);
                    set_error.set(Some("密码错误，请重试".to_string()));
                }
                Err(ClientError::RateLimited(secs)) => {
                    set_loading.set(false);
                    set_error.set(Some(format!("尝试次数过多，请 {secs} 秒后再试")));
                }
                Err(err) => {
                    set_loading.set(false);
                    set_error.set(Some(format!("登录失败：{err}")));
                }
            }
        });
    });

    view! {
        <div class="web-login-wrap">
            <LoginCard
                show_server_url=false
                loading=Signal::derive(move || loading.get())
                error=Signal::derive(move || error.get())
                on_submit=handle_submit
            />
        </div>
    }
}
