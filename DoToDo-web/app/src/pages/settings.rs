use crate::services::WebServices;
use crate::theme::{ThemePreference, apply_and_save_theme, load_theme};
use dotodo_protocol::{Channel, ChannelConfig, ChannelId};
use dotodo_ui::{
    Button, ButtonVariant, Card, SegmentedControl, SegmentedOption, icons::IconChevronLeft,
};
use leptos::prelude::*;

#[component]
pub fn SettingsPage(on_back: Callback<()>) -> impl IntoView {
    let channel_svc = StoredValue::new(expect_context::<WebServices>().channels);

    let (theme, set_theme) = signal(load_theme());
    let (channels, set_channels) = signal(Vec::<Channel>::new());
    let (loading_channels, set_loading_channels) = signal(true);
    let (status_msg, set_status_msg) = signal(Option::<String>::None);
    let (bark_name, set_bark_name) = signal("我的 iPhone".to_string());
    let (bark_server, set_bark_server) = signal("https://api.day.app".to_string());
    let (bark_key, set_bark_key) = signal(String::new());

    let reload_channels = move || {
        let svc = channel_svc.get_value();
        set_loading_channels.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            if let Ok(list) = svc.list_channels().await {
                set_channels.set(list);
            }
            set_loading_channels.set(false);
        });
    };

    Effect::new(move |_| reload_channels());

    let add_bark = Callback::new(move |_| {
        let svc = channel_svc.get_value();
        let name = bark_name.get();
        let server = bark_server.get();
        let key = bark_key.get();
        wasm_bindgen_futures::spawn_local(async move {
            match svc.create_bark_channel(name, &server, &key).await {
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
        let svc = channel_svc.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            match svc.test_channel(id).await {
                Ok(resp) => {
                    set_status_msg.set(Some(format!("测试通知已发送（{}ms）", resp.latency_ms)));
                    reload_channels();
                }
                Err(err) => set_status_msg.set(Some(format!("测试发送失败：{err}"))),
            }
        });
    };

    let delete_channel = move |id: ChannelId| {
        let svc = channel_svc.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            match svc.delete_channel(id).await {
                Ok(()) => {
                    set_status_msg.set(Some("已删除通知通道".to_string()));
                    reload_channels();
                }
                Err(err) => set_status_msg.set(Some(format!("删除失败：{err}"))),
            }
        });
    };

    let theme_options = vec![
        SegmentedOption::new(ThemePreference::System, "跟随系统"),
        SegmentedOption::new(ThemePreference::Light, "浅色"),
        SegmentedOption::new(ThemePreference::Dark, "深色"),
    ];

    view! {
        <div class="web-main">
            <header class="subpage-header">
                <button
                    type="button"
                    class="subpage-back-btn"
                    on:click=move |_| on_back.run(())
                >
                    <IconChevronLeft size=18 />
                    <span>"返回"</span>
                </button>
                <h2 class="subpage-title">"设置"</h2>
                <span class="subpage-spacer" aria-hidden="true"></span>
            </header>

            <Card>
                <h3 class="settings-section-title">"外观主题"</h3>
                <SegmentedControl
                    options=theme_options
                    aria_label="外观主题"
                    value=Signal::derive(move || theme.get())
                    on_change=Callback::new(move |pref: ThemePreference| {
                        set_theme.set(pref);
                        apply_and_save_theme(pref);
                    })
                />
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
        </div>
    }
}
