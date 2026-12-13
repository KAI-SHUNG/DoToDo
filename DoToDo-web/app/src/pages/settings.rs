use crate::backend::HttpBackend;
use crate::store::AppStore;
use crate::theme::{ThemePreference, apply_and_save_theme, load_theme};
use dotodo_protocol::{
    BarkConfig, ChannelConfig, ChannelType, NewChannel, NotificationLevel,
};
use dotodo_ui::{Button, ButtonVariant, Card};
use leptos::prelude::*;

#[component]
pub fn SettingsPage(
    backend: HttpBackend,
    store: AppStore,
    on_back: Callback<()>,
    on_logout: Callback<()>,
) -> impl IntoView {
    let (theme, set_theme) = signal(load_theme());
    let (bark_name, set_bark_name) = signal("我的 iPhone".to_string());
    let (bark_server, set_bark_server) = signal("https://api.day.app".to_string());
    let (bark_key, set_bark_key) = signal(String::new());

    let pick_theme = move |pref: ThemePreference| {
        set_theme.set(pref);
        apply_and_save_theme(pref);
    };

    let b_bark = backend.clone();
    let add_bark = Callback::new(move |_| {
        let b = b_bark.clone();
        let name = bark_name.get();
        let server = bark_server.get();
        let key = bark_key.get();
        wasm_bindgen_futures::spawn_local(async move {
            let input = NewChannel {
                kind: ChannelType::Bark,
                name,
                enabled: true,
                config: ChannelConfig::Bark(BarkConfig {
                    server,
                    device_key: key,
                    level: NotificationLevel::TimeSensitive,
                    sound: Some("minuet".to_string()),
                    group: Some("DoToDo".to_string()),
                    icon: None,
                    encryption: None,
                }),
            };
            match b.client().create_channel(&input).await {
                Ok(ch) => {
                    set_bark_key.set(String::new());
                    store
                        .toast
                        .set(Some(format!("已添加 Bark 通道「{}」", ch.name)));
                }
                Err(err) => store.toast.set(Some(format!("添加失败：{err}"))),
            }
        });
    });

    view! {
        <div class="web-main">
            <div class="web-topbar">
                <strong>"设置"</strong>
                <Button on_click=on_back>"返回列表"</Button>
            </div>

            <Card>
                <h3 class="settings-section-title">"外观主题"</h3>
                <div class="segmented">
                    <button
                        type="button"
                        class="segmented-item"
                        data-active=move || if theme.get() == ThemePreference::System { "true" } else { "false" }
                        on:click=move |_| pick_theme(ThemePreference::System)
                    >
                        "跟随系统"
                    </button>
                    <button
                        type="button"
                        class="segmented-item"
                        data-active=move || if theme.get() == ThemePreference::Light { "true" } else { "false" }
                        on:click=move |_| pick_theme(ThemePreference::Light)
                    >
                        "浅色"
                    </button>
                    <button
                        type="button"
                        class="segmented-item"
                        data-active=move || if theme.get() == ThemePreference::Dark { "true" } else { "false" }
                        on:click=move |_| pick_theme(ThemePreference::Dark)
                    >
                        "深色"
                    </button>
                </div>
            </Card>

            <Card>
                <h3 class="settings-section-title">"添加 iOS Bark 通知通道"</h3>
                <label class="dtd-field">
                    <span>"通道名称"</span>
                    <input
                        class="dtd-input"
                        type="text"
                        prop:value=move || bark_name.get()
                        on:input=move |ev| set_bark_name.set(event_target_value(&ev))
                    />
                </label>
                <label class="dtd-field">
                    <span>"Bark 服务器"</span>
                    <input
                        class="dtd-input"
                        type="url"
                        prop:value=move || bark_server.get()
                        on:input=move |ev| set_bark_server.set(event_target_value(&ev))
                    />
                </label>
                <label class="dtd-field">
                    <span>"Device Key"</span>
                    <input
                        class="dtd-input"
                        type="password"
                        placeholder="输入你的 Bark Key"
                        prop:value=move || bark_key.get()
                        on:input=move |ev| set_bark_key.set(event_target_value(&ev))
                    />
                </label>
                <Button variant=ButtonVariant::Primary on_click=add_bark>
                    "保存 Bark 通道"
                </Button>
            </Card>

            <Card>
                <h3 class="settings-section-title">"账户会话"</h3>
                <Button variant=ButtonVariant::Danger on_click=on_logout>
                    "退出登录"
                </Button>
            </Card>
        </div>
    }
}
