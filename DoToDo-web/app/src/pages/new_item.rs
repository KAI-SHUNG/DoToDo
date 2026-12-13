use crate::backend::HttpBackend;
use crate::store::{AppStore, UndoAction};
use dotodo_protocol::{
    CivilDate, Item, ItemKind, NewItem, NewReminder, PatchItem, Priority, Schedule, Timestamp,
    Trigger, TzName, View, validate_new_item, validate_patch_item,
};
use dotodo_ui::{
    Backend,
    format::{format_hm, format_relative_date},
};
use jiff::civil::{Date, DateTime, Time, Weekday};
use jiff::tz::TimeZone;
use leptos::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveDrawer {
    Date,
    Time,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TimeSlot {
    Start,
    End,
}

const WHEEL_ITEM_H: f64 = 40.0;

fn parse_hm_pair(hhmm: &str) -> (u8, u8) {
    if let Some((h, m)) = hhmm.split_once(':') {
        let hv = h.parse::<u8>().unwrap_or(9).min(23);
        let mv = m.parse::<u8>().unwrap_or(0).min(59);
        return (hv, mv);
    }
    (9, 0)
}

#[component]
fn IosTimeWheel(
    #[prop(into)] value: Signal<String>,
    on_change: Callback<String>,
) -> impl IntoView {
    let hour_ref = NodeRef::<leptos::html::Div>::new();
    let min_ref = NodeRef::<leptos::html::Div>::new();

    // Sync wheel scroll positions whenever `value` changes externally (e.g. switching Start/End)
    Effect::new(move |_| {
        let (h, m) = parse_hm_pair(&value.get());
        if let Some(el) = hour_ref.get() {
            let target = (h as f64) * WHEEL_ITEM_H;
            if ((el.scroll_top() as f64) - target).abs() > 2.0 {
                el.set_scroll_top(target as i32);
            }
        }
        if let Some(el) = min_ref.get() {
            let target = (m as f64) * WHEEL_ITEM_H;
            if ((el.scroll_top() as f64) - target).abs() > 2.0 {
                el.set_scroll_top(target as i32);
            }
        }
    });

    let on_hour_scroll = move |_| {
        if let Some(el) = hour_ref.get() {
            let idx = ((el.scroll_top() as f64) / WHEEL_ITEM_H)
                .round()
                .clamp(0.0, 23.0) as u8;
            let (cur_h, cur_m) = parse_hm_pair(&value.get_untracked());
            if idx != cur_h {
                on_change.run(format!("{idx:02}:{cur_m:02}"));
            }
        }
    };

    let on_min_scroll = move |_| {
        if let Some(el) = min_ref.get() {
            let idx = ((el.scroll_top() as f64) / WHEEL_ITEM_H)
                .round()
                .clamp(0.0, 59.0) as u8;
            let (cur_h, cur_m) = parse_hm_pair(&value.get_untracked());
            if idx != cur_m {
                on_change.run(format!("{cur_h:02}:{idx:02}"));
            }
        }
    };

    view! {
        <div class="ios-wheel-wrap">
            <div class="ios-wheel-highlight" aria-hidden="true"></div>
            <div
                class="ios-wheel-col"
                node_ref=hour_ref
                on:scroll=on_hour_scroll
                aria-label="小时"
            >
                {(0u8..24)
                    .map(|h| {
                        let is_sel = move || parse_hm_pair(&value.get()).0 == h;
                        view! {
                            <button
                                type="button"
                                class=move || if is_sel() { "ios-wheel-item is-selected" } else { "ios-wheel-item" }
                                on:click=move |_| {
                                    let (_, cur_m) = parse_hm_pair(&value.get_untracked());
                                    on_change.run(format!("{h:02}:{cur_m:02}"));
                                    if let Some(el) = hour_ref.get() {
                                        el.set_scroll_top(((h as f64) * WHEEL_ITEM_H) as i32);
                                    }
                                }
                            >
                                {format!("{h:02}")}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            <span class="ios-wheel-colon" aria-hidden="true">":"</span>
            <div
                class="ios-wheel-col"
                node_ref=min_ref
                on:scroll=on_min_scroll
                aria-label="分钟"
            >
                {(0u8..60)
                    .map(|m| {
                        let is_sel = move || parse_hm_pair(&value.get()).1 == m;
                        view! {
                            <button
                                type="button"
                                class=move || if is_sel() { "ios-wheel-item is-selected" } else { "ios-wheel-item" }
                                on:click=move |_| {
                                    let (cur_h, _) = parse_hm_pair(&value.get_untracked());
                                    on_change.run(format!("{cur_h:02}:{m:02}"));
                                    if let Some(el) = min_ref.get() {
                                        el.set_scroll_top(((m as f64) * WHEEL_ITEM_H) as i32);
                                    }
                                }
                            >
                                {format!("{m:02}")}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
        </div>
    }
}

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

fn weekday_sunday_zero(w: Weekday) -> usize {
    match w {
        Weekday::Sunday => 0,
        Weekday::Monday => 1,
        Weekday::Tuesday => 2,
        Weekday::Wednesday => 3,
        Weekday::Thursday => 4,
        Weekday::Friday => 5,
        Weekday::Saturday => 6,
    }
}

fn shift_month(year: i16, month: i8, delta: i8) -> (i16, i8) {
    let total = (year as i32) * 12 + (month as i32 - 1) + (delta as i32);
    let new_year = (total.div_euclid(12)) as i16;
    let new_month = (total.rem_euclid(12) + 1) as i8;
    (new_year, new_month)
}

fn reminder_option_from_item(item: &Item) -> String {
    if item.reminders.is_empty() {
        return "none".to_string();
    }
    match item.reminders[0].trigger {
        Trigger::Before { minutes: 0 } => "0".to_string(),
        Trigger::Before { minutes: 10 } => "10".to_string(),
        Trigger::Before { minutes: 15 } => "15".to_string(),
        Trigger::Before { minutes: 30 } => "30".to_string(),
        Trigger::Before { minutes: 60 } => "60".to_string(),
        Trigger::Before { minutes: 1440 } => "1440".to_string(),
        _ => "default".to_string(),
    }
}

/// Unified Create / Edit page matching iOS Reminders flat layout (08-ui-design §3.3).
#[component]
pub fn ItemFormPage(
    backend: HttpBackend,
    store: AppStore,
    item: Option<Item>,
    on_close: Callback<()>,
) -> impl IntoView {
    let is_edit = item.is_some();
    let edit_meta = item
        .as_ref()
        .map(|it| (it.id, it.version, it.kind, it.schedule.clone()));
    let today_init = store.today.get_untracked();
    let tz_init = store.tz.get_untracked();

    // Initial field values from existing item (edit) or current view defaults (create)
    let (
        init_title,
        init_notes,
        init_kind,
        init_date_on,
        init_date,
        init_time_on,
        init_start_t,
        init_end_t,
        init_rem,
        init_prio,
        init_tags,
    ) = if let Some(it) = &item {
        let (d_on, d_val, t_on, s_t, e_t) = match &it.schedule {
            None => (false, today_init, false, "09:00".to_string(), "10:00".to_string()),
            Some(Schedule::Date { date }) => (true, *date, false, "09:00".to_string(), "10:00".to_string()),
            Some(Schedule::DateRange { start, .. }) => (true, *start, false, "09:00".to_string(), "10:00".to_string()),
            Some(Schedule::Datetime { at, tz }) => {
                let z = tz.as_ref().unwrap_or(&tz_init);
                let hm = format_hm(*at, z);
                (true, at.to_civil_date(z), true, hm, "10:00".to_string())
            }
            Some(Schedule::TimeRange { start, end, tz }) => {
                let z = tz.as_ref().unwrap_or(&tz_init);
                (
                    true,
                    start.to_civil_date(z),
                    true,
                    format_hm(*start, z),
                    format_hm(*end, z),
                )
            }
        };
        (
            it.title.clone(),
            it.notes.clone(),
            it.kind,
            d_on,
            d_val,
            t_on,
            s_t,
            e_t,
            reminder_option_from_item(it),
            it.priority,
            it.tags.join(", "),
        )
    } else {
        let default_date_on = store.active_view.get_untracked() != View::Inbox;
        (
            String::new(),
            String::new(),
            ItemKind::Todo,
            default_date_on,
            today_init,
            false,
            "09:00".to_string(),
            "10:00".to_string(),
            "default".to_string(),
            Priority::NONE,
            String::new(),
        )
    };

    let title_ref = NodeRef::<leptos::html::Input>::new();
    if !is_edit {
        Effect::new(move |_| {
            if let Some(el) = title_ref.get() {
                let _ = el.focus();
            }
        });
    }

    let (title, set_title) = signal(init_title);
    let (notes, set_notes) = signal(init_notes);
    let (kind, set_kind) = signal(init_kind);
    let (date_enabled, set_date_enabled) = signal(init_date_on);
    let (selected_date, set_selected_date) = signal(init_date);
    let (cal_year, set_cal_year) = signal(init_date.year());
    let (cal_month, set_cal_month) = signal(init_date.month());
    let (time_enabled, set_time_enabled) = signal(init_time_on);
    let (start_time, set_start_time) = signal(init_start_t);
    let (end_time, set_end_time) = signal(init_end_t);
    let (time_slot, set_time_slot) = signal(TimeSlot::Start);
    let (drawer, set_drawer) = signal(Option::<ActiveDrawer>::None);
    let (reminder_opt, set_reminder_opt) = signal(init_rem);
    let (priority, set_priority) = signal(init_prio);
    let (tags_text, set_tags_text) = signal(init_tags);
    let (submitting, set_submitting) = signal(false);
    let (error, set_error) = signal(Option::<String>::None);

    let can_submit = Memo::new(move |_| !title.get().trim().is_empty() && !submitting.get());
    let backend_sv = StoredValue::new(backend);
    let edit_meta_sv = StoredValue::new(edit_meta);

    let handle_submit = move |_| {
        if !can_submit.get_untracked() {
            return;
        }
        let cur_kind = kind.get_untracked();
        let tz = store.tz.get_untracked();
        let has_date = date_enabled.get_untracked() || cur_kind == ItemKind::Event;
        let sel_date = selected_date.get_untracked();

        let schedule = if !has_date {
            None
        } else if time_enabled.get_untracked() {
            let Some(start_ts) = build_timestamp(sel_date, &start_time.get_untracked(), &tz) else {
                set_error.set(Some("请选择有效时间".to_string()));
                return;
            };
            if cur_kind == ItemKind::Event {
                let Some(end_ts) = build_timestamp(sel_date, &end_time.get_untracked(), &tz) else {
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
            Some(Schedule::Date { date: sel_date })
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

        if let Some((id, ver, orig_kind, orig_schedule)) = edit_meta_sv.get_value() {
            let patch = PatchItem {
                kind: Some(cur_kind),
                title: Some(title.get_untracked().trim().to_string()),
                notes: Some(notes.get_untracked()),
                schedule: Some(schedule),
                reminders,
                priority: Some(priority.get_untracked()),
                tags: Some(tags),
                status: None,
            };
            if let Err(err) = validate_patch_item(&patch, orig_kind, orig_schedule.as_ref()) {
                set_error.set(Some(err.message));
                return;
            }
            set_error.set(None);
            set_submitting.set(true);
            let b = backend_sv.get_value();
            wasm_bindgen_futures::spawn_local(async move {
                match b.patch_item(id, patch, ver).await {
                    Ok(updated) => {
                        store.upsert_item(updated);
                        set_submitting.set(false);
                        on_close.run(());
                    }
                    Err(err) => {
                        set_submitting.set(false);
                        set_error.set(Some(err.to_string()));
                    }
                }
            });
        } else {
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
        }
    };

    let handle_delete = move |_| {
        let Some((id, _, _, _)) = edit_meta_sv.get_value() else {
            return;
        };
        let b = backend_sv.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            match b.delete_item(id).await {
                Ok(()) => {
                    store.items.update(|m| {
                        m.remove(&id);
                    });
                    store.save_snapshot();
                    store.show_toast("已删除", Some(UndoAction::Restore(id)));
                    on_close.run(());
                }
                Err(err) => set_error.set(Some(err.to_string())),
            }
        });
    };

    let date_subtitle = move || {
        if !date_enabled.get() {
            return None;
        }
        Some(format_relative_date(selected_date.get(), store.today.get()))
    };

    let time_subtitle = move || {
        if !time_enabled.get() {
            return None;
        }
        if kind.get() == ItemKind::Event {
            Some(format!("{}–{}", start_time.get(), end_time.get()))
        } else {
            Some(start_time.get())
        }
    };

    view! {
        <div class="sheet-page" role="dialog" aria-modal="true" aria-label=if is_edit { "编辑事项" } else { "新提醒事项" }>
            <header class="sheet-header">
                <button
                    type="button"
                    class="sheet-text-btn"
                    on:click=move |_| on_close.run(())
                >
                    "取消"
                </button>
                <h2 class="sheet-title">{if is_edit { "编辑事项" } else { "新提醒事项" }}</h2>
                <button
                    type="button"
                    class="sheet-text-btn sheet-text-btn-primary"
                    disabled=move || !can_submit.get()
                    on:click=handle_submit
                >
                    {move || {
                        if submitting.get() {
                            if is_edit { "保存中" } else { "添加中" }
                        } else if is_edit {
                            "保存"
                        } else {
                            "添加"
                        }
                    }}
                </button>
            </header>

            <div class="sheet-body">
                // Card 1: 标题 + 备注
                <section class="form-card">
                    <input
                        node_ref=title_ref
                        class="form-plain-input"
                        type="text"
                        placeholder="标题"
                        autofocus=!is_edit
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

                // Card 2: 类型 / 日期(抽屉) / 时间(抽屉) / 提醒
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

                    // Date row: click row to expand/collapse inline calendar drawer
                    <div
                        class="form-row form-row-clickable"
                        on:click=move |_| {
                            if !date_enabled.get() {
                                set_date_enabled.set(true);
                                set_drawer.set(Some(ActiveDrawer::Date));
                            } else if drawer.get() == Some(ActiveDrawer::Date) {
                                set_drawer.set(None);
                            } else {
                                let d = selected_date.get();
                                set_cal_year.set(d.year());
                                set_cal_month.set(d.month());
                                set_drawer.set(Some(ActiveDrawer::Date));
                            }
                        }
                    >
                        <div class="form-row-lead">
                            <span class="form-row-icon" aria-hidden="true">
                                <svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 24 24"
                                     fill="none" stroke="currentColor" stroke-width="1.8"
                                     stroke-linecap="round" stroke-linejoin="round">
                                    <path d="M8 2v4"/><path d="M16 2v4"/>
                                    <rect width="18" height="18" x="3" y="4" rx="2"/>
                                    <path d="M3 10h18"/>
                                </svg>
                            </span>
                            <div class="form-row-stack">
                                <span class="form-row-label">"日期"</span>
                                {move || date_subtitle().map(|s| view! { <span class="form-row-value">{s}</span> })}
                            </div>
                        </div>
                        <label class="ios-switch" on:click=|ev| ev.stop_propagation()>
                            <input
                                type="checkbox"
                                prop:checked=move || date_enabled.get()
                                disabled=move || kind.get() == ItemKind::Event
                                on:change=move |ev| {
                                    let on = event_target_checked(&ev);
                                    set_date_enabled.set(on);
                                    if on {
                                        let d = selected_date.get();
                                        set_cal_year.set(d.year());
                                        set_cal_month.set(d.month());
                                        set_drawer.set(Some(ActiveDrawer::Date));
                                    } else {
                                        set_time_enabled.set(false);
                                        set_drawer.set(None);
                                    }
                                }
                            />
                            <span class="ios-switch-track"></span>
                        </label>
                    </div>

                    // Inline iOS-style calendar drawer
                    <Show when=move || date_enabled.get() && drawer.get() == Some(ActiveDrawer::Date)>
                        <div class="inline-calendar">
                            <div class="cal-header">
                                <span class="cal-month-label">
                                    {move || format!("{}年{}月", cal_year.get(), cal_month.get())}
                                </span>
                                <div class="cal-nav">
                                    <button
                                        type="button"
                                        class="cal-nav-btn"
                                        aria-label="上个月"
                                        on:click=move |_| {
                                            let (y, m) = shift_month(cal_year.get(), cal_month.get(), -1);
                                            set_cal_year.set(y);
                                            set_cal_month.set(m);
                                        }
                                    >
                                        "‹"
                                    </button>
                                    <button
                                        type="button"
                                        class="cal-nav-btn"
                                        aria-label="下个月"
                                        on:click=move |_| {
                                            let (y, m) = shift_month(cal_year.get(), cal_month.get(), 1);
                                            set_cal_year.set(y);
                                            set_cal_month.set(m);
                                        }
                                    >
                                        "›"
                                    </button>
                                </div>
                            </div>

                            <div class="cal-weekdays">
                                <span>"周日"</span>
                                <span>"周一"</span>
                                <span>"周二"</span>
                                <span>"周三"</span>
                                <span>"周四"</span>
                                <span>"周五"</span>
                                <span>"周六"</span>
                            </div>

                            <div class="cal-grid">
                                {move || {
                                    let y = cal_year.get();
                                    let m = cal_month.get();
                                    let sel = selected_date.get();
                                    let today = store.today.get();
                                    let Ok(first) = Date::new(y, m, 1) else {
                                        return Vec::new();
                                    };
                                    let leading = weekday_sunday_zero(first.weekday());
                                    let days_in_month = first.days_in_month();

                                    let mut cells = Vec::with_capacity(leading + days_in_month as usize);
                                    for _ in 0..leading {
                                        cells.push(view! { <span class="cal-cell-empty"></span> }.into_any());
                                    }
                                    for day in 1..=days_in_month {
                                        let Ok(d) = CivilDate::new(y, m, day) else {
                                            continue;
                                        };
                                        let is_sel = d == sel;
                                        let is_today = d == today;
                                        let cls = if is_sel {
                                            "cal-day is-selected"
                                        } else if is_today {
                                            "cal-day is-today"
                                        } else {
                                            "cal-day"
                                        };
                                        cells.push(
                                            view! {
                                                <button
                                                    type="button"
                                                    class=cls
                                                    on:click=move |_| set_selected_date.set(d)
                                                >
                                                    {day.to_string()}
                                                </button>
                                            }
                                            .into_any(),
                                        );
                                    }
                                    cells
                                }}
                            </div>
                        </div>
                    </Show>

                    <div class="form-divider"></div>

                    // Time row: click row to expand/collapse inline time drawer (collapses date drawer)
                    <div
                        class="form-row form-row-clickable"
                        on:click=move |_| {
                            if !time_enabled.get() {
                                set_date_enabled.set(true);
                                set_time_enabled.set(true);
                                set_drawer.set(Some(ActiveDrawer::Time));
                            } else if drawer.get() == Some(ActiveDrawer::Time) {
                                set_drawer.set(None);
                            } else {
                                set_drawer.set(Some(ActiveDrawer::Time));
                            }
                        }
                    >
                        <div class="form-row-lead">
                            <span class="form-row-icon" aria-hidden="true">
                                <svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 24 24"
                                     fill="none" stroke="currentColor" stroke-width="1.8"
                                     stroke-linecap="round" stroke-linejoin="round">
                                    <circle cx="12" cy="12" r="10"/>
                                    <polyline points="12 6 12 12 16 14"/>
                                </svg>
                            </span>
                            <div class="form-row-stack">
                                <span class="form-row-label">"时间"</span>
                                {move || time_subtitle().map(|s| view! { <span class="form-row-value">{s}</span> })}
                            </div>
                        </div>
                        <label class="ios-switch" on:click=|ev| ev.stop_propagation()>
                            <input
                                type="checkbox"
                                prop:checked=move || time_enabled.get()
                                on:change=move |ev| {
                                    let on = event_target_checked(&ev);
                                    set_time_enabled.set(on);
                                    if on {
                                        set_date_enabled.set(true);
                                        set_drawer.set(Some(ActiveDrawer::Time));
                                    } else if drawer.get() == Some(ActiveDrawer::Time) {
                                        set_drawer.set(None);
                                    }
                                }
                            />
                            <span class="ios-switch-track"></span>
                        </label>
                    </div>

                    // Inline iOS scroll-snap wheel time drawer
                    <Show when=move || time_enabled.get() && drawer.get() == Some(ActiveDrawer::Time)>
                        <div class="inline-time-drawer">
                            <Show when=move || kind.get() == ItemKind::Event>
                                <div class="wheel-slot-tabs">
                                    <button
                                        type="button"
                                        class="wheel-slot-tab"
                                        data-active=move || if time_slot.get() == TimeSlot::Start { "true" } else { "false" }
                                        on:click=move |_| set_time_slot.set(TimeSlot::Start)
                                    >
                                        {move || format!("开始 {}", start_time.get())}
                                    </button>
                                    <button
                                        type="button"
                                        class="wheel-slot-tab"
                                        data-active=move || if time_slot.get() == TimeSlot::End { "true" } else { "false" }
                                        on:click=move |_| set_time_slot.set(TimeSlot::End)
                                    >
                                        {move || format!("结束 {}", end_time.get())}
                                    </button>
                                </div>
                            </Show>
                            <IosTimeWheel
                                value=Signal::derive(move || {
                                    if kind.get() == ItemKind::Event && time_slot.get() == TimeSlot::End {
                                        end_time.get()
                                    } else {
                                        start_time.get()
                                    }
                                })
                                on_change=Callback::new(move |next: String| {
                                    if kind.get_untracked() == ItemKind::Event
                                        && time_slot.get_untracked() == TimeSlot::End
                                    {
                                        set_end_time.set(next);
                                    } else {
                                        set_start_time.set(next);
                                    }
                                })
                            />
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

                {is_edit.then(|| view! {
                    <section class="form-card">
                        <button
                            type="button"
                            class="form-danger-btn"
                            on:click=handle_delete
                        >
                            "删除此事项"
                        </button>
                    </section>
                })}

                <Show when=move || error.get().is_some()>
                    <div class="dtd-editor-error" role="alert">
                        {move || error.get().unwrap_or_default()}
                    </div>
                </Show>
            </div>
        </div>
    }
}
