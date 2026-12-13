use crate::view_model::{ViewCounts, view_short_title, view_title};
use dotodo_protocol::View;
use dotodo_ui::{
    Card,
    icons::{IconPlus, IconSettings},
};
use leptos::prelude::*;

const DESKTOP_VIEWS: [View; 6] = [
    View::Today,
    View::Upcoming,
    View::Inbox,
    View::All,
    View::Done,
    View::Trash,
];

const MOBILE_VIEWS: [View; 4] = [View::Today, View::Upcoming, View::Inbox, View::All];

#[component]
pub fn MobileTabBar(
    #[prop(into)] active_view: Signal<View>,
    on_select_view: Callback<View>,
    on_open_settings: Callback<()>,
) -> impl IntoView {
    view! {
        <nav class="mobile-tabbar" aria-label="视图切换">
            <div class="mobile-tabs">
                {MOBILE_VIEWS
                    .into_iter()
                    .map(|v| {
                        view! {
                            <button
                                type="button"
                                class="mobile-tab"
                                data-active=move || if active_view.get() == v { "true" } else { "false" }
                                on:click=move |_| on_select_view.run(v)
                            >
                                {view_short_title(v)}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            <button
                type="button"
                class="mobile-settings-btn"
                aria-label="设置"
                on:click=move |_| on_open_settings.run(())
            >
                <IconSettings size=18 />
            </button>
        </nav>
    }
}

#[component]
pub fn DesktopSidebar(
    #[prop(into)] active_view: Signal<View>,
    #[prop(into)] counts: Signal<ViewCounts>,
    on_select_view: Callback<View>,
) -> impl IntoView {
    view! {
        <Card class="web-sidebar-card">
            <nav class="web-sidebar" aria-label="主导航">
                {DESKTOP_VIEWS
                    .into_iter()
                    .map(|v| {
                        view! {
                            <button
                                type="button"
                                class="web-nav-btn"
                                data-active=move || if active_view.get() == v { "true" } else { "false" }
                                on:click=move |_| on_select_view.run(v)
                            >
                                <span>{view_title(v)}</span>
                                <span class="web-nav-count">
                                    {move || {
                                        let c = counts.get().for_view(v);
                                        if c > 0 { c.to_string() } else { String::new() }
                                    }}
                                </span>
                            </button>
                        }
                    })
                    .collect_view()}
            </nav>
        </Card>
    }
}

#[component]
pub fn MobileBottomBar(on_open_new: Callback<()>) -> impl IntoView {
    view! {
        <footer class="mobile-bottom-bar">
            <button
                type="button"
                class="new-reminder-trigger"
                on:click=move |_| on_open_new.run(())
            >
                <span class="plus-circle" aria-hidden="true">
                    <IconPlus size=14 />
                </span>
                <span>"新提醒事项"</span>
            </button>
        </footer>
    }
}
