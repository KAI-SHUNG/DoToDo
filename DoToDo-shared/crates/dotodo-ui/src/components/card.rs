use leptos::prelude::*;

#[component]
pub fn Card(
    #[prop(optional, into)] class: String,
    children: Children,
) -> impl IntoView {
    let classes = if class.is_empty() {
        "dtd-card".to_string()
    } else {
        format!("dtd-card {class}")
    };
    view! {
        <div class=classes>{children()}</div>
    }
}
