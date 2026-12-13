use crate::backend::HttpBackend;
use crate::store::AppStore;
use dotodo_protocol::{
    CivilDate, ItemKind, NewItem, NewReminder, Priority, Schedule, Timestamp, Trigger, TzName,
    View, validate_new_item,
};
use dotodo_ui::Backend;
use jiff::civil::{DateTime, Time};
use jiff::tz::TimeZone;
use leptos::prelude::*;

fn build_timestamp(date: CivilDate, hhmm: &str, tz: &TzName) -> Option<Timestamp> {
    let (h_str, m_str) = hhmm.split_once(':')?;
    let h: i8 = h_str.parse().ok()?;
    let m: i8 = m_str.parse().ok()?;
    let t = Time::new(h, m, 0, 0).ok()?;
    let dt = DateTime::from_parts(date.inner(), t);
    let zone = tz.to_time_zone().unwrap_or_else(|_| TimeZone::UTC);
    let zoned = zone.to_ambiguous_zoned(dt).compatible().ok()?;
    Some(Timestamp(zoned.timestamp()))
}

#[component]
pub fn NewItemPage(
    backend: HttpBackend,
    store: AppStore,
    #[prop(optional, into)] initial_title: String,
    on_close: Callback<()>,
) -> impl IntoView {
    let default_date_on = store.active_view.get_untracked() != View::Inbox;
    let init_date_str = store.today.get_untracked().to_string();

    let (title, set_title) = signal(initial_title);
    let (notes, set_notes) = signal(String::new());
    let (kind, set_kind) = signal(ItemKind::Todo);
    let (date_enabled, set_date_enabled) = signal(default_date_on);
    let (date_str, set_date_str) = signal(init_date_str);
    let (time_enabled, set_time_enabled) = signal(false);
    let (start_time, set_start_time) = signal("09:00".to_string());
    let (end_time, set_end_time) = signal("10:00".to_string());
    let (reminder_opt, set_reminder_opt) = signal("default".to_string());
    let (priority, set_priority) = signal(Priority::NONE);
    let (tags_text, set_tags_text) = signal(String::new());
    let (submitting, set_submitting) = signal(false);
    let (error, set_error) = signal(Option::<String>::None);

    let can_submit = Memo::new(move |_| !title.get().trim().is_empty() && !submitting.get());
    let backend_sv = StoredValue::new(backend);

    let handle_submit = move |_| {
        if !can_submit.get_untracked() {
            return;
        }
        let cur_kind = kind.get_untracked();
        let tz = store.tz.get_untracked();
        let has_date = date_enabled.get_untracked() || cur_kind == ItemKind::Event;

        let schedule = if !has_date {
            None
        } else {
            let parsed_date = match date_str.get_untracked().parse::<CivilDate>() {
                Ok(d) => d,
                Err(_) => {
                    set_error.set(Some("请选择有效日期".to_string()));
                    return;
                }
            };
            if time_enabled.get_untracked() {
                let Some(start_ts) = build_timestamp(parsed_date, &start_time.get_untracked(), &tz)
                else {
                    set_error.set(Some("请选择有效时间".to_string()));
                    return;
                };
                if cur_kind == ItemKind::Event {
                    let Some(end_ts) =
                        build_timestamp(parsed_date, &end_time.get_untracked(), &tz)
                    else {
                        set_error.set(Some("请选择有效结束时间".to_string()));
                        return;
                    };
                    if end_ts <= start_ts {
                        set_error.set(Some("结束时间必须晚于开始时间".to_string()));
                        return;
                    }
                    Some(Schedule::TimeRange {
                        start: start_ts,
                        end: end_ts,
                        tz: Some(tz.clone()),
                    })
                } else {
                    Some(Schedule::Datetime {
                        at: start_ts,
                        tz: Some(tz.clone()),
                    })
                }
            } else {
                Some(Schedule::Date { date: parsed_date })
            }
        };

        let reminders = match reminder_opt.get_untracked().as_str() {
            "none" => Some(vec![]),
            "default" => None,
            "0" => Some(vec![NewReminder {
                id: None,
                trigger: Trigger::Before { minutes: 0 },
            }]),
            "10" => Some(vec![NewReminder {
                id: None,
                trigger: Trigger::Before { minutes: 10 },
            }]),
            "15" => Some(vec![NewReminder {
                id: None,
                trigger: Trigger::Before { minutes: 15 },
            }]),
            "30" => Some(vec![NewReminder {
                id: None,
                trigger: Trigger::Before { minutes: 30 },
            }]),
            "60" => Some(vec![NewReminder {
                id: None,
                trigger: Trigger::Before { minutes: 60 },
            }]),
            "1440" => Some(vec![NewReminder {
                id: None,
                trigger: Trigger::Before { minutes: 1440 },
            }]),
            _ => None,
        };

        let tags: Vec<String> = tags_text
            .get_untracked()
            .split([',', '，'])
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        let input = NewItem {
            kind: cur_kind,
            title: title.get_untracked().trim().to_string(),
            notes: notes.get_untracked(),
            schedule,
            reminders,
            priority: priority.get_untracked(),
            tags,
        };

        if let Err(err) = validate_new_item(&input) {
            set_error.set(Some(err.message));
            return;
        }

        set_error.set(None);
        set_submitting.set(true);
        let b = backend_sv.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            match b.create_item(input).await {
                Ok(created) => {
                    store.upsert_item(created);
                    set_submitting.set(false);
                    on_close.run(());
                }
                Err(err) => {
                    set_submitting.set(false);
                    set_error.set(Some(err.to_string()));
                }
            }
        });
    };

    view! {
        <div class="sheet-page" role="dialog" aria-modal="true" aria-label="新提醒事项">
            <header class="sheet-header">
                <button
                    type="button"
                    class="sheet-text-btn"
                    on:click=move |_| on_close.run(())
                >
                    "取消"
                </button>
                <h2 class="sheet-title">"新提醒事项"</h2>
                <button
                    type="button"
                    class="sheet-text-btn sheet-text-btn-primary"
                    disabled=move || !can_submit.get()
                    on:click=handle_submit
                >
                    {move || if submitting.get() { "添加中" } else { "添加" }}
                </button>
            </header>

            <div class="sheet-body">
                // Card 1: 标题 + 备注
                <section class="form-card">
                    <input
                        class="form-plain-input"
                        type="text"
                        placeholder="标题"
                        autofocus=true
                        prop:value=move || title.get()
                        on:input=move |ev| set_title.set(event_target_value(&ev))
                    />
                    <div class="form-divider"></div>
                    <textarea
                        class="form-plain-textarea"
                        rows=3
                        placeholder="备注"
                        prop:value=move || notes.get()
                        on:input=move |ev| set_notes.set(event_target_value(&ev))
                    ></textarea>
                </section>

                // Card 2: 类型 / 日期 / 时间 / 提醒
                <section class="form-card">
                    <div class="form-row">
                        <span class="form-row-label">"类型"</span>
                        <div class="segmented" role="radiogroup" aria-label="条目类型">
                            <button
                                type="button"
                                class="segmented-item"
                                data-active=move || if kind.get() == ItemKind::Todo { "true" } else { "false" }
                                on:click=move |_| set_kind.set(ItemKind::Todo)
                            >
                                "待办"
                            </button>
                            <button
                                type="button"
                                class="segmented-item"
                                data-active=move || if kind.get() == ItemKind::Event { "true" } else { "false" }
                                on:click=move |_| {
                                    set_kind.set(ItemKind::Event);
                                    set_date_enabled.set(true);
                                }
                            >
                                "日程"
                            </button>
                        </div>
                    </div>

                    <div class="form-divider"></div>

                    <div class="form-row">
                        <span class="form-row-label">"日期"</span>
                        <label class="ios-switch">
                            <input
                                type="checkbox"
                                prop:checked=move || date_enabled.get()
                                disabled=move || kind.get() == ItemKind::Event
                                on:change=move |ev| {
                                    let on = event_target_checked(&ev);
                                    set_date_enabled.set(on);
                                    if !on {
                                        set_time_enabled.set(false);
                                    }
                                }
                            />
                            <span class="ios-switch-track"></span>
                        </label>
                    </div>
                    <Show when=move || date_enabled.get()>
                        <div class="form-subrow">
                            <input
                                class="dtd-input"
                                type="date"
                                prop:value=move || date_str.get()
                                on:change=move |ev| set_date_str.set(event_target_value(&ev))
                            />
                        </div>
                    </Show>

                    <div class="form-divider"></div>

                    <div class="form-row">
                        <span class="form-row-label">"时间"</span>
                        <label class="ios-switch">
                            <input
                                type="checkbox"
                                prop:checked=move || time_enabled.get()
                                on:change=move |ev| {
                                    let on = event_target_checked(&ev);
                                    set_time_enabled.set(on);
                                    if on {
                                        set_date_enabled.set(true);
                                    }
                                }
                            />
                            <span class="ios-switch-track"></span>
                        </label>
                    </div>
                    <Show when=move || time_enabled.get()>
                        <div class="form-subrow form-time-pair">
                            <input
                                class="dtd-input"
                                type="time"
                                prop:value=move || start_time.get()
                                on:change=move |ev| set_start_time.set(event_target_value(&ev))
                            />
                            <Show when=move || kind.get() == ItemKind::Event>
                                <span class="form-time-sep">"–"</span>
                                <input
                                    class="dtd-input"
                                    type="time"
                                    prop:value=move || end_time.get()
                                    on:change=move |ev| set_end_time.set(event_target_value(&ev))
                                />
                            </Show>
                        </div>
                    </Show>

                    <div class="form-divider"></div>

                    <div class="form-row">
                        <span class="form-row-label">"提醒"</span>
                        <select
                            class="form-inline-select"
                            disabled=move || !date_enabled.get()
                            prop:value=move || reminder_opt.get()
                            on:change=move |ev| set_reminder_opt.set(event_target_value(&ev))
                        >
                            <option value="default">"默认"</option>
                            <option value="none">"不提醒"</option>
                            <option value="0">"准时"</option>
                            <option value="10">"提前 10 分钟"</option>
                            <option value="15">"提前 15 分钟"</option>
                            <option value="30">"提前 30 分钟"</option>
                            <option value="60">"提前 1 小时"</option>
                            <option value="1440">"提前 1 天"</option>
                        </select>
                    </div>
                </section>

                // Card 3: 优先级 / 标签
                <section class="form-card">
                    <div class="form-row">
                        <span class="form-row-label">"优先级"</span>
                        <select
                            class="form-inline-select"
                            prop:value=move || priority.get().0.to_string()
                            on:change=move |ev| {
                                let v: u8 = event_target_value(&ev).parse().unwrap_or(0);
                                set_priority.set(Priority(v.min(3)));
                            }
                        >
                            <option value="0">"无"</option>
                            <option value="1">"低"</option>
                            <option value="2">"中"</option>
                            <option value="3">"高"</option>
                        </select>
                    </div>

                    <div class="form-divider"></div>

                    <div class="form-row">
                        <span class="form-row-label">"标签"</span>
                        <input
                            class="form-inline-input"
                            type="text"
                            placeholder="可选，逗号分隔"
                            prop:value=move || tags_text.get()
                            on:input=move |ev| set_tags_text.set(event_target_value(&ev))
                        />
                    </div>
                </section>

                <Show when=move || error.get().is_some()>
                    <div class="dtd-editor-error" role="alert">
                        {move || error.get().unwrap_or_default()}
                    </div>
                </Show>
            </div>
        </div>
    }
}
