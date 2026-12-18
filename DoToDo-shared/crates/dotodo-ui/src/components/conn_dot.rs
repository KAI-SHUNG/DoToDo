use leptos::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnState {
    #[default]
    Connected,
    Syncing,
    Offline,
}

#[component]
pub fn ConnDot(#[prop(into)] state: Signal<ConnState>) -> impl IntoView {
    let attr = move || match state.get() {
        ConnState::Connected => "connected",
        ConnState::Syncing => "syncing",
        ConnState::Offline => "offline",
    };
    let label = move || match state.get() {
        ConnState::Connected => "已同步",
        ConnState::Syncing => "同步中",
        ConnState::Offline => "离线",
    };

    view! {
        <span class="dtd-conn-dot" data-state=attr role="status" aria-live="polite">
            <span class="dtd-conn-dot-circle" aria-hidden="true"></span>
            <span>{label}</span>
        </span>
    }
}
