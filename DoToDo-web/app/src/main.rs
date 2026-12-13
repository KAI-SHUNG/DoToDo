mod app;
mod auth;
mod backend;
mod config;
mod pages;
mod store;
mod sync;
mod theme;

use app::App;
use leptos::prelude::*;

fn main() {
    console_error_panic_hook::set_once();
    mount_to_body(App);
}
