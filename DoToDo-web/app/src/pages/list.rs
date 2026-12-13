use crate::components::{FloatingNewReminderBar, SwipeToDeleteRow};
use crate::store::AppStore;
use crate::view_model::{done_items_desc, today_active_items};
use dotodo_protocol::{Item, ItemId, Timestamp};
use dotodo_ui::{
    Card, ConnDot, IconButton, ItemRow,
    icons::{IconChevronRight, IconLogout, IconSettings, IconTodo},
};
use leptos::prelude::*;

#[component]
pub fn ListPage(
    app_name: String,
    on_open_new: Callback<()>,
    on_open_edit: Callback<Item>,
    on_open_done: Callback<()>,
    on_open_settings: Callback<()>,
    on_logout: Callback<()>,
    on_toggle_item: Callback<(ItemId, bool)>,
    on_delete_item: Callback<ItemId>,
) -> impl IntoView {
    let store = expect_context::<AppStore>();

    let all_items = Memo::new(move |_| store.items.get().into_values().collect::<Vec<Item>>());

    let today_items = Memo::new(move |_| {
        today_active_items(
            &all_items.get(),
            store.today.get(),
            Timestamp::now(),
            &store.tz.get(),
        )
    });

    let done_count = Memo::new(move |_| {
        done_items_desc(
            &all_items.get(),
            store.today.get(),
            Timestamp::now(),
            &store.tz.get(),
        )
        .len()
    });

    view! {
        <main class="web-main">
            <Card class="hero-today-card">
                <div class="hero-heading">
                    <div class="hero-icon-badge" aria-hidden="true">
                        <IconTodo size=28 />
                    </div>
                    <h1 class="hero-title">{app_name}</h1>
                    <div class="hero-actions">
                        <IconButton label="设置" on_click=on_open_settings>
                            <IconSettings size=20 />
                        </IconButton>
                        <IconButton label="退出登录" on_click=on_logout>
                            <IconLogout size=20 />
                        </IconButton>
                    </div>
                </div>

                <div class="today-section">
                    <div class="today-section-head">
                        <strong class="list-card-title">"今天"</strong>
                        <ConnDot state=Signal::derive(move || store.conn.get()) />
                    </div>

                    {move || {
                        let items = today_items.get();
                        let today = store.today.get();
                        let tz = store.tz.get();
                        let now = Timestamp::now();

                        if items.is_empty() {
                            return view! {
                                <div class="dtd-empty">"无"</div>
                            }
                            .into_any();
                        }

                        view! {
                            <div class="clean-list">
                                {items
                                    .into_iter()
                                    .map(move |item| {
                                        let id = item.id;
                                        let tz = tz.clone();
                                        view! {
                                            <SwipeToDeleteRow on_delete=Callback::new(move |_| on_delete_item.run(id))>
                                                <ItemRow
                                                    item=item
                                                    today=today
                                                    now=now
                                                    tz=tz
                                                    on_toggle=on_toggle_item
                                                    on_select=on_open_edit
                                                />
                                            </SwipeToDeleteRow>
                                        }
                                    })
                                    .collect_view()}
                            </div>
                        }
                        .into_any()
                    }}
                </div>
            </Card>

            <button
                type="button"
                class="dtd-card done-entry-card"
                on:click=move |_| on_open_done.run(())
            >
                <span class="done-entry-title">"完成"</span>
                <span class="done-entry-meta">
                    <span class="done-entry-count">
                        {move || {
                            let cnt = done_count.get();
                            if cnt > 0 { cnt.to_string() } else { String::new() }
                        }}
                    </span>
                    <IconChevronRight size=18 />
                </span>
            </button>
        </main>

        <FloatingNewReminderBar on_open_new=on_open_new />
    }
}
