use crate::backend::HttpBackend;
use crate::theme::{ThemePreference, apply_and_save_theme, load_theme};
use dotodo_protocol::{
    BarkConfig, Channel, ChannelConfig, ChannelId, ChannelType, NewChannel, NotificationLevel,
};
use dotodo_ui::{Button, ButtonVariant, Card};
use leptos::prelude::*;

/// If user pastes a full Bark URL like `https://api.day.app/AbCdEf123456/test`,
/// extract `(server, device_key)` automatically; otherwise keep `(default_server, trimmed_key)`.
fn normalize_bark_input(server: &str, raw_key: &str) -> (String, String) {
    let trimmed = raw_key.trim();
    if let Some(rest) = trimmed
        .strip_prefix("https://")
        .map(|r| ("https://", r))
        .or_else(|| trimmed.strip_prefix("http://").map(|r| ("http://", r)))
    {
        let mut parts = rest.1.split('/').filter(|s| !s.is_empty());
        if let (Some(host), Some(key)) = (parts.next(), parts.next()) {
            return (format!("{}{}", rest.0, host), key.to_string());
        }
    }
    (
        server.trim().trim_end_matches('/').to_string(),
        trimmed.trim_matches('/').to_string(),
    )
}

#[component]
pub fn SettingsPage(
    backend: HttpBackend,
    on_back: Callback<()>,
    on_logout: Callback<()>,
) -> impl IntoView {
    let (theme, set_theme) = signal(load_theme());
    let (channels, set_channels) = signal(Vec::<Channel>::new());
    let (loading_channels, set_loading_channels) = signal(true);
    let (status_msg, set_status_msg) = signal(Option::<String>::None);
    let (bark_name, set_bark_name) = signal("我的 iPhone".to_string());
    let (bark_server, set_bark_server) = signal("https://api.day.app".to_string());
    let (bark_key, set_bark_key) = signal(String::new());

    let backend_sv = StoredValue::new(backend);

    let reload_channels = move || {
        let b = backend_sv.get_value();
        set_loading_channels.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            if let Ok(list) = b.client().list_channels().await {
                set_channels.set(list);
            }
            set_loading_channels.set(false);
        });
    };

    Effect::new(move |_| {
        reload_channels();
    });

    let pick_theme = move |pref: ThemePreference| {
        set_theme.set(pref);
        apply_and_save_theme(pref);
    };

    let add_bark = Callback::new(move |_| {
        let b = backend_sv.get_value();
        let name = bark_name.get();
        let (server, key) = normalize_bark_input(&bark_server.get(), &bark_key.get());
        if key.is_empty() {
            set_status_msg.set(Some("请填写 Bark Key".to_string()));
            return;
        }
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
                    set_status_msg.set(Some(format!("已保存 Bark 通道「{}」", ch.name)));
                    reload_channels();
                }
                Err(err) => set_status_msg.set(Some(format!("保存失败：{err}"))),
            }
        });
    });

    let test_channel = move |id: ChannelId| {
        let b = backend_sv.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            match b.client().test_channel(id).await {
                Ok(resp) => {
                    set_status_msg.set(Some(format!("测试通知已发送（{}ms）", resp.latency_ms)));
                    reload_channels();
                }
                Err(err) => set_status_msg.set(Some(format!("测试发送失败：{err}"))),
            }
        });
    };

    let delete_channel = move |id: ChannelId| {
        let b = backend_sv.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            match b.client().delete_channel(id).await {
                Ok(()) => {
                    set_status_msg.set(Some("已删除通知通道".to_string()));
                    reload_channels();
                }
                Err(err) => set_status_msg.set(Some(format!("删除失败：{err}"))),
            }
        });
    };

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
                <h3 class="settings-section-title">"已保存的通知通道"</h3>
                <Show when=move || status_msg.get().is_some()>
                    <p class="settings-hint">{move || status_msg.get().unwrap_or_default()}</p>
                </Show>
                {move || {
                    if loading_channels.get() {
                        return view! { <div class="settings-hint">"加载中…"</div> }.into_any();
                    }
                    let list = channels.get();
                    if list.is_empty() {
                        return view! { <div class="settings-hint">"尚未配置通知通道"</div> }.into_any();
                    }
                    view! {
                        <div class="channel-list">
                            {list
                                .into_iter()
                                .map(|ch| {
                                    let cid = ch.id;
                                    let detail = match &ch.config {
                                        ChannelConfig::Bark(b) => {
                                            format!("Bark · {} ({})", b.device_key, b.server)
                                        }
                                        ChannelConfig::Desktop(_) => "Windows 桌面通知".to_string(),
                                        ChannelConfig::Webhook(w) => format!("Webhook · {}", w.url),
                                    };
                                    view! {
                                        <div class="channel-row">
                                            <div class="channel-info">
                                                <div class="channel-name">{ch.name}</div>
                                                <div class="channel-detail">{detail}</div>
                                            </div>
                                            <div class="channel-actions">
                                                <Button on_click=Callback::new(move |_| test_channel(cid))>
                                                    "测试"
                                                </Button>
                                                <Button
                                                    variant=ButtonVariant::Danger
                                                    on_click=Callback::new(move |_| delete_channel(cid))
                                                >
                                                    "删除"
                                                </Button>
                                            </div>
                                        </div>
                                    }
                                })
                                .collect_view()}
                        </div>
                    }
                    .into_any()
                }}
            </Card>

            <Card>
                <h3 class="settings-section-title">"添加 iOS Bark 通知通道"</h3>
                <p class="settings-hint">
                    "请填写 Bark 首页推送链接（curl）中 api.day.app/ 后面的那串短 Key（可直接粘贴整条 URL），不是设置底部的 64 位 APNs Device Token。"
                </p>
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
                    <span>"Bark Key（curl 中的那串）"</span>
                    <input
                        class="dtd-input"
                        type="password"
                        placeholder="如 AbCdEf123456… 或粘贴整条 Bark URL"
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
