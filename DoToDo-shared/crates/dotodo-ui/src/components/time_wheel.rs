use leptos::prelude::*;

const WHEEL_ITEM_H: f64 = 40.0;

pub fn parse_hm_pair(hhmm: &str) -> (u8, u8) {
    if let Some((h, m)) = hhmm.split_once(':') {
        let hv = h.parse::<u8>().unwrap_or(9).min(23);
        let mv = m.parse::<u8>().unwrap_or(0).min(59);
        return (hv, mv);
    }
    (9, 0)
}

/// iOS-style scroll-snap hour/minute time wheel.
#[component]
pub fn IosTimeWheel(
    #[prop(into)] value: Signal<String>,
    on_change: Callback<String>,
) -> impl IntoView {
    let hour_ref = NodeRef::<leptos::html::Div>::new();
    let min_ref = NodeRef::<leptos::html::Div>::new();

    Effect::new(move |_| {
        let (h, m) = parse_hm_pair(&value.get());
        if let Some(el) = hour_ref.get() {
            let target = (h as f64) * WHEEL_ITEM_H;
            if ((el.scroll_top() as f64) - target).abs() > 2.0 {
                el.set_scroll_top(target as i32);
            }
        }
        if let Some(el) = min_ref.get() {
            let target = (m as f64) * WHEEL_ITEM_H;
            if ((el.scroll_top() as f64) - target).abs() > 2.0 {
                el.set_scroll_top(target as i32);
            }
        }
    });

    let on_hour_scroll = move |_| {
        if let Some(el) = hour_ref.get() {
            let idx = ((el.scroll_top() as f64) / WHEEL_ITEM_H)
                .round()
                .clamp(0.0, 23.0) as u8;
            let (cur_h, cur_m) = parse_hm_pair(&value.get_untracked());
            if idx != cur_h {
                on_change.run(format!("{idx:02}:{cur_m:02}"));
            }
        }
    };

    let on_min_scroll = move |_| {
        if let Some(el) = min_ref.get() {
            let idx = ((el.scroll_top() as f64) / WHEEL_ITEM_H)
                .round()
                .clamp(0.0, 59.0) as u8;
            let (cur_h, cur_m) = parse_hm_pair(&value.get_untracked());
            if idx != cur_m {
                on_change.run(format!("{cur_h:02}:{idx:02}"));
            }
        }
    };

    view! {
        <div class="ios-wheel-wrap">
            <div class="ios-wheel-highlight" aria-hidden="true"></div>
            <div
                class="ios-wheel-col"
                node_ref=hour_ref
                on:scroll=on_hour_scroll
                aria-label="小时"
            >
                {(0u8..24)
                    .map(|h| {
                        let is_sel = move || parse_hm_pair(&value.get()).0 == h;
                        view! {
                            <button
                                type="button"
                                class=move || if is_sel() { "ios-wheel-item is-selected" } else { "ios-wheel-item" }
                                on:click=move |_| {
                                    let (_, cur_m) = parse_hm_pair(&value.get_untracked());
                                    on_change.run(format!("{h:02}:{cur_m:02}"));
                                    if let Some(el) = hour_ref.get() {
                                        el.set_scroll_top(((h as f64) * WHEEL_ITEM_H) as i32);
                                    }
                                }
                            >
                                {format!("{h:02}")}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            <span class="ios-wheel-colon" aria-hidden="true">":"</span>
            <div
                class="ios-wheel-col"
                node_ref=min_ref
                on:scroll=on_min_scroll
                aria-label="分钟"
            >
                {(0u8..60)
                    .map(|m| {
                        let is_sel = move || parse_hm_pair(&value.get()).1 == m;
                        view! {
                            <button
                                type="button"
                                class=move || if is_sel() { "ios-wheel-item is-selected" } else { "ios-wheel-item" }
                                on:click=move |_| {
                                    let (cur_h, _) = parse_hm_pair(&value.get_untracked());
                                    on_change.run(format!("{cur_h:02}:{m:02}"));
                                    if let Some(el) = min_ref.get() {
                                        el.set_scroll_top(((m as f64) * WHEEL_ITEM_H) as i32);
                                    }
                                }
                            >
                                {format!("{m:02}")}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_clamps_hhmm_pairs() {
        assert_eq!(parse_hm_pair("14:35"), (14, 35));
        assert_eq!(parse_hm_pair("99:99"), (23, 59));
        assert_eq!(parse_hm_pair("invalid"), (9, 0));
    }
}
