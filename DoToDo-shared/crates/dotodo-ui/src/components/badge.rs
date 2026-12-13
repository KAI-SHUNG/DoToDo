use leptos::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BadgeTone {
    #[default]
    Neutral,
    Overdue,
    Event,
    Tag,
}

#[component]
pub fn DateBadge(
    #[prop(into)] text: String,
    #[prop(default = BadgeTone::Neutral)] tone: BadgeTone,
) -> impl IntoView {
    let class = match tone {
        BadgeTone::Neutral => "dtd-badge",
        BadgeTone::Overdue => "dtd-badge dtd-badge-overdue",
        BadgeTone::Event => "dtd-badge dtd-badge-event",
        BadgeTone::Tag => "dtd-badge dtd-badge-tag",
    };
    view! {
        <span class=class>{text}</span>
    }
}

#[component]
pub fn TagBadge(#[prop(into)] tag: String) -> impl IntoView {
    view! {
        <span class="dtd-badge dtd-badge-tag">{format!("#{tag}")}</span>
    }
}
