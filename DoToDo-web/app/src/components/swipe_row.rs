use leptos::prelude::*;

/// Generic two-stage left-swipe-to-delete gesture wrapper decoupled from domain item types.
#[component]
pub fn SwipeToDeleteRow(
    on_delete: Callback<()>,
    children: Children,
) -> impl IntoView {
    let wrap_ref = NodeRef::<leptos::html::Div>::new();
    let (offset_x, set_offset_x) = signal(0.0f64);
    let (dragging, set_dragging) = signal(false);
    let (full_armed, set_full_armed) = signal(false);
    let (touch_start, set_touch_start) = signal(Option::<(f64, f64, f64, f64)>::None);

    let on_touchstart = move |ev: web_sys::TouchEvent| {
        if let Some(t) = ev.touches().get(0) {
            let width = wrap_ref
                .get()
                .map(|el| el.get_bounding_client_rect().width())
                .unwrap_or(320.0)
                .max(160.0);
            set_touch_start.set(Some((
                t.client_x() as f64,
                t.client_y() as f64,
                offset_x.get_untracked(),
                width,
            )));
            set_dragging.set(true);
        }
    };

    let on_touchmove = move |ev: web_sys::TouchEvent| {
        let Some((sx, sy, base, width)) = touch_start.get_untracked() else {
            return;
        };
        let Some(t) = ev.touches().get(0) else {
            return;
        };
        let dx = t.client_x() as f64 - sx;
        let dy = t.client_y() as f64 - sy;
        if dy.abs() > dx.abs() && base == 0.0 && dx.abs() < 12.0 {
            return;
        }
        let next = (base + dx).clamp(-width, 0.0);
        set_offset_x.set(next);
        set_full_armed.set(next.abs() > width * 0.55);
    };

    let on_touchend = move |_ev: web_sys::TouchEvent| {
        set_dragging.set(false);
        let Some((_, _, _, width)) = touch_start.get_untracked() else {
            return;
        };
        set_touch_start.set(None);
        let cur = offset_x.get_untracked();
        if cur.abs() > width * 0.55 {
            set_offset_x.set(-width);
            set_full_armed.set(false);
            on_delete.run(());
        } else if cur < -40.0 {
            set_offset_x.set(-76.0);
            set_full_armed.set(false);
        } else {
            set_offset_x.set(0.0);
            set_full_armed.set(false);
        }
    };

    let on_touchcancel = move |_ev: web_sys::TouchEvent| {
        set_dragging.set(false);
        set_touch_start.set(None);
        set_full_armed.set(false);
        set_offset_x.set(0.0);
    };

    // Apply drag offset via CSSOM custom properties instead of inline `style="..."`
    // attributes so strict `style-src 'self'` CSP never blocks swipe animations.
    Effect::new(move |_| {
        let x = offset_x.get();
        let w = x.abs().max(76.0);
        if let Some(el) = wrap_ref.get() {
            let style = web_sys::HtmlElement::style(&el);
            let _ = style.set_property("--swipe-x", &format!("{x:.1}px"));
            let _ = style.set_property("--swipe-w", &format!("{w:.1}px"));
        }
    });

    view! {
        <div
            class="swipe-row-wrap"
            node_ref=wrap_ref
            data-dragging=move || if dragging.get() { "true" } else { "false" }
            data-full-armed=move || if full_armed.get() { "true" } else { "false" }
        >
            <div class="swipe-delete-bg">
                <button
                    type="button"
                    class="swipe-delete-btn"
                    on:click=move |ev| {
                        ev.stop_propagation();
                        set_offset_x.set(0.0);
                        on_delete.run(());
                    }
                >
                    "删除"
                </button>
            </div>

            <div
                class="swipe-row-fg"
                on:touchstart=on_touchstart
                on:touchmove=on_touchmove
                on:touchend=on_touchend
                on:touchcancel=on_touchcancel
                on:click:capture=move |ev| {
                    if offset_x.get_untracked() < -10.0 {
                        ev.stop_propagation();
                        set_offset_x.set(0.0);
                    }
                }
            >
                {children()}
            </div>
        </div>
    }
}
