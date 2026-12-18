use crate::icons::IconPlus;
use dotodo_protocol::{CivilDate, TzName};
use dotodo_quickadd::{MatchedSpan, QuickParseResult, SpanKind};
use leptos::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickAddSubmit {
    pub raw_text: String,
    /// `Some` when natural-language parsing is active; `None` if user pressed `Esc` to bypass.
    pub parsed: Option<QuickParseResult>,
}

/// Pure helper returning a short label prefix + text for a parsed quick-add span chip.
pub fn format_span_chip(span: &MatchedSpan) -> (&'static str, String) {
    let kind_attr = match span.kind {
        SpanKind::Date => "date",
        SpanKind::Time => "time",
        SpanKind::TimeRange => "range",
        SpanKind::Reminder => "reminder",
        SpanKind::Tag => "tag",
        SpanKind::Priority => "priority",
    };
    (kind_attr, span.text.clone())
}

/// Natural-language quick-add input with live `dotodo-quickadd` span preview chips.
#[component]
pub fn QuickAddBar(
    #[prop(into)] today: Signal<CivilDate>,
    #[prop(into)] tz: Signal<TzName>,
    #[prop(default = "快速添加… 例如：明天 9点 开会 #工作".to_string(), into)] placeholder: String,
    #[prop(optional, into)] busy: Signal<bool>,
    on_submit: Callback<QuickAddSubmit>,
    #[prop(optional)] on_escape: Option<Callback<()>>,
    #[prop(optional)] on_dirty_change: Option<Callback<bool>>,
) -> impl IntoView {
    let (text, set_text) = signal(String::new());
    let (bypass_parse, set_bypass_parse) = signal(false);

    let parsed = Memo::new(move |_| {
        let raw = text.get();
        if bypass_parse.get() || raw.trim().is_empty() {
            None
        } else {
            Some(dotodo_quickadd::parse(&raw, today.get(), &tz.get()))
        }
    });

    let submit_current = move || {
        let raw = text.get().trim().to_string();
        if raw.is_empty() || busy.get() {
            return;
        }
        let result = if bypass_parse.get() {
            None
        } else {
            Some(dotodo_quickadd::parse(&raw, today.get(), &tz.get()))
        };
        set_text.set(String::new());
        set_bypass_parse.set(false);
        if let Some(cb) = on_dirty_change {
            cb.run(false);
        }
        on_submit.run(QuickAddSubmit {
            raw_text: raw,
            parsed: result,
        });
    };

    let on_form_submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        submit_current();
    };

    let on_input = move |ev: leptos::ev::Event| {
        let val = event_target_value(&ev);
        let is_empty = val.trim().is_empty();
        if is_empty {
            set_bypass_parse.set(false);
        }
        set_text.set(val);
        if let Some(cb) = on_dirty_change {
            cb.run(!is_empty);
        }
    };

    let on_keydown = move |ev: leptos::ev::KeyboardEvent| {
        if ev.key() == "Escape" {
            let has_spans = parsed
                .get()
                .as_ref()
                .is_some_and(|p| !p.spans.is_empty());
            if !bypass_parse.get() && has_spans {
                ev.prevent_default();
                set_bypass_parse.set(true);
            } else if let Some(cb) = on_escape {
                ev.prevent_default();
                cb.run(());
            }
        }
    };

    view! {
        <form class="dtd-quick-add" on:submit=on_form_submit>
            <div class="dtd-quick-add-row">
                <span class="dtd-quick-add-icon" aria-hidden="true">
                    <IconPlus size=16 />
                </span>
                <input
                    class="dtd-quick-add-input"
                    type="text"
                    placeholder=placeholder
                    prop:value=move || text.get()
                    disabled=busy
                    on:input=on_input
                    on:keydown=on_keydown
                />
            </div>

            {move || {
                let spans = parsed
                    .get()
                    .map(|p| p.spans)
                    .unwrap_or_default();
                (!spans.is_empty()).then(|| {
                    view! {
                        <div class="dtd-quick-add-chips" aria-live="polite">
                            {spans
                                .into_iter()
                                .map(|s| {
                                    let (kind, label) = format_span_chip(&s);
                                    view! {
                                        <span class="dtd-quick-chip" data-kind=kind>{label}</span>
                                    }
                                })
                                .collect_view()}
                            <span class="dtd-quick-hint">"Esc 取消解析"</span>
                        </div>
                    }
                })
            }}
        </form>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_span_chips_by_kind() {
        let span = MatchedSpan {
            start: 0,
            end: 6,
            kind: SpanKind::Date,
            text: "明天".into(),
        };
        assert_eq!(format_span_chip(&span), ("date", "明天".to_string()));

        let tag = MatchedSpan {
            start: 7,
            end: 14,
            kind: SpanKind::Tag,
            text: "#工作".into(),
        };
        assert_eq!(format_span_chip(&tag), ("tag", "#工作".to_string()));
    }
}
