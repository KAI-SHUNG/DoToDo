use crate::forms::ItemFormDraft;
use dotodo_protocol::{CivilDate, ItemKind};
use dotodo_ui::{
    InlineCalendar, IosTimeWheel, SegmentedControl, SegmentedOption, ToggleSwitch,
    format::format_relative_date,
    icons::{IconCalendar, IconClock},
};
use leptos::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveDrawer {
    Date,
    Time,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TimeSlot {
    Start,
    End,
}

/// Schedule & reminder card section inside the item form (type, date drawer, time drawer, reminder).
#[component]
pub fn ScheduleSection(
    draft: ReadSignal<ItemFormDraft>,
    set_draft: WriteSignal<ItemFormDraft>,
    #[prop(into)] today: Signal<CivilDate>,
) -> impl IntoView {
    let (time_slot, set_time_slot) = signal(TimeSlot::Start);
    let (drawer, set_drawer) = signal(Option::<ActiveDrawer>::None);

    let kind_options = vec![
        SegmentedOption::new(ItemKind::Todo, "待办"),
        SegmentedOption::new(ItemKind::Event, "日程"),
    ];

    view! {
        <section class="form-card">
            <div class="form-row">
                <span class="form-row-label">"类型"</span>
                <SegmentedControl
                    options=kind_options
                    aria_label="条目类型"
                    value=Signal::derive(move || draft.get().kind)
                    on_change=Callback::new(move |k: ItemKind| {
                        set_draft.update(|d| {
                            d.kind = k;
                            if k == ItemKind::Event {
                                d.date_enabled = true;
                            }
                        });
                    })
                />
            </div>
            <div class="form-divider"></div>

            <div
                class="form-row form-row-clickable"
                on:click=move |_| {
                    if !draft.get_untracked().date_enabled {
                        set_draft.update(|d| d.date_enabled = true);
                        set_drawer.set(Some(ActiveDrawer::Date));
                    } else if drawer.get_untracked() == Some(ActiveDrawer::Date) {
                        set_drawer.set(None);
                    } else {
                        set_drawer.set(Some(ActiveDrawer::Date));
                    }
                }
            >
                <div class="form-row-lead">
                    <span class="form-row-icon"><IconCalendar size=18 /></span>
                    <div class="form-row-stack">
                        <span class="form-row-label">"日期"</span>
                        {move || {
                            let d = draft.get();
                            d.date_enabled.then(|| {
                                let label = format_relative_date(d.selected_date, today.get());
                                view! { <span class="form-row-value">{label}</span> }
                            })
                        }}
                    </div>
                </div>
                <ToggleSwitch
                    checked=Signal::derive(move || draft.get().date_enabled)
                    disabled=Signal::derive(move || draft.get().kind == ItemKind::Event)
                    on_change=Callback::new(move |on: bool| {
                        set_draft.update(|d| {
                            d.date_enabled = on;
                            if !on {
                                d.time_enabled = false;
                            }
                        });
                        set_drawer.set(if on { Some(ActiveDrawer::Date) } else { None });
                    })
                />
            </div>

            <Show when=move || draft.get().date_enabled && drawer.get() == Some(ActiveDrawer::Date)>
                <InlineCalendar
                    selected=Signal::derive(move || draft.get().selected_date)
                    today=today
                    on_select=Callback::new(move |date| set_draft.update(|d| d.selected_date = date))
                />
            </Show>

            <div class="form-divider"></div>

            <div
                class="form-row form-row-clickable"
                on:click=move |_| {
                    if !draft.get_untracked().time_enabled {
                        set_draft.update(|d| {
                            d.date_enabled = true;
                            d.time_enabled = true;
                        });
                        set_drawer.set(Some(ActiveDrawer::Time));
                    } else if drawer.get_untracked() == Some(ActiveDrawer::Time) {
                        set_drawer.set(None);
                    } else {
                        set_drawer.set(Some(ActiveDrawer::Time));
                    }
                }
            >
                <div class="form-row-lead">
                    <span class="form-row-icon"><IconClock size=18 /></span>
                    <div class="form-row-stack">
                        <span class="form-row-label">"时间"</span>
                        {move || {
                            let d = draft.get();
                            d.time_enabled.then(|| {
                                let label = if d.kind == ItemKind::Event {
                                    format!("{}–{}", d.start_time, d.end_time)
                                } else {
                                    d.start_time
                                };
                                view! { <span class="form-row-value">{label}</span> }
                            })
                        }}
                    </div>
                </div>
                <ToggleSwitch
                    checked=Signal::derive(move || draft.get().time_enabled)
                    on_change=Callback::new(move |on: bool| {
                        set_draft.update(|d| {
                            d.time_enabled = on;
                            if on {
                                d.date_enabled = true;
                            }
                        });
                        if on {
                            set_drawer.set(Some(ActiveDrawer::Time));
                        } else if drawer.get_untracked() == Some(ActiveDrawer::Time) {
                            set_drawer.set(None);
                        }
                    })
                />
            </div>

            <Show when=move || draft.get().time_enabled && drawer.get() == Some(ActiveDrawer::Time)>
                <div class="inline-time-drawer">
                    <Show when=move || draft.get().kind == ItemKind::Event>
                        <div class="wheel-slot-tabs">
                            <button
                                type="button"
                                class="wheel-slot-tab"
                                data-active=move || if time_slot.get() == TimeSlot::Start { "true" } else { "false" }
                                on:click=move |_| set_time_slot.set(TimeSlot::Start)
                            >
                                {move || format!("开始 {}", draft.get().start_time)}
                            </button>
                            <button
                                type="button"
                                class="wheel-slot-tab"
                                data-active=move || if time_slot.get() == TimeSlot::End { "true" } else { "false" }
                                on:click=move |_| set_time_slot.set(TimeSlot::End)
                            >
                                {move || format!("结束 {}", draft.get().end_time)}
                            </button>
                        </div>
                    </Show>
                    <IosTimeWheel
                        value=Signal::derive(move || {
                            let d = draft.get();
                            if d.kind == ItemKind::Event && time_slot.get() == TimeSlot::End {
                                d.end_time
                            } else {
                                d.start_time
                            }
                        })
                        on_change=Callback::new(move |next: String| {
                            set_draft.update(|d| {
                                if d.kind == ItemKind::Event && time_slot.get_untracked() == TimeSlot::End {
                                    d.end_time = next;
                                } else {
                                    d.set_start_time(next);
                                }
                            });
                        })
                    />
                </div>
            </Show>

            <div class="form-divider"></div>

            <div class="form-row">
                <span class="form-row-label">"提醒"</span>
                <select
                    class="form-inline-select"
                    disabled=move || !draft.get().date_enabled
                    prop:value=move || draft.get().reminder_opt
                    on:change=move |ev| set_draft.update(|d| d.reminder_opt = event_target_value(&ev))
                >
                    <option value="default">
                        {move || {
                            if draft.get().kind == ItemKind::Event {
                                "默认（提前 1 小时）"
                            } else {
                                "默认（准时·每小时）"
                            }
                        }}
                    </option>
                    <option value="none">"不提醒"</option>
                    <option value="0">"准时"</option>
                    <option value="15">"提前 15 分钟"</option>
                    <option value="30">"提前 30 分钟"</option>
                    <option value="60">"提前 1 小时"</option>
                    <option value="1440">"提前 1 天"</option>
                </select>
            </div>
        </section>
    }
}
