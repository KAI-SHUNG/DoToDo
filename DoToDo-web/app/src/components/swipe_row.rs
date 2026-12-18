use leptos::prelude::*;

/// Two-stage left-swipe-to-delete gesture wrapper decoupled from domain item types.
///
/// Uses native CSS `overflow-x: auto` + `scroll-snap-type: x mandatory` for the stage-1
/// right-side delete drawer so zero inline styles or CSSOM `element.style` mutations are
/// needed (100% compatible with strict `style-src 'self'` CSP on iOS Safari / WebKit).
#[component]
pub fn SwipeToDeleteRow(
    on_delete: Callback<()>,
    children: Children,
) -> impl IntoView {
    let scroll_ref = NodeRef::<leptos::html::Div>::new();
    let (full_armed, set_full_armed) = signal(false);
    let (touch_start, set_touch_start) = signal(Option::<(f64, f64, f64)>::None);

    let on_touchstart = move |ev: web_sys::TouchEvent| {
        if let Some(t) = ev.touches().get(0) {
            let width = scroll_ref
                .get()
                .map(|el| el.get_bounding_client_rect().width())
                .unwrap_or(320.0)
                .max(160.0);
            set_touch_start.set(Some((t.client_x() as f64, t.client_y() as f64, width)));
            set_full_armed.set(false);
        }
    };

    let on_touchmove = move |ev: web_sys::TouchEvent| {
        let Some((sx, sy, width)) = touch_start.get_untracked() else {
            return;
        };
        let Some(t) = ev.touches().get(0) else {
            return;
        };
        let dx = t.client_x() as f64 - sx;
        let dy = t.client_y() as f64 - sy;
        let armed = dx < -(width * 0.62) && dx.abs() > dy.abs() * 1.5;
        set_full_armed.set(armed);
    };

    let on_touchend = move |_ev: web_sys::TouchEvent| {
        set_touch_start.set(None);
        if full_armed.get_untracked() {
            set_full_armed.set(false);
            if let Some(el) = scroll_ref.get() {
                el.set_scroll_left(0);
            }
            on_delete.run(());
        }
    };

    let on_touchcancel = move |_ev: web_sys::TouchEvent| {
        set_touch_start.set(None);
        set_full_armed.set(false);
    };

    view! {
        <div
            class="swipe-row-wrap"
            data-full-armed=move || if full_armed.get() { "true" } else { "false" }
        >
            <div
                class="swipe-scroll"
                node_ref=scroll_ref
                on:touchstart=on_touchstart
                on:touchmove=on_touchmove
                on:touchend=on_touchend
                on:touchcancel=on_touchcancel
            >
                <div
                    class="swipe-row-fg"
                    on:click:capture=move |ev| {
                        if let Some(el) = scroll_ref.get()
                            && el.scroll_left() > 10
                        {
                            ev.stop_propagation();
                            el.set_scroll_left(0);
                        }
                    }
                >
                    {children()}
                </div>

                <div class="swipe-delete-bg">
                    <button
                        type="button"
                        class="swipe-delete-btn"
                        on:click=move |ev| {
                            ev.stop_propagation();
                            if let Some(el) = scroll_ref.get() {
                                el.set_scroll_left(0);
                            }
                            on_delete.run(());
                        }
                    >
                        "删除"
                    </button>
                </div>
            </div>
        </div>
    }
}
