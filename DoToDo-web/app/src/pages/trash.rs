use crate::store::AppStore;
use crate::view_model::trash_items_desc;
use dotodo_protocol::{Item, ItemId};
use dotodo_ui::{Button, format::format_schedule, icons::IconChevronLeft};
use leptos::prelude::*;

#[component]
pub fn TrashPage(
    on_back: Callback<()>,
    on_restore_item: Callback<ItemId>,
) -> impl IntoView {
    let store = expect_context::<AppStore>();

    let trashed_items = Memo::new(move |_| {
        let all = store.items.get().into_values().collect::<Vec<Item>>();
        trash_items_desc(&all)
    });

    view! {
        <main class="web-main trash-page">
            <header class="subpage-header">
                <button
                    type="button"
                    class="subpage-back-btn"
                    on:click=move |_| on_back.run(())
                >
                    <IconChevronLeft size=18 />
                    <span>"返回"</span>
                </button>
                <h2 class="subpage-title">"回收站"</h2>
                <span class="subpage-spacer" aria-hidden="true"></span>
            </header>

            <section class="flat-list-content">
                {move || {
                    let items = trashed_items.get();
                    if items.is_empty() {
                        return view! { <div class="dtd-empty">"无"</div> }.into_any();
                    }
                    let today = store.today.get();
                    let tz = store.tz.get();
                    view! {
                        <div class="clean-list">
                            {items
                                .into_iter()
                                .map(move |item| {
                                    let id = item.id;
                                    let sched = item
                                        .schedule
                                        .as_ref()
                                        .map(|s| format_schedule(s, today, &tz));
                                    view! {
                                        <div class="trash-row">
                                            <div class="trash-row-body">
                                                <div class="clean-row-title">{item.title}</div>
                                                {sched.map(|label| view! {
                                                    <div class="clean-row-sub">
                                                        <span class="clean-row-date">{label}</span>
                                                    </div>
                                                })}
                                            </div>
                                            <Button
                                                on_click=Callback::new(move |_| on_restore_item.run(id))
                                            >
                                                "恢复"
                                            </Button>
                                        </div>
                                    }
                                })
                                .collect_view()}
                        </div>
                    }
                    .into_any()
                }}
            </section>
        </main>
    }
}
