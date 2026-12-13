use leptos::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonVariant {
    #[default]
    Default,
    Primary,
    Danger,
}

#[component]
pub fn Button(
    #[prop(default = ButtonVariant::Default)] variant: ButtonVariant,
    #[prop(default = "button")] button_type: &'static str,
    #[prop(optional, into)] disabled: Signal<bool>,
    #[prop(optional, into)] class: String,
    #[prop(optional)] on_click: Option<Callback<()>>,
    children: Children,
) -> impl IntoView {
    let variant_cls = match variant {
        ButtonVariant::Default => "dtd-btn",
        ButtonVariant::Primary => "dtd-btn dtd-btn-primary",
        ButtonVariant::Danger => "dtd-btn dtd-btn-danger",
    };
    let classes = if class.is_empty() {
        variant_cls.to_string()
    } else {
        format!("{variant_cls} {class}")
    };

    view! {
        <button
            type=button_type
            class=classes
            disabled=move || disabled.get()
            on:click=move |_| {
                if let Some(cb) = on_click {
                    cb.run(());
                }
            }
        >
            {children()}
        </button>
    }
}

#[component]
pub fn IconButton(
    #[prop(into)] label: String,
    #[prop(optional, into)] disabled: Signal<bool>,
    #[prop(optional, into)] class: String,
    #[prop(optional)] on_click: Option<Callback<()>>,
    children: Children,
) -> impl IntoView {
    let classes = if class.is_empty() {
        "dtd-icon-btn".to_string()
    } else {
        format!("dtd-icon-btn {class}")
    };

    view! {
        <button
            type="button"
            class=classes
            aria-label=label.clone()
            title=label
            disabled=move || disabled.get()
            on:click=move |_| {
                if let Some(cb) = on_click {
                    cb.run(());
                }
            }
        >
            {children()}
        </button>
    }
}
