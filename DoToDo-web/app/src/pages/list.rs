use crate::components::{DesktopSidebar, MobileBottomBar, MobileTabBar, SwipeToDeleteRow};
use crate::services::WebServices;
use crate::store::AppStore;
use crate::view_model::{TodayGroups, ViewCounts, view_title, visible_items_for_view};
use dotodo_protocol::{CivilDate, Item, ItemId, Timestamp, TzName, View};
use dotodo_ui::{Card, ConnDot, ItemRow, icons::IconPlus};
use leptos::prelude::*;

fn render_item_rows(
    items: Vec<Item>,
    today: CivilDate,
    now: Timestamp,
    tz: TzName,
    on_toggle: Callback<(ItemId, bool)>,
    on_edit: Callback<Item>,
    on_delete: Callback<ItemId>,
) -> impl IntoView {
    items
        .into_iter()
        .map(move |item| {
            let id = item.id;
            let tz = tz.clone();
            view! {
                <SwipeToDeleteRow on_delete=Callback::new(move |_| on_delete.run(id))>
                    <ItemRow
                        item=item
                        today=today
                        now=now
                        tz=tz
                        on_toggle=on_toggle
                        on_select=on_edit
                    />
                </SwipeToDeleteRow>
            }
        })
        .collect_view()
}

#[component]
pub fn ListPage(
    on_open_new: Callback<()>,
    on_open_edit: Callback<Item>,
    on_open_settings: Callback<()>,
) -> impl IntoView {
    let store = expect_context::<AppStore>();
    let services = expect_context::<WebServices>();
    let items_svc = StoredValue::new(services.items);

    let all_items = Memo::new(move |_| store.items.get().into_values().collect::<Vec<Item>>());

    let counts = Memo::new(move |_| {
        ViewCounts::compute(&all_items.get(), store.today.get(), &store.tz.get(), 7)
    });

    let visible_items = Memo::new(move |_| {
        visible_items_for_view(
            &all_items.get(),
            store.active_view.get(),
            store.today.get(),
            Timestamp::now(),
            &store.tz.get(),
        )
    });

    let on_toggle = Callback::new(move |(id, done): (ItemId, bool)| {
        let svc = items_svc.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            let _ = svc.toggle_complete(id, done).await;
        });
    });

    let on_delete = Callback::new(move |id: ItemId| {
        let svc = items_svc.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            let _ = svc.delete_item(id).await;
        });
    });

    let on_select_view = Callback::new(move |v: View| store.active_view.set(v));

    view! {
        <MobileTabBar
            active_view=Signal::derive(move || store.active_view.get())
            on_select_view=on_select_view
            on_open_settings=on_open_settings
        />

        <div class="web-layout">
            <DesktopSidebar
                active_view=Signal::derive(move || store.active_view.get())
                counts=Signal::derive(move || counts.get())
                on_select_view=on_select_view
            />

            <main class="web-main">
                <div class="desktop-action-bar">
                    <button
                        type="button"
                        class="new-reminder-trigger"
                        on:click=move |_| on_open_new.run(())
                    >
                        <span class="plus-circle" aria-hidden="true">
                            <IconPlus size=14 />
                        </span>
                        <span>"新提醒事项"</span>
                    </button>
                    <ConnDot state=Signal::derive(move || store.conn.get()) />
                </div>

                <Card class="list-card">
                    <div class="list-card-header">
                        <strong class="list-card-title">
                            {move || view_title(store.active_view.get())}
                        </strong>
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
                            let groups = TodayGroups::partition(&items, today, now);
                            return view! {
                                <div class="clean-list">
                                    {(!groups.overdue.is_empty()).then(|| {
                                        let cnt = groups.overdue.len();
                                        view! {
                                            <div class="list-section">
                                                <div class="list-section-title is-overdue">{format!("已逾期 ({cnt})")}</div>
                                                {render_item_rows(groups.overdue, today, now, tz.clone(), on_toggle, on_open_edit, on_delete)}
                                            </div>
                                        }
                                    })}
                                    {(!groups.events.is_empty()).then(|| {
                                        let cnt = groups.events.len();
                                        view! {
                                            <div class="list-section">
                                                <div class="list-section-title">{format!("日程 ({cnt})")}</div>
                                                {render_item_rows(groups.events, today, now, tz.clone(), on_toggle, on_open_edit, on_delete)}
                                            </div>
                                        }
                                    })}
                                    {(!groups.todos.is_empty()).then(|| {
                                        let cnt = groups.todos.len();
                                        view! {
                                            <div class="list-section">
                                                <div class="list-section-title">{format!("待办 ({cnt})")}</div>
                                                {render_item_rows(groups.todos, today, now, tz.clone(), on_toggle, on_open_edit, on_delete)}
                                            </div>
                                        }
                                    })}
                                    {(!groups.done.is_empty()).then(|| {
                                        let cnt = groups.done.len();
                                        view! {
                                            <details class="dtd-done-group">
                                                <summary>{format!("今天已完成 ({cnt})")}</summary>
                                                {render_item_rows(groups.done, today, now, tz.clone(), on_toggle, on_open_edit, on_delete)}
                                            </details>
                                        }
                                    })}
                                </div>
                            }
                            .into_any();
                        }

                        view! {
                            <div class="clean-list">
                                {render_item_rows(items, today, now, tz, on_toggle, on_open_edit, on_delete)}
                            </div>
                        }
                        .into_any()
                    }}
                </Card>
            </main>
        </div>

        <MobileBottomBar on_open_new=on_open_new />
    }
}
