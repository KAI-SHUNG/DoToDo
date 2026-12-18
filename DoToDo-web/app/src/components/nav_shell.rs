use dotodo_ui::icons::{IconPlus, IconRedo, IconUndo};
use leptos::prelude::*;

/// Standalone bottom dock for creating a new reminder (unified across mobile & desktop).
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

/// Bottom-right floating Undo / Redo SVG action group aligned with the bottom dock.
#[component]
pub fn FloatingUndoRedoBar(
    #[prop(into)] can_undo: Signal<bool>,
    #[prop(into)] can_redo: Signal<bool>,
    #[prop(into)] busy: Signal<bool>,
    on_undo: Callback<()>,
    on_redo: Callback<()>,
) -> impl IntoView {
    view! {
        <div class="floating-undo-dock" role="toolbar" aria-label="撤回与重做">
            <div class="floating-undo-inner">
                <div class="floating-undo-group">
                    <button
                        type="button"
                        class="floating-undo-btn"
                        aria-label="撤回"
                        title="撤回"
                        disabled=move || busy.get() || !can_undo.get()
                        on:click=move |_| on_undo.run(())
                    >
                        <IconUndo size=18 />
                    </button>
                    <button
                        type="button"
                        class="floating-undo-btn"
                        aria-label="重做"
                        title="重做"
                        disabled=move || busy.get() || !can_redo.get()
                        on:click=move |_| on_redo.run(())
                    >
                        <IconRedo size=18 />
                    </button>
                </div>
            </div>
        </div>
    }
}
