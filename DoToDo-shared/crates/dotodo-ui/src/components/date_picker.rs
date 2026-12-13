use crate::components::Button;
use dotodo_protocol::{CivilDate, Schedule};
use leptos::prelude::*;

#[component]
pub fn DatePicker(
    #[prop(into)] today: Signal<CivilDate>,
    #[prop(into)] value: Signal<Option<Schedule>>,
    #[prop(default = true)] allow_none: bool,
    on_change: Callback<Option<Schedule>>,
) -> impl IntoView {
    let custom_date = move || match value.get() {
        Some(Schedule::Date { date }) => date.to_string(),
        Some(Schedule::DateRange { start, .. }) => start.to_string(),
        _ => String::new(),
    };

    view! {
        <div class="dtd-date-picker">
            <div class="dtd-date-presets">
                <Show when=move || allow_none>
                    <Button on_click=Callback::new(move |_| on_change.run(None))>
                        "无日期"
                    </Button>
                </Show>
                <Button on_click=Callback::new(move |_| {
                    on_change.run(Some(Schedule::Date { date: today.get() }));
                })>
                    "今天"
                </Button>
                <Button on_click=Callback::new(move |_| {
                    if let Ok(tmr) = today.get().tomorrow() {
                        on_change.run(Some(Schedule::Date { date: tmr }));
                    }
                })>
                    "明天"
                </Button>
            </div>
            <input
                class="dtd-input"
                type="date"
                prop:value=custom_date
                on:change=move |ev| {
                    let v = event_target_value(&ev);
                    if v.is_empty() {
                        if allow_none {
                            on_change.run(None);
                        }
                    } else if let Ok(d) = v.parse::<CivilDate>() {
                        on_change.run(Some(Schedule::Date { date: d }));
                    }
                }
            />
        </div>
    }
}
