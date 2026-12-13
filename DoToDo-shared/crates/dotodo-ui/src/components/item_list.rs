use crate::components::ItemRow;
use dotodo_protocol::{CivilDate, Item, ItemId, ItemStatus, Timestamp, TzName};
use leptos::prelude::*;

#[component]
pub fn ItemList(
    #[prop(into)] items: Signal<Vec<Item>>,
    #[prop(into)] today: Signal<CivilDate>,
    #[prop(into)] now: Signal<Timestamp>,
    #[prop(into)] tz: Signal<TzName>,
    #[prop(optional, into)] empty_text: String,
    #[prop(default = true)] collapse_done: bool,
    #[prop(optional)] on_toggle: Option<Callback<(ItemId, bool)>>,
    #[prop(optional)] on_select: Option<Callback<ItemId>>,
) -> impl IntoView {
    let empty_text = if empty_text.is_empty() {
        "暂无条目".to_string()
    } else {
        empty_text
    };

    let open_items = Memo::new(move |_| {
        items
            .get()
            .into_iter()
            .filter(|i| !collapse_done || i.status != ItemStatus::Done)
            .collect::<Vec<_>>()
    });

    let done_items = Memo::new(move |_| {
        if !collapse_done {
            return Vec::new();
        }
        items
            .get()
            .into_iter()
            .filter(|i| i.status == ItemStatus::Done)
            .collect::<Vec<_>>()
    });

    view! {
        <div class="dtd-item-list">
            <Show
                when=move || !open_items.get().is_empty() || !done_items.get().is_empty()
                fallback=move || view! { <div class="dtd-empty">{empty_text.clone()}</div> }
            >
                <For
                    each=move || open_items.get()
                    key=|item| (item.id, item.version)
                    children=move |item| {
                        view! {
                            <ItemRow
                                item=item
                                today=today.get()
                                now=now.get()
                                tz=tz.get()
                                on_toggle=on_toggle.unwrap_or_else(|| Callback::new(|_| {}))
                                on_select=on_select.unwrap_or_else(|| Callback::new(|_| {}))
                            />
                        }
                    }
                />

                <Show when=move || !done_items.get().is_empty()>
                    <details class="dtd-done-group">
                        <summary>{move || format!("已完成 ({})", done_items.get().len())}</summary>
                        <For
                            each=move || done_items.get()
                            key=|item| (item.id, item.version)
                            children=move |item| {
                                view! {
                                    <ItemRow
                                        item=item
                                        today=today.get()
                                        now=now.get()
                                        tz=tz.get()
                                        on_toggle=on_toggle.unwrap_or_else(|| Callback::new(|_| {}))
                                        on_select=on_select.unwrap_or_else(|| Callback::new(|_| {}))
                                    />
                                }
                            }
                        />
                    </details>
                </Show>
            </Show>
        </div>
    }
}
