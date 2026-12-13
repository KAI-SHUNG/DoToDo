use crate::components::Button;
use crate::format::format_trigger;
use dotodo_protocol::{CivilDate, NewReminder, Trigger, TzName};
use leptos::prelude::*;

#[component]
pub fn ReminderEditor(
    #[prop(into)] today: Signal<CivilDate>,
    #[prop(into)] tz: Signal<TzName>,
    #[prop(into)] reminders: Signal<Vec<NewReminder>>,
    #[prop(into)] has_schedule: Signal<bool>,
    on_change: Callback<Vec<NewReminder>>,
) -> impl IntoView {
    let add_before = move |minutes: u32| {
        let mut next = reminders.get();
        let trigger = Trigger::Before { minutes };
        if !next.iter().any(|r| r.trigger == trigger) {
            next.push(NewReminder { id: None, trigger });
            on_change.run(next);
        }
    };

    view! {
        <div class="dtd-reminder-editor">
            <div class="dtd-reminder-list">
                {move || {
                    let t = today.get();
                    let z = tz.get();
                    reminders
                        .get()
                        .into_iter()
                        .enumerate()
                        .map(|(idx, r)| {
                            let label = format_trigger(&r.trigger, t, &z);
                            view! {
                                <span class="dtd-badge">
                                    {label}
                                    <button
                                        type="button"
                                        class="dtd-icon-btn"
                                        aria-label="移除提醒"
                                        on:click=move |_| {
                                            let mut next = reminders.get();
                                            if idx < next.len() {
                                                next.remove(idx);
                                                on_change.run(next);
                                            }
                                        }
                                    >
                                        "×"
                                    </button>
                                </span>
                            }
                        })
                        .collect_view()
                }}
            </div>
            <Show when=move || has_schedule.get()>
                <div class="dtd-reminder-presets">
                    <Button on_click=Callback::new(move |_| add_before(0))>"准时"</Button>
                    <Button on_click=Callback::new(move |_| add_before(15))>"提前 15 分钟"</Button>
                    <Button on_click=Callback::new(move |_| add_before(60))>"提前 1 小时"</Button>
                </div>
            </Show>
        </div>
    }
}
