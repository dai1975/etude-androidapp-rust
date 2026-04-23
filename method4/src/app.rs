use dioxus::prelude::*;
//use log::info;

// pub fn run() {
//     dioxus::launch(App);
// }

#[component]
pub fn App() -> Element {
    let mut status = use_signal(|| "待機中".to_string());
    let mut text = use_signal(String::new);

    rsx! {
        div {
            style: "padding: 20px; font-family: sans-serif;",
            h1 { "Method 4: Dioxus UI" }
            p { "ステータス: {status}" }
            p { "Type some text in Japanese(日本語) to test IME:" }
            input {
                value: "{text}",
                oninput: move |e| {
                    info!("Input changed: {}", e.value());
                    text.set(e.value());
                },
                style: "width: 100%; padding: 10px; font-size: 16px; margin-bottom: 20px;"
            }
            p { "You typed: {text}" }

            if cfg!(target_os = "android") {
                button {
                    onclick: move |_| {
                        let _result = crate::android::start_capture_request(&crate::android::get_plugin());
                        //let _result = crate::android::startCaptureRequest(&crate::android::get_plugin());
                        status.set("capturing...".to_string());
                    },
                    "配信開始(Android)"
                }
            } else {
                p { "受信待機" }
            }
        }
    }
}
