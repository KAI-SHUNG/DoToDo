use crate::components::TodoCheck;
use crate::format::format_schedule;
use crate::icons::IconBell;
use dotodo_protocol::{CivilDate, Item, ItemId, ItemKind, ItemStatus, Timestamp, TzName, is_overdue};
use leptos::prelude::*;
use std::time::Duration;

/// Clean two-line item row with 3-second delayed completion confirmation.
#[component]
pub fn ItemRow(
    item: Item,
    today: CivilDate,
    now: Timestamp,
    tz: TzName,
    on_toggle: Callback<(ItemId, bool)>,
    on_select: Callback<Item>,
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
    let item_sv = StoredValue::new(item);

    // 3-second pending-complete state (tap again within 3s to cancel)
    let (pending_done, set_pending_done) = signal(false);
    let (pending_gen, set_pending_gen) = signal(0u64);

    let on_check_click = Callback::new(move |()| {
        if done {
            on_toggle.run((id, false));
            return;
        }
        if pending_done.get_untracked() {
            set_pending_gen.update(|g| *g = g.wrapping_add(1));
            set_pending_done.set(false);
        } else {
            let next_gen = pending_gen.get_untracked().wrapping_add(1);
            set_pending_gen.set(next_gen);
            set_pending_done.set(true);
            set_timeout(
                move || {
                    if pending_gen.get_untracked() == next_gen && pending_done.get_untracked() {
                        set_pending_done.set(false);
                        on_toggle.run((id, true));
                    }
                },
                Duration::from_secs(3),
            );
        }
    });

    let checked_sig = Signal::derive(move || done || pending_done.get());

    view! {
        <div
            class="clean-row"
            data-done=move || if checked_sig.get() { "true" } else { "false" }
            on:click=move |_| on_select.run(item_sv.get_value())
        >
            <div class="clean-row-lead">
                {if is_event {
                    view! { <span class="dtd-row-event-bar" aria-hidden="true"></span> }.into_any()
                } else {
                    view! {
                        <TodoCheck checked=checked_sig on_click=on_check_click />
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
