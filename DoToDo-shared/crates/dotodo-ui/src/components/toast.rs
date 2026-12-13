use leptos::prelude::*;

#[component]
pub fn Toast(
    #[prop(into)] message: Signal<Option<String>>,
    #[prop(optional, into)] action_label: Option<String>,
    #[prop(optional)] on_action: Option<Callback<()>>,
    #[prop(optional)] on_dismiss: Option<Callback<()>>,
) -> impl IntoView {
    view! {
        <Show when=move || message.get().is_some()>
            <div class="dtd-toast" role="status" aria-live="polite">
                <span>{move || message.get().unwrap_or_default()}</span>
                {action_label.clone().map(|label| {
                    view! {
                        <button
                            type="button"
                            class="dtd-btn"
                            on:click=move |_| {
                                if let Some(cb) = on_action {
                                    cb.run(());
                                }
                            }
                        >
                            {label}
                        </button>
                    }
                })}
                {on_dismiss.map(|cb| {
                    view! {
                        <button
                            type="button"
                            class="dtd-icon-btn"
                            aria-label="关闭"
                            on:click=move |_| cb.run(())
                        >
                            "×"
                        </button>
                    }
                })}
            </div>
        </Show>
    }
}
