use crate::backend::HttpBackend;
use crate::store::AppStore;
use dotodo_protocol::{
    Item, ItemId, NewItem, PatchItem, Timestamp, View, filter_view, sort_items,
};
use dotodo_ui::{Backend, Card, ConnDot, ItemEditor, ItemList, QuickAddBar};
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

#[component]
pub fn ListPage(
    backend: HttpBackend,
    store: AppStore,
) -> impl IntoView {
    let visible_items = Memo::new(move |_| {
        let map = store.items.get();
        let all: Vec<Item> = map.into_values().collect();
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

    let b_quick = backend.clone();
    let on_quick_submit = Callback::new(move |(text, parse_nl): (String, bool)| {
        let b = b_quick.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let res = if parse_nl {
                b.quick_create(text).await
            } else {
                b.create_item(NewItem {
                    title: text,
                    ..Default::default()
                })
                .await
            };
            match res {
                Ok(item) => store.upsert_item(item),
                Err(err) => store.toast.set(Some(err.to_string())),
            }
        });
    });

    let b_toggle = backend.clone();
    let on_toggle = Callback::new(move |(id, done): (ItemId, bool)| {
        let b = b_toggle.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let res = if done {
                b.complete_item(id).await
            } else {
                b.reopen_item(id).await
            };
            match res {
                Ok(item) => store.upsert_item(item),
                Err(err) => store.toast.set(Some(err.to_string())),
            }
        });
    });

    let on_select = Callback::new(move |id: ItemId| {
        store.selected_id.set(Some(id));
    });

    let views = [
        View::Today,
        View::Upcoming,
        View::Inbox,
        View::All,
        View::Done,
        View::Trash,
    ];

    let backend_sv = StoredValue::new(backend);

    view! {
        <div class="web-mobile-pills">
            {views
                .into_iter()
                .map(|v| {
                    view! {
                        <button
                            type="button"
                            class="dtd-btn"
                            data-active=move || if store.active_view.get() == v { "true" } else { "false" }
                            on:click=move |_| store.active_view.set(v)
                        >
                            {view_title(v)}
                        </button>
                    }
                })
                .collect_view()}
        </div>

        <div class="web-layout">
            <Card class="web-sidebar-card">
                <nav class="web-sidebar">
                    {views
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
                                </button>
                            }
                        })
                        .collect_view()}
                </nav>
            </Card>

            <main class="web-main">
                <QuickAddBar
                    today=Signal::derive(move || store.today.get())
                    tz=Signal::derive(move || store.tz.get())
                    on_submit=on_quick_submit
                />

                <Card>
                    <div class="web-topbar">
                        <strong>{move || view_title(store.active_view.get())}</strong>
                        <ConnDot state=Signal::derive(move || store.conn.get()) />
                    </div>
                    <ItemList
                        items=Signal::derive(move || visible_items.get())
                        today=Signal::derive(move || store.today.get())
                        now=Signal::derive(Timestamp::now)
                        tz=Signal::derive(move || store.tz.get())
                        on_toggle=on_toggle
                        on_select=on_select
                    />
                </Card>
            </main>
        </div>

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
