use crate::icons::IconCheck;
use leptos::prelude::*;

#[component]
pub fn TodoCheck(
    #[prop(into)] checked: Signal<bool>,
    #[prop(optional)] on_toggle: Option<Callback<bool>>,
) -> impl IntoView {
    view! {
        <button
            type="button"
            class="dtd-check"
            role="checkbox"
            aria-checked=move || if checked.get() { "true" } else { "false" }
            data-checked=move || if checked.get() { "true" } else { "false" }
            on:click=move |ev| {
                ev.stop_propagation();
                if let Some(cb) = on_toggle {
                    cb.run(!checked.get_untracked());
                }
            }
        >
            <Show when=move || checked.get()>
                <IconCheck size=12 />
            </Show>
        </button>
    }
}
