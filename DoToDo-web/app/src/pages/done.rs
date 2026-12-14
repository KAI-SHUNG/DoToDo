use crate::components::ItemList;
use crate::store::AppStore;
use crate::view_model::done_items_desc;
use dotodo_protocol::{Item, ItemId, Timestamp};
use dotodo_ui::icons::IconChevronLeft;
use leptos::prelude::*;

#[component]
pub fn DonePage(
    on_back: Callback<()>,
    on_open_edit: Callback<Item>,
    on_toggle_item: Callback<(ItemId, bool)>,
    on_delete_item: Callback<ItemId>,
) -> impl IntoView {
    let store = expect_context::<AppStore>();

    let done_items = Memo::new(move |_| {
        let all = store.items.get().into_values().collect::<Vec<Item>>();
        done_items_desc(&all, store.today.get(), Timestamp::now(), &store.tz.get())
    });

    view! {
        <main class="web-main done-page">
            <header class="subpage-header">
                <button
                    type="button"
                    class="subpage-back-btn"
                    on:click=move |_| on_back.run(())
                >
                    <IconChevronLeft size=18 />
                    <span>"返回"</span>
                </button>
                <h2 class="subpage-title">"完成"</h2>
                <span class="subpage-spacer" aria-hidden="true"></span>
            </header>

            <section class="flat-list-content">
                {move || {
                    let items = done_items.get();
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
                            force_done=true
                        />
                    }
                    .into_any()
                }}
            </section>
        </main>
    }
}
