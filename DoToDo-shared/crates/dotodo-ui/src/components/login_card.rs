use crate::components::{Button, ButtonVariant, Card};
use crate::icons::IconLock;
use leptos::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginSubmit {
    pub server_url: Option<String>,
    pub password: String,
    pub public_device: bool,
}

#[component]
pub fn LoginCard(
    #[prop(default = false)] show_server_url: bool,
    #[prop(default = true)] show_public_device: bool,
    #[prop(optional, into)] default_server_url: String,
    #[prop(optional, into)] loading: Signal<bool>,
    #[prop(optional, into)] error: Signal<Option<String>>,
    on_submit: Callback<LoginSubmit>,
) -> impl IntoView {
    let (server_url, set_server_url) = signal(default_server_url);
    let (password, set_password) = signal(String::new());
    let (public_device, set_public_device) = signal(false);

    let submit_form = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        on_submit.run(LoginSubmit {
            server_url: if show_server_url {
                Some(server_url.get())
            } else {
                None
            },
            password: password.get(),
            public_device: show_public_device && public_device.get(),
        });
    };

    view! {
        <Card class="dtd-login-card">
            <div class="dtd-login-icon">
                <IconLock size=22 />
            </div>
            <h1 class="dtd-login-title">"登录 DoToDo"</h1>
            <p class="dtd-login-subtitle">"输入访问密码，管理你的日程与待办。"</p>
            <form on:submit=submit_form>
                <Show when=move || show_server_url>
                    <label class="dtd-field">
                        <span>"服务器地址"</span>
                        <input
                            class="dtd-input"
                            type="url"
                            placeholder="https://api.todo.example.com"
                            prop:value=move || server_url.get()
                            on:input=move |ev| set_server_url.set(event_target_value(&ev))
                        />
                    </label>
                </Show>

                <label class="dtd-field">
                    <span>"访问密码"</span>
                    <input
                        class="dtd-input"
                        type="password"
                        autocomplete="current-password"
                        prop:value=move || password.get()
                        on:input=move |ev| set_password.set(event_target_value(&ev))
                    />
                </label>

                <Show when=move || show_public_device>
                    <label class="dtd-checkbox-row">
                        <input
                            type="checkbox"
                            prop:checked=move || public_device.get()
                            on:change=move |ev| set_public_device.set(event_target_checked(&ev))
                        />
                        <span>"这是公共设备（关闭浏览器清除）"</span>
                    </label>
                </Show>

                <Button
                    variant=ButtonVariant::Primary
                    button_type="submit"
                    disabled=loading
                >
                    {move || if loading.get() { "登录中…" } else { "登录" }}
                </Button>

                <div class="dtd-login-error" role="alert">
                    {move || error.get().unwrap_or_default()}
                </div>
            </form>
        </Card>
    }
}
