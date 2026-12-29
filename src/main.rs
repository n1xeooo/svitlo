#![windows_subsystem = "windows"]

mod api;
mod app;
mod canvas;
mod config;
mod http;
mod i18n;
mod model;
mod notify;
mod poe;
mod settings;
mod time;
mod toast;
mod update;
mod view;

fn main() {
    let arg = std::env::args().nth(1);
    if arg.as_deref() == Some(update::SELF_TEST) {
        std::process::exit(canvas::Painter::new().is_err() as i32);
    }
    app::run(arg.as_deref() == Some(update::AFTER_UPDATE));
}
