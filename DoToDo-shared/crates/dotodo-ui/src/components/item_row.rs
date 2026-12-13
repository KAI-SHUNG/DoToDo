use crate::components::{BadgeTone, DateBadge, TagBadge, TodoCheck};
use crate::format::format_schedule;
use crate::icons::IconBell;
use dotodo_protocol::{CivilDate, Item, ItemId, ItemKind, ItemStatus, Timestamp, TzName, is_overdue};
use leptos::prelude::*;

#[component]
pub fn ItemRow(
    item: Item,
    today: CivilDate,
    now: Timestamp,
    tz: TzName,
    #[prop(optional)] on_toggle: Option<Callback<(ItemId, bool)>>,
    #[prop(optional)] on_select: Option<Callback<ItemId>>,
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
    let badge_tone = if overdue {
        BadgeTone::Overdue
    } else if is_event {
        BadgeTone::Event
    } else {
        BadgeTone::Neutral
    };

    let tags = item.tags.clone();
    let title = item.title.clone();

    view! {
        <div
            class="dtd-row"
            data-done=if done { "true" } else { "false" }
            on:click=move |_| {
                if let Some(cb) = on_select {
                    cb.run(id);
                }
            }
        >
            {if is_event {
                view! { <span class="dtd-row-event-bar" aria-hidden="true"></span> }.into_any()
            } else {
                view! {
                    <TodoCheck
                        checked=Signal::derive(move || done)
                        on_toggle=Callback::new(move |next| {
                            if let Some(cb) = on_toggle {
                                cb.run((id, next));
                            }
                        })
                    />
                }
                .into_any()
            }}

            <span class="dtd-row-title">{title}</span>

            <div class="dtd-row-meta">
                {schedule_label.map(|label| view! { <DateBadge text=label tone=badge_tone /> })}
                {has_reminders.then(|| view! { <IconBell size=14 /> })}
                {tags
                    .into_iter()
                    .map(|tag| view! { <TagBadge tag=tag /> })
                    .collect_view()}
            </div>
        </div>
    }
}
