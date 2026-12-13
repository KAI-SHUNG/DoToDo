use leptos::prelude::*;

/// iOS Reminders-style concentric circle checkbox.
#[component]
pub fn TodoCheck(
    #[prop(into)] checked: Signal<bool>,
    #[prop(optional)] on_click: Option<Callback<()>>,
) -> impl IntoView {
    view! {
        <button
            type="button"
            class="ios-check"
            role="checkbox"
            aria-checked=move || if checked.get() { "true" } else { "false" }
            data-checked=move || if checked.get() { "true" } else { "false" }
            on:click=move |ev| {
                ev.stop_propagation();
                if let Some(cb) = on_click {
                    cb.run(());
                }
            }
        >
            <span class="ios-check-dot" aria-hidden="true"></span>
        </button>
    }
}
