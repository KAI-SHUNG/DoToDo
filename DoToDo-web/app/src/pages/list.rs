use crate::backend::HttpBackend;
use crate::store::AppStore;
use dotodo_protocol::{
    CivilDate, Item, ItemId, ItemKind, ItemStatus, PatchItem, Timestamp, TzName, View,
    filter_view, is_overdue, sort_items,
};
use dotodo_ui::{
    Backend, Card, ConnDot, ItemEditor, TodoCheck,
    format::format_schedule,
    icons::{IconBell, IconSettings},
};
use leptos::prelude::*;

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
    on_select: Callback<ItemId>,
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

    view! {
        <div
            class="clean-row"
            data-done=if done { "true" } else { "false" }
            on:click=move |_| on_select.run(id)
        >
            <div class="clean-row-lead">
                {if is_event {
                    view! { <span class="dtd-row-event-bar" aria-hidden="true"></span> }.into_any()
                } else {
                    view! {
                        <TodoCheck
                            checked=Signal::derive(move || done)
                            on_toggle=Callback::new(move |next| on_toggle.run((id, next)))
                        />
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
    }
}

#[component]
pub fn ListPage(
    backend: HttpBackend,
    store: AppStore,
    on_open_new: Callback<()>,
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
            match res {
                Ok(item) => {
                    store.upsert_item(item);
                    if done {
                        store.toast.set(Some("已完成".to_string()));
                    }
                }
                Err(err) => store.toast.set(Some(err.to_string())),
            }
        });
    });

    let on_select = Callback::new(move |id: ItemId| {
        store.selected_id.set(Some(id));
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
                // Desktop action header: opens dedicated NewItemPage
                <div class="desktop-action-bar">
                    <button
                        type="button"
                        class="new-reminder-trigger"
                        on:click=move |_| on_open_new.run(())
                    >
                        <span class="plus-circle" aria-hidden="true">"+"</span>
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
                                                        <CleanItemRow item=item today=today now=now tz=tz.clone() on_toggle=on_toggle on_select=on_select />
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
                                                        <CleanItemRow item=item today=today now=now tz=tz.clone() on_toggle=on_toggle on_select=on_select />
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
                                                        <CleanItemRow item=item today=today now=now tz=tz.clone() on_toggle=on_toggle on_select=on_select />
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
                                                        <CleanItemRow item=item today=today now=now tz=tz.clone() on_toggle=on_toggle on_select=on_select />
                                                    })
                                                    .collect_view()}
                                            </details>
                                        }
                                    })}
                                </div>
                            }
                            .into_any();
                        }

                        // Other views: flat two-line list
                        view! {
                            <div class="clean-list">
                                {items
                                    .into_iter()
                                    .map(|item| view! {
                                        <CleanItemRow item=item today=today now=now tz=tz.clone() on_toggle=on_toggle on_select=on_select />
                                    })
                                    .collect_view()}
                            </div>
                        }
                        .into_any()
                    }}
                </Card>
            </main>
        </div>

        // Mobile fixed bottom bar: ⊕ 新提醒事项 (no "添加列表" button)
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

        // Item detail drawer / sheet
        <Show when=move || store.selected_id.get().is_some()>
            {move || {
                let id = store.selected_id.get()?;
                let item = store.items.get().get(&id).cloned()?;
                let ver = item.version;

                Some(view! {
                    <div class="web-drawer-backdrop" on:click=move |_| store.selected_id.set(None)>
                        <div class="web-drawer" on:click=|ev| ev.stop_propagation()>
                            <ItemEditor
                                item=item
                                today=Signal::derive(move || store.today.get())
                                tz=Signal::derive(move || store.tz.get())
                                on_save=Callback::new(move |patch: PatchItem| {
                                    let b = backend_sv.get_value();
                                    wasm_bindgen_futures::spawn_local(async move {
                                        match b.patch_item(id, patch, ver).await {
                                            Ok(updated) => {
                                                store.upsert_item(updated);
                                                store.selected_id.set(None);
                                            }
                                            Err(err) => store.toast.set(Some(err.to_string())),
                                        }
                                    });
                                })
                                on_delete=Callback::new(move |_| {
                                    let b = backend_sv.get_value();
                                    wasm_bindgen_futures::spawn_local(async move {
                                        match b.delete_item(id).await {
                                            Ok(()) => {
                                                store.items.update(|m| { m.remove(&id); });
                                                store.selected_id.set(None);
                                                store.toast.set(Some("已移入回收站".to_string()));
                                            }
                                            Err(err) => store.toast.set(Some(err.to_string())),
                                        }
                                    });
                                })
                                on_close=Callback::new(move |_| store.selected_id.set(None))
                            />
                        </div>
                    </div>
                })
            }}
        </Show>
    }
}
