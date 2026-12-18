mod app;
mod auth;
mod backend;
mod components;
mod config;
mod forms;
mod history;
mod pages;
mod router;
mod services;
mod storage;
mod store;
mod sync;
mod theme;
mod view_model;

use app::App;
use leptos::prelude::*;

fn main() {
    console_error_panic_hook::set_once();
    mount_to_body(App);
}
