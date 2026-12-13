use dotodo_ui::icons::IconPlus;
use leptos::prelude::*;

/// Standalone translucent bottom box for creating a new reminder (unified across mobile & desktop).
#[component]
pub fn FloatingNewReminderBar(on_open_new: Callback<()>) -> impl IntoView {
    view! {
        <div class="floating-bottom-dock">
            <div class="floating-bottom-inner">
                <button
                    type="button"
                    class="floating-new-box"
                    on:click=move |_| on_open_new.run(())
                >
                    <span class="plus-circle" aria-hidden="true">
                        <IconPlus size=14 />
                    </span>
                    <span>"新提醒事项"</span>
                </button>
            </div>
        </div>
    }
}
