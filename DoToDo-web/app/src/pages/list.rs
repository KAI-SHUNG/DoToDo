use crate::backend::HttpBackend;
use crate::store::AppStore;
use dotodo_protocol::{
    CivilDate, Item, ItemId, ItemKind, ItemStatus, Timestamp, TzName, View, filter_view,
    is_overdue, sort_items,
};
use dotodo_ui::{
    Backend, Card, ConnDot,
    format::format_schedule,
    icons::{IconBell, IconSettings},
};
use leptos::prelude::*;
use std::time::Duration;

fn view_title(view: View) -> &'static str {
    match view {
        View::Today => "今天",
        View::Upcoming => "即将到来",
        View::Inbox => "收件箱",
        View::All => "全部",
        View::Done => "已完成",
        View::Trash => "回收站",
    }
}

fn view_short_title(view: View) -> &'static str {
    match view {
        View::Today => "今天",
        View::Upcoming => "即将",
        View::Inbox => "收件箱",
        View::All => "全部",
        View::Done => "已完成",
        View::Trash => "回收站",
    }
}

#[component]
fn CleanItemRow(
    item: Item,
    today: CivilDate,
    now: Timestamp,
    tz: TzName,
    on_toggle: Callback<(ItemId, bool)>,
    on_edit: Callback<Item>,
    on_delete: Callback<ItemId>,
) -> impl IntoView {
    let id = item.id;
    let done = item.status == ItemStatus::Done;
    let is_event = item.kind == ItemKind::Event;
    let overdue = is_overdue(&item, today, now);
    let has_reminders = !item.reminders.is_empty();
    let schedule_label = item
        .schedule
        .as_ref()
        .map(|s| format_schedule(s, today, &tz));
    let tags = item.tags.clone();
    let title = item.title.clone();
    let has_sub = schedule_label.is_some() || has_reminders || !tags.is_empty();
    let item_sv = StoredValue::new(item);

    // 3-second iOS Reminders pending-complete state (concentric blue circle, tap again to cancel)
    let (pending_done, set_pending_done) = signal(false);
    let (pending_gen, set_pending_gen) = signal(0u64);

    let on_circle_click = move |ev: web_sys::MouseEvent| {
        ev.stop_propagation();
        if done {
            on_toggle.run((id, false));
            return;
        }
        if pending_done.get_untracked() {
            // Cancelled within 3s window
            set_pending_gen.update(|g| *g = g.wrapping_add(1));
            set_pending_done.set(false);
        } else {
            let next_gen = pending_gen.get_untracked().wrapping_add(1);
            set_pending_gen.set(next_gen);
            set_pending_done.set(true);
            set_timeout(
                move || {
                    if pending_gen.get_untracked() == next_gen && pending_done.get_untracked() {
                        set_pending_done.set(false);
                        on_toggle.run((id, true));
                    }
                },
                Duration::from_secs(3),
            );
        }
    };

    // Two-stage left-swipe state
    let wrap_ref = NodeRef::<leptos::html::Div>::new();
    let (offset_x, set_offset_x) = signal(0.0f64);
    let (dragging, set_dragging) = signal(false);
    let (full_armed, set_full_armed) = signal(false);
    let (touch_start, set_touch_start) = signal(Option::<(f64, f64, f64, f64)>::None); // (x, y, base_offset, width)

    let on_touchstart = move |ev: web_sys::TouchEvent| {
        if let Some(t) = ev.touches().get(0) {
            let width = wrap_ref
                .get()
                .map(|el| el.get_bounding_client_rect().width())
                .unwrap_or(320.0)
                .max(160.0);
            set_touch_start.set(Some((
                t.client_x() as f64,
                t.client_y() as f64,
                offset_x.get_untracked(),
                width,
            )));
            set_dragging.set(true);
        }
    };

    let on_touchmove = move |ev: web_sys::TouchEvent| {
        let Some((sx, sy, base, width)) = touch_start.get_untracked() else {
            return;
        };
        let Some(t) = ev.touches().get(0) else {
            return;
        };
        let dx = t.client_x() as f64 - sx;
        let dy = t.client_y() as f64 - sy;
        // Ignore vertical scroll gestures
        if dy.abs() > dx.abs() && base == 0.0 && dx.abs() < 12.0 {
            return;
        }
        let next = (base + dx).clamp(-width, 0.0);
        set_offset_x.set(next);
        set_full_armed.set(next.abs() > width * 0.55);
    };

    let on_touchend = move |_ev: web_sys::TouchEvent| {
        set_dragging.set(false);
        let Some((_, _, _, width)) = touch_start.get_untracked() else {
            return;
        };
        set_touch_start.set(None);
        let cur = offset_x.get_untracked();
        if cur.abs() > width * 0.55 {
            // Stage 2: release past threshold -> delete immediately
            set_offset_x.set(-width);
            set_full_armed.set(false);
            on_delete.run(id);
        } else if cur < -40.0 {
            // Stage 1: snap open at -76px to reveal red Delete button
            set_offset_x.set(-76.0);
            set_full_armed.set(false);
        } else {
            set_offset_x.set(0.0);
            set_full_armed.set(false);
        }
    };

    let fg_style = move || {
        let x = offset_x.get();
        let trans = if dragging.get() {
            "none"
        } else {
            "transform 180ms cubic-bezier(.2,.8,.2,1)"
        };
        format!("transform: translateX({x:.1}px); transition: {trans};")
    };

    let del_style = move || {
        let w = offset_x.get().abs().max(76.0);
        if full_armed.get() {
            "width: 100%;".to_string()
        } else {
            format!("width: {w:.1}px;")
        }
    };

    view! {
        <div class="swipe-row-wrap" node_ref=wrap_ref>
            <div class="swipe-delete-bg" style=del_style>
                <button
                    type="button"
                    class="swipe-delete-btn"
                    on:click=move |ev| {
                        ev.stop_propagation();
                        set_offset_x.set(0.0);
                        on_delete.run(id);
                    }
                >
                    "删除"
                </button>
            </div>

            <div
                class="clean-row swipe-row-fg"
                data-done=move || if done || pending_done.get() { "true" } else { "false" }
                style=fg_style
                on:touchstart=on_touchstart
                on:touchmove=on_touchmove
                on:touchend=on_touchend
                on:click=move |_| {
                    if offset_x.get_untracked() < -10.0 {
                        set_offset_x.set(0.0);
                    } else {
                        on_edit.run(item_sv.get_value());
                    }
                }
            >
                <div class="clean-row-lead">
                    {if is_event {
                        view! { <span class="dtd-row-event-bar" aria-hidden="true"></span> }.into_any()
                    } else {
                        view! {
                            <button
                                type="button"
                                class="ios-check"
                                role="checkbox"
                                aria-checked=move || if done || pending_done.get() { "true" } else { "false" }
                                data-checked=move || if done || pending_done.get() { "true" } else { "false" }
                                on:click=on_circle_click
                            >
                                <span class="ios-check-dot" aria-hidden="true"></span>
                            </button>
                        }
                        .into_any()
                    }}
                </div>

                <div class="clean-row-body">
                    <div class="clean-row-title">{title}</div>
                    {has_sub.then(|| {
                        let date_cls = if overdue {
                            "clean-row-date is-overdue"
                        } else {
                            "clean-row-date"
                        };
                        view! {
                            <div class="clean-row-sub">
                                {schedule_label.map(|label| view! { <span class=date_cls>{label}</span> })}
                                {has_reminders.then(|| view! {
                                    <span class="clean-row-bell" aria-label="有提醒">
                                        <IconBell size=13 />
                                    </span>
                                })}
                                {tags
                                    .into_iter()
                                    .map(|t| view! { <span class="clean-row-tag">{format!("#{t}")}</span> })
                                    .collect_view()}
                            </div>
                        }
                    })}
                </div>
            </div>
        </div>
    }
}

#[component]
pub fn ListPage(
    backend: HttpBackend,
    store: AppStore,
    on_open_new: Callback<()>,
    on_open_edit: Callback<Item>,
    on_open_settings: Callback<()>,
) -> impl IntoView {
    let all_items = Memo::new(move |_| store.items.get().into_values().collect::<Vec<Item>>());

    let visible_items = Memo::new(move |_| {
        let all = all_items.get();
        let view = store.active_view.get();
        let today = store.today.get();
        let tz = store.tz.get();
        let mut filtered: Vec<Item> = filter_view(&all, view, today, &tz, 7)
            .into_iter()
            .cloned()
            .collect();
        sort_items(&mut filtered, view, today, Timestamp::now(), &tz);
        filtered
    });

    let view_count = move |v: View| -> usize {
        let all = all_items.get();
        filter_view(&all, v, store.today.get(), &store.tz.get(), 7)
            .into_iter()
            .filter(|i| v == View::Done || v == View::Trash || i.status == ItemStatus::Open)
            .count()
    };

    let backend_sv = StoredValue::new(backend);

    let on_toggle = Callback::new(move |(id, done): (ItemId, bool)| {
        let b = backend_sv.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            let res = if done {
                b.complete_item(id).await
            } else {
                b.reopen_item(id).await
            };
            if let Ok(item) = res {
                store.upsert_item(item);
            }
        });
    });

    let on_delete = Callback::new(move |id: ItemId| {
        let b = backend_sv.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            if b.delete_item(id).await.is_ok() {
                store.items.update(|m| {
                    m.remove(&id);
                });
                store.save_snapshot();
            }
        });
    });

    let desktop_views = [
        View::Today,
        View::Upcoming,
        View::Inbox,
        View::All,
        View::Done,
        View::Trash,
    ];
    let mobile_views = [View::Today, View::Upcoming, View::Inbox, View::All];

    view! {
        // Mobile flat underline tab bar (NO capsules, NO boxes)
        <nav class="mobile-tabbar" aria-label="视图切换">
            <div class="mobile-tabs">
                {mobile_views
                    .into_iter()
                    .map(|v| {
                        view! {
                            <button
                                type="button"
                                class="mobile-tab"
                                data-active=move || if store.active_view.get() == v { "true" } else { "false" }
                                on:click=move |_| store.active_view.set(v)
                            >
                                {view_short_title(v)}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            <button
                type="button"
                class="mobile-settings-btn"
                aria-label="设置"
                on:click=move |_| on_open_settings.run(())
            >
                <IconSettings size=18 />
            </button>
        </nav>

        <div class="web-layout">
            // Desktop left sidebar card
            <Card class="web-sidebar-card">
                <nav class="web-sidebar" aria-label="主导航">
                    {desktop_views
                        .into_iter()
                        .map(|v| {
                            view! {
                                <button
                                    type="button"
                                    class="web-nav-btn"
                                    data-active=move || if store.active_view.get() == v { "true" } else { "false" }
                                    on:click=move |_| store.active_view.set(v)
                                >
                                    <span>{view_title(v)}</span>
                                    <span class="web-nav-count">{move || {
                                        let c = view_count(v);
                                        if c > 0 { c.to_string() } else { String::new() }
                                    }}</span>
                                </button>
                            }
                        })
                        .collect_view()}
                </nav>
            </Card>

            <main class="web-main">
                // Desktop action bar: opens unified ItemFormPage
                <div class="desktop-action-bar">
                    <button
                        type="button"
                        class="new-reminder-trigger"
                        on:click=move |_| on_open_new.run(())
                    >
                        <span class="plus-circle" aria-hidden="true">
                            <svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 24 24"
                                 fill="none" stroke="currentColor" stroke-width="2.6"
                                 stroke-linecap="round" stroke-linejoin="round">
                                <path d="M5 12h14"/><path d="M12 5v14"/>
                            </svg>
                        </span>
                        <span>"新提醒事项"</span>
                    </button>
                    <ConnDot state=Signal::derive(move || store.conn.get()) />
                </div>

                <Card class="list-card">
                    <div class="list-card-header">
                        <strong class="list-card-title">{move || view_title(store.active_view.get())}</strong>
                        <span class="mobile-conn-only">
                            <ConnDot state=Signal::derive(move || store.conn.get()) />
                        </span>
                    </div>

                    {move || {
                        let items = visible_items.get();
                        let view = store.active_view.get();
                        let today = store.today.get();
                        let tz = store.tz.get();
                        let now = Timestamp::now();

                        if items.is_empty() {
                            return view! {
                                <div class="dtd-empty">"暂无事项，点击「新提醒事项」添加"</div>
                            }
                            .into_any();
                        }

                        if view == View::Today {
                            let overdue_list: Vec<Item> = items
                                .iter()
                                .filter(|i| i.status == ItemStatus::Open && is_overdue(i, today, now))
                                .cloned()
                                .collect();
                            let event_list: Vec<Item> = items
                                .iter()
                                .filter(|i| i.status == ItemStatus::Open && i.kind == ItemKind::Event)
                                .cloned()
                                .collect();
                            let todo_list: Vec<Item> = items
                                .iter()
                                .filter(|i| {
                                    i.status == ItemStatus::Open
                                        && i.kind == ItemKind::Todo
                                        && !is_overdue(i, today, now)
                                })
                                .cloned()
                                .collect();
                            let done_list: Vec<Item> = items
                                .iter()
                                .filter(|i| i.status == ItemStatus::Done)
                                .cloned()
                                .collect();

                            return view! {
                                <div class="clean-list">
                                    {(!overdue_list.is_empty()).then(|| {
                                        let cnt = overdue_list.len();
                                        view! {
                                            <div class="list-section">
                                                <div class="list-section-title is-overdue">{format!("已逾期 ({cnt})")}</div>
                                                {overdue_list
                                                    .into_iter()
                                                    .map(|item| view! {
                                                        <CleanItemRow item=item today=today now=now tz=tz.clone() on_toggle=on_toggle on_edit=on_open_edit on_delete=on_delete />
                                                    })
                                                    .collect_view()}
                                            </div>
                                        }
                                    })}

                                    {(!event_list.is_empty()).then(|| {
                                        let cnt = event_list.len();
                                        view! {
                                            <div class="list-section">
                                                <div class="list-section-title">{format!("日程 ({cnt})")}</div>
                                                {event_list
                                                    .into_iter()
                                                    .map(|item| view! {
                                                        <CleanItemRow item=item today=today now=now tz=tz.clone() on_toggle=on_toggle on_edit=on_open_edit on_delete=on_delete />
                                                    })
                                                    .collect_view()}
                                            </div>
                                        }
                                    })}

                                    {(!todo_list.is_empty()).then(|| {
                                        let cnt = todo_list.len();
                                        view! {
                                            <div class="list-section">
                                                <div class="list-section-title">{format!("待办 ({cnt})")}</div>
                                                {todo_list
                                                    .into_iter()
                                                    .map(|item| view! {
                                                        <CleanItemRow item=item today=today now=now tz=tz.clone() on_toggle=on_toggle on_edit=on_open_edit on_delete=on_delete />
                                                    })
                                                    .collect_view()}
                                            </div>
                                        }
                                    })}

                                    {(!done_list.is_empty()).then(|| {
                                        let cnt = done_list.len();
                                        view! {
                                            <details class="dtd-done-group">
                                                <summary>{format!("今天已完成 ({cnt})")}</summary>
                                                {done_list
                                                    .into_iter()
                                                    .map(|item| view! {
                                                        <CleanItemRow item=item today=today now=now tz=tz.clone() on_toggle=on_toggle on_edit=on_open_edit on_delete=on_delete />
                                                    })
                                                    .collect_view()}
                                            </details>
                                        }
                                    })}
                                </div>
                            }
                            .into_any();
                        }

                        view! {
                            <div class="clean-list">
                                {items
                                    .into_iter()
                                    .map(|item| view! {
                                        <CleanItemRow item=item today=today now=now tz=tz.clone() on_toggle=on_toggle on_edit=on_open_edit on_delete=on_delete />
                                    })
                                    .collect_view()}
                            </div>
                        }
                        .into_any()
                    }}
                </Card>
            </main>
        </div>

        // Mobile fixed bottom bar: ⊕ 新提醒事项
        <footer class="mobile-bottom-bar">
            <button
                type="button"
                class="new-reminder-trigger"
                on:click=move |_| on_open_new.run(())
            >
                <span class="plus-circle" aria-hidden="true">"+"</span>
                <span>"新提醒事项"</span>
            </button>
        </footer>
    }
}
