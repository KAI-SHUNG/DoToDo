use leptos::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentedOption<T: Clone + PartialEq + Send + Sync + 'static> {
    pub value: T,
    pub label: &'static str,
}

impl<T: Clone + PartialEq + Send + Sync + 'static> SegmentedOption<T> {
    pub fn new(value: T, label: &'static str) -> Self {
        Self { value, label }
    }
}

/// Flat segmented radio control.
#[component]
pub fn SegmentedControl<T>(
    options: Vec<SegmentedOption<T>>,
    #[prop(into)] value: Signal<T>,
    on_change: Callback<T>,
    #[prop(optional, into)] aria_label: String,
) -> impl IntoView
where
    T: Clone + PartialEq + Send + Sync + 'static,
{
    view! {
        <div
            class="segmented"
            role="radiogroup"
            aria-label=if aria_label.is_empty() { None } else { Some(aria_label) }
        >
            {options
                .into_iter()
                .map(|opt| {
                    let v_check = opt.value.clone();
                    let v_click = opt.value;
                    let label = opt.label;
                    view! {
                        <button
                            type="button"
                            class="segmented-item"
                            data-active=move || if value.get() == v_check { "true" } else { "false" }
                            on:click=move |_| on_change.run(v_click.clone())
                        >
                            {label}
                        </button>
                    }
                })
                .collect_view()}
        </div>
    }
}
