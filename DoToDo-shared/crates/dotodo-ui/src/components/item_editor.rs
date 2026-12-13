use crate::components::{Button, ButtonVariant, Card, DatePicker, ReminderEditor};
use dotodo_protocol::{
    CivilDate, Item, ItemKind, NewReminder, PatchItem, Priority, Schedule, TzName,
    validate_patch_item,
};
use leptos::prelude::*;

#[component]
pub fn ItemEditor(
    item: Item,
    #[prop(into)] today: Signal<CivilDate>,
    #[prop(into)] tz: Signal<TzName>,
    on_save: Callback<PatchItem>,
    #[prop(optional)] on_delete: Option<Callback<()>>,
    #[prop(optional)] on_close: Option<Callback<()>>,
) -> impl IntoView {
    let orig_kind = item.kind;
    let orig_schedule = item.schedule.clone();

    let (kind, set_kind) = signal(item.kind);
    let (title, set_title) = signal(item.title);
    let (notes, set_notes) = signal(item.notes);
    let (schedule, set_schedule) = signal(item.schedule);
    let (priority, set_priority) = signal(item.priority);
    let (tags_text, set_tags_text) = signal(item.tags.join(", "));
    let (reminders, set_reminders) = signal(
        item.reminders
            .into_iter()
            .map(|r| NewReminder {
                id: Some(r.id),
                trigger: r.trigger,
            })
            .collect::<Vec<_>>(),
    );
    let (error, set_error) = signal(Option::<String>::None);

    let handle_save = move |_| {
        let tags: Vec<String> = tags_text
            .get()
            .split([',', '，'])
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        let patch = PatchItem {
            kind: Some(kind.get()),
            title: Some(title.get()),
            notes: Some(notes.get()),
            schedule: Some(schedule.get()),
            reminders: Some(reminders.get()),
            priority: Some(priority.get()),
            tags: Some(tags),
            status: None,
        };

        if let Err(err) = validate_patch_item(&patch, orig_kind, orig_schedule.as_ref()) {
            set_error.set(Some(err.message));
            return;
        }
        set_error.set(None);
        on_save.run(patch);
    };

    view! {
        <Card class="dtd-item-editor">
            <div class="dtd-editor-header">
                <div class="dtd-kind-toggle">
                    <Button
                        variant=ButtonVariant::Default
                        on_click=Callback::new(move |_| set_kind.set(ItemKind::Todo))
                    >
                        "待办"
                    </Button>
                    <Button
                        variant=ButtonVariant::Default
                        on_click=Callback::new(move |_| {
                            set_kind.set(ItemKind::Event);
                            if schedule.get().is_none() {
                                set_schedule.set(Some(Schedule::Date { date: today.get() }));
                            }
                        })
                    >
                        "日程"
                    </Button>
                </div>
                {on_close.map(|cb| {
                    view! {
                        <button type="button" class="dtd-icon-btn" aria-label="关闭" on:click=move |_| cb.run(())>
                            "×"
                        </button>
                    }
                })}
            </div>

            <input
                class="dtd-input"
                type="text"
                placeholder="标题"
                prop:value=move || title.get()
                on:input=move |ev| set_title.set(event_target_value(&ev))
            />

            <DatePicker
                today=today
                value=Signal::derive(move || schedule.get())
                allow_none=true
                on_change=Callback::new(move |s| set_schedule.set(s))
            />

            <ReminderEditor
                today=today
                tz=tz
                reminders=Signal::derive(move || reminders.get())
                has_schedule=Signal::derive(move || schedule.get().is_some())
                on_change=Callback::new(move |r| set_reminders.set(r))
            />

            <label class="dtd-field">
                <span>"优先级"</span>
                <select
                    class="dtd-input"
                    prop:value=move || priority.get().0.to_string()
                    on:change=move |ev| {
                        let v: u8 = event_target_value(&ev).parse().unwrap_or(0);
                        set_priority.set(Priority(v.min(3)));
                    }
                >
                    <option value="0">"无"</option>
                    <option value="1">"低"</option>
                    <option value="2">"中"</option>
                    <option value="3">"高"</option>
                </select>
            </label>

            <label class="dtd-field">
                <span>"标签（逗号分隔）"</span>
                <input
                    class="dtd-input"
                    type="text"
                    prop:value=move || tags_text.get()
                    on:input=move |ev| set_tags_text.set(event_target_value(&ev))
                />
            </label>

            <label class="dtd-field">
                <span>"备注"</span>
                <textarea
                    class="dtd-input"
                    rows=4
                    prop:value=move || notes.get()
                    on:input=move |ev| set_notes.set(event_target_value(&ev))
                ></textarea>
            </label>

            <Show when=move || error.get().is_some()>
                <div class="dtd-editor-error" role="alert">
                    {move || error.get().unwrap_or_default()}
                </div>
            </Show>

            <div class="dtd-editor-actions">
                <Button variant=ButtonVariant::Primary on_click=Callback::new(handle_save)>
                    "保存"
                </Button>
                {on_delete.map(|cb| {
                    view! {
                        <Button variant=ButtonVariant::Danger on_click=cb>
                            "删除"
                        </Button>
                    }
                })}
            </div>
        </Card>
    }
}
