use crate::components::SwipeToDeleteRow;
use dotodo_protocol::{CivilDate, Item, ItemId, Timestamp, TzName};
use dotodo_ui::ItemRow;
use leptos::prelude::*;

/// Domain-backed list used by the home day sections, All page, and Done page.
/// Renders the shared "无" empty state and keeps swipe-to-delete behavior consistent.
#[component]
pub fn ItemList(
    items: Vec<Item>,
    today: CivilDate,
    now: Timestamp,
    tz: TzName,
    on_toggle_item: Callback<(ItemId, bool)>,
    on_open_edit: Callback<Item>,
    on_delete_item: Callback<ItemId>,
    #[prop(default = false)] force_done: bool,
) -> impl IntoView {
    if items.is_empty() {
        return view! { <div class="dtd-empty">"无"</div> }.into_any();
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
                                force_done=force_done
                            />
                        </SwipeToDeleteRow>
                    }
                })
                .collect_view()}
        </div>
    }
    .into_any()
}
