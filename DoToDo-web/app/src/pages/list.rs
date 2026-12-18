use crate::components::{FloatingNewReminderBar, ItemList};
use crate::store::AppStore;
use crate::view_model::{
    all_open_items, done_items_desc, today_active_items, tomorrow_active_items, trash_items_desc,
};
use dotodo_protocol::{Item, ItemId, Timestamp};
use dotodo_ui::{
    Card, ConnDot, IconButton,
    icons::{IconChevronRight, IconLogout, IconSettings},
};
use leptos::prelude::*;

#[component]
pub fn ListPage(
    app_name: String,
    on_open_new: Callback<()>,
    on_open_edit: Callback<Item>,
    on_open_done: Callback<()>,
    on_open_all: Callback<()>,
    on_open_trash: Callback<()>,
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

    let tomorrow_items = Memo::new(move |_| {
        tomorrow_active_items(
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

    let open_count = Memo::new(move |_| {
        all_open_items(
            &all_items.get(),
            store.today.get(),
            Timestamp::now(),
            &store.tz.get(),
        )
        .len()
    });

    let trash_count = Memo::new(move |_| trash_items_desc(&all_items.get()).len());

    view! {
        <main class="web-main">
            <header class="home-header">
                <h1 class="home-title">{app_name}</h1>
                <div class="home-actions">
                    <IconButton label="设置" on_click=on_open_settings>
                        <IconSettings size=20 />
                    </IconButton>
                    <IconButton label="退出登录" on_click=on_logout>
                        <IconLogout size=20 />
                    </IconButton>
                </div>
            </header>

            <Card class="day-card">
                <section class="day-section">
                    <div class="day-section-head">
                        <h2 class="day-section-title">"今天"</h2>
                        <ConnDot state=Signal::derive(move || store.conn.get()) />
                    </div>

                    {move || {
                        let items = today_items.get();
                        let today = store.today.get();
                        let tz = store.tz.get();
                        let now = Timestamp::now();

                        view! {
                            <ItemList
                                items=items
                                today=today
                                now=now
                                tz=tz
                                on_toggle_item=on_toggle_item
                                on_open_edit=on_open_edit
                                on_delete_item=on_delete_item
                            />
                        }
                    }}
                </section>

                <div class="day-section-divider" role="separator"></div>

                <section class="day-section">
                    <div class="day-section-head">
                        <h2 class="day-section-title">"明天"</h2>
                    </div>

                    {move || {
                        let items = tomorrow_items.get();
                        let today = store.today.get();
                        let tz = store.tz.get();
                        let now = Timestamp::now();

                        view! {
                            <ItemList
                                items=items
                                today=today
                                now=now
                                tz=tz
                                on_toggle_item=on_toggle_item
                                on_open_edit=on_open_edit
                                on_delete_item=on_delete_item
                            />
                        }
                    }}
                </section>
            </Card>

            <button
                type="button"
                class="dtd-card entry-card"
                on:click=move |_| on_open_done.run(())
            >
                <span class="entry-card-title">"完成"</span>
                <span class="entry-card-meta">
                    <span class="entry-card-count">
                        {move || {
                            let cnt = done_count.get();
                            if cnt > 0 { cnt.to_string() } else { String::new() }
                        }}
                    </span>
                    <IconChevronRight size=18 />
                </span>
            </button>

            <button
                type="button"
                class="dtd-card entry-card"
                on:click=move |_| on_open_all.run(())
            >
                <span class="entry-card-title">"全部"</span>
                <span class="entry-card-meta">
                    <span class="entry-card-count">
                        {move || {
                            let cnt = open_count.get();
                            if cnt > 0 { cnt.to_string() } else { String::new() }
                        }}
                    </span>
                    <IconChevronRight size=18 />
                </span>
            </button>

            <button
                type="button"
                class="dtd-card entry-card"
                on:click=move |_| on_open_trash.run(())
            >
                <span class="entry-card-title">"回收站"</span>
                <span class="entry-card-meta">
                    <span class="entry-card-count">
                        {move || {
                            let cnt = trash_count.get();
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
