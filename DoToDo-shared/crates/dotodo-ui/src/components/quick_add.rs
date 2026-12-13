use crate::components::{BadgeTone, Button, ButtonVariant, Card, DateBadge, TagBadge};
use crate::format::{format_schedule, format_trigger};
use crate::icons::IconPlus;
use dotodo_protocol::{CivilDate, TzName};
use dotodo_quickadd::QuickParseResult;
use leptos::prelude::*;

#[component]
pub fn QuickAddBar(
    #[prop(into)] today: Signal<CivilDate>,
    #[prop(into)] tz: Signal<TzName>,
    #[prop(optional, into)] placeholder: String,
    on_submit: Callback<(String, bool)>,
) -> impl IntoView {
    let placeholder = if placeholder.is_empty() {
        "输入内容，例如“明天 9点 开会 #工作 @提前10分钟”".to_string()
    } else {
        placeholder
    };
    let (text, set_text) = signal(String::new());
    let (bypass_parse, set_bypass_parse) = signal(false);

    let preview = Memo::new(move |_| -> Option<QuickParseResult> {
        let raw = text.get();
        if raw.trim().is_empty() || bypass_parse.get() {
            return None;
        }
        Some(dotodo_quickadd::parse(&raw, today.get(), &tz.get()))
    });

    let do_submit = move || {
        let raw = text.get();
        if raw.trim().is_empty() {
            return;
        }
        on_submit.run((raw, !bypass_parse.get()));
        set_text.set(String::new());
        set_bypass_parse.set(false);
    };

    view! {
        <Card class="dtd-quickadd">
            <div class="dtd-quickadd-row">
                <input
                    class="dtd-input"
                    type="text"
                    placeholder=placeholder
                    prop:value=move || text.get()
                    on:input=move |ev| {
                        set_bypass_parse.set(false);
                        set_text.set(event_target_value(&ev));
                    }
                    on:keydown=move |ev| {
                        if ev.key() == "Escape" {
                            set_bypass_parse.set(true);
                        } else if ev.key() == "Enter" {
                            ev.prevent_default();
                            do_submit();
                        }
                    }
                />
                <Button
                    variant=ButtonVariant::Primary
                    on_click=Callback::new(move |_| do_submit())
                >
                    <IconPlus size=16 />
                </Button>
            </div>
            <Show when=move || preview.get().is_some_and(|p| !p.spans.is_empty())>
                <div class="dtd-quickadd-preview">
                    {move || {
                        let parsed = preview.get()?;
                        let t = today.get();
                        let z = tz.get();
                        let sched_view = parsed.schedule.as_ref().map(|s| {
                            let label = format_schedule(s, t, &z);
                            view! { <DateBadge text=label tone=BadgeTone::Event /> }
                        });
                        let rem_views: Vec<_> = parsed
                            .reminders
                            .iter()
                            .map(|r| {
                                let label = format_trigger(r, t, &z);
                                view! { <DateBadge text=label tone=BadgeTone::Neutral /> }
                            })
                            .collect();
                        let tag_views: Vec<_> = parsed
                            .tags
                            .iter()
                            .map(|tag| view! { <TagBadge tag=tag.clone() /> })
                            .collect();
                        Some(view! {
                            {sched_view}
                            {rem_views}
                            {tag_views}
                        })
                    }}
                </div>
            </Show>
        </Card>
    }
}
