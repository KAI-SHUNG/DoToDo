use crate::auth::StoredCredential;
use crate::services::AuthService;
use dotodo_ui::{LoginCard, LoginSubmit};
use leptos::prelude::*;

#[component]
pub fn LoginPage(
    api_base: String,
    auth: AuthService,
    on_logged_in: Callback<StoredCredential>,
) -> impl IntoView {
    let (loading, set_loading) = signal(false);
    let (error, set_error) = signal(Option::<String>::None);
    let auth_sv = StoredValue::new(auth);
    let api_base_sv = StoredValue::new(api_base);

    let handle_submit = Callback::new(move |sub: LoginSubmit| {
        let auth = auth_sv.get_value();
        let api_base = api_base_sv.get_value();
        set_loading.set(true);
        set_error.set(None);

        wasm_bindgen_futures::spawn_local(async move {
            match auth.login(&api_base, sub.password, sub.public_device).await {
                Ok(cred) => {
                    set_loading.set(false);
                    on_logged_in.run(cred);
                }
                Err(err) => {
                    set_loading.set(false);
                    set_error.set(Some(err.to_string()));
                }
            }
        });
    });

    view! {
        <div class="web-login-wrap">
            <LoginCard
                show_server_url=false
                loading=Signal::derive(move || loading.get())
                error=Signal::derive(move || error.get())
                on_submit=handle_submit
            />
        </div>
    }
}
