use crate::components::TodoCheck;
use crate::format::format_schedule;
use crate::icons::{IconBell, IconEventCalendar};
use dotodo_protocol::{CivilDate, Item, ItemId, ItemKind, ItemStatus, Timestamp, TzName, is_overdue};
use leptos::prelude::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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
    #[prop(default = false)] force_done: bool,
) -> impl IntoView {
    let id = item.id;
    let status_done = item.status == ItemStatus::Done;
    let effective_done = status_done || force_done;
    let is_event = item.kind == ItemKind::Event;
    let overdue = !effective_done && is_overdue(&item, today, now);
    let has_reminders = !item.reminders.is_empty();
    let schedule_label = item
        .schedule
        .as_ref()
        .map(|s| format_schedule(s, today, &tz));
    let tags = item.tags.clone();
    let title = item.title.clone();
    let has_sub = schedule_label.is_some() || has_reminders || !tags.is_empty();
    let item_sv = StoredValue::new(item);

    // 3-second pending-complete state (tap again within 3s to cancel).
    // Atomics mirror the signal so unmount cleanup / timers never panic on disposed signals.
    let (pending_done, set_pending_done) = signal(false);
    let pending_flag = Arc::new(AtomicBool::new(false));
    let pending_gen = Arc::new(AtomicU64::new(0));

    // If the row unmounts while a completion is pending (e.g. user navigates to Done page within 3s),
    // commit the completion immediately instead of losing it.
    {
        let pending_flag = Arc::clone(&pending_flag);
        let pending_gen = Arc::clone(&pending_gen);
        on_cleanup(move || {
            if pending_flag.swap(false, Ordering::SeqCst) {
                pending_gen.fetch_add(1, Ordering::SeqCst);
                on_toggle.run((id, true));
            }
        });
    }

    let on_check_click = {
        let pending_flag = Arc::clone(&pending_flag);
        let pending_gen = Arc::clone(&pending_gen);
        Callback::new(move |()| {
            if effective_done {
                if status_done {
                    on_toggle.run((id, false));
                }
                return;
            }
            if pending_flag.load(Ordering::SeqCst) {
                pending_gen.fetch_add(1, Ordering::SeqCst);
                pending_flag.store(false, Ordering::SeqCst);
                set_pending_done.set(false);
            } else {
                let next_gen = pending_gen.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
                pending_flag.store(true, Ordering::SeqCst);
                set_pending_done.set(true);

                let pending_flag_t = Arc::clone(&pending_flag);
                let pending_gen_t = Arc::clone(&pending_gen);
                set_timeout(
                    move || {
                        if pending_gen_t.load(Ordering::SeqCst) == next_gen
                            && pending_flag_t.swap(false, Ordering::SeqCst)
                        {
                            let _ = set_pending_done.try_set(false);
                            on_toggle.run((id, true));
                        }
                    },
                    Duration::from_secs(3),
                );
            }
        })
    };

    let checked_sig = Signal::derive(move || effective_done || pending_done.get());

    view! {
        <div
            class="clean-row"
            data-done=move || if checked_sig.get() { "true" } else { "false" }
            on:click=move |_| on_select.run(item_sv.get_value())
        >
            <div class="clean-row-lead">
                {if is_event {
                    view! {
                        <span class="dtd-event-calendar" aria-label="日程">
                            <IconEventCalendar size=20 />
                        </span>
                    }
                    .into_any()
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
