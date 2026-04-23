use dioxus::prelude::*;
use method4::app::App;

#[cfg(not(target_os = "android"))]
fn main() {
    dioxus::launch(App);
}

#[cfg(target_os = "android")]
fn main() {
    android_logger::init_once(
        android_logger::Config::default()
            .with_tag("METHOD4")
            .with_max_level(log::LevelFilter::Trace),
    );
    dioxus::launch(App);
}
