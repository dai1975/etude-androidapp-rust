use dioxus::prelude::*;
use axum::Router;
use dioxus_liveview::LiveviewRouter;
use std::sync::OnceLock;
use tokio::sync::broadcast;

// LiveView であっても、"単一のVirtualDom" になるわけではありません。
// Dioxus LiveView は「接続してきたクライアント(WebSocket) 1つにつき、1つの VirtualDom を生成する」
// というアーキテクチャになっています。
// そのため、「OBSの画面とスマホの画面で全く同じ状態を共有したい」場合は、
// 各 VirtualDom の外側にある「グローバルな状態（GlobalSignal等）」を使う必要があります。

static COUNTER: GlobalSignal<i32> = Signal::global(|| 0);
static SELECTED_NODE: GlobalSignal<String> = Signal::global(|| "None".to_string());
// HTML標準の<select>は開閉状態を同期できないため、引き続きカスタムUIにします。
// しかし今回は LiveView なので、この Signal が変われば勝手に全クライアントにDOM差分が飛びます。
static DROPDOWN_OPEN: GlobalSignal<bool> = Signal::global(|| false);
static TEXT_CONTENT: GlobalSignal<String> = Signal::global(|| "".to_string());

#[component]
fn SharedApp() -> Element {
    // 自身が「スマホ(Host)のWebView」としてレンダリングされているのか、
    // 「OBS(Client)のブラウザソース」としてレンダリングされているのかを判定する仕組み。
    // （今回は単純化のため、一旦すべての画面で同じUIを出し、操作も可能としています。
    //   実際には、URLのクエリパラメータ ?role=obs などをパースして
    //   ボタンの `disabled` などを切り替える処理をここに入れます）

    rsx! {
        div { padding: "20px", background_color: "#ffffff", height: "100vh",
            h1 { "LiveView Sync UI" }
            p { "This state is shared across all connected clients." }
            p { "Open this URL in OBS Browser Source or your phone!" }

            div { margin_bottom: "20px",
                button {
                    onclick: move |_| *COUNTER.write() += 1,
                    "Increment Data Counter ({COUNTER})"
                }
            }

            // テキスト入力のリアルタイム同期UI
            div { margin_bottom: "20px",
                p { "Type something to sync in real-time:" }
                input {
                    r#type: "text",
                    value: "{TEXT_CONTENT}",
                    style: "width: 100%; padding: 5px;",
                    oninput: move |evt| {
                        *TEXT_CONTENT.write() = evt.value();
                    }
                }
            }

            // カスタムプルダウンメニューのUI
            div { margin_bottom: "20px", position: "relative",
                p { "Select a node to focus (Custom Dropdown):" }
                
                button {
                    onclick: move |_| *DROPDOWN_OPEN.write() = !DROPDOWN_OPEN(),
                    style: "width: 200px; text-align: left; padding: 5px;",
                    "{SELECTED_NODE} ▼"
                }

                if DROPDOWN_OPEN() {
                    div {
                        style: "position: absolute; top: 100%; left: 0; width: 200px; border: 1px solid #ccc; background: white; z-index: 10;",
                        
                        div {
                            style: "padding: 5px; cursor: pointer; border-bottom: 1px solid #eee;",
                            onclick: move |_| {
                                *SELECTED_NODE.write() = "Iron Ore".to_string();
                                *DROPDOWN_OPEN.write() = false;
                            },
                            "Iron Ore"
                        }
                        div {
                            style: "padding: 5px; cursor: pointer;",
                            onclick: move |_| {
                                *SELECTED_NODE.write() = "Copper Ingot".to_string();
                                *DROPDOWN_OPEN.write() = false;
                            },
                            "Copper Ingot"
                        }
                    }
                }
            }

            hr { style: "margin-top: 100px;" }

            div {
                h2 { "Current State" }
                p { "Data Counter: ", b { "{COUNTER}" } }
                p { "Focused Node: ", b { "{SELECTED_NODE}" } }
                p { "Dropdown Open: ", b { "{DROPDOWN_OPEN}" } }
            }
        }
    }
}

pub fn run(mode: String) {
    dioxus_logger::init(tracing::Level::INFO).expect("failed to init logger");

    if mode == "host" {
        println!("Starting in HOST mode (LiveView Server)...");
        
        // Dioxus 0.7のDesktopでは、tokioランタイム内でAxumを動かしつつ、
        // メインスレッドではDesktopのウィンドウを立ち上げることができます。

        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .unwrap();
                
            rt.block_on(async {
                let addr: std::net::SocketAddr = ([127, 0, 0, 1], 3030).into();
                
                // LiveviewRouterの拡張を使って、"/" エンドポイントに SharedApp を紐付ける
                let app = Router::new().with_app("/", SharedApp);

                println!("LiveView Server listening on http://{}", addr);
                let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
                axum::serve(listener, app.into_make_service()).await.unwrap();
            });
        });

        // 自分自身（Host）もUIとして SharedApp を表示する
        let config = dioxus::desktop::Config::new()
            .with_custom_head(r#"<style>body { margin: 0; padding: 0; }</style>"#.to_string());
        dioxus::LaunchBuilder::desktop().with_cfg(config).launch(SharedApp);

    } else if mode == "client" {
        println!("Starting in CLIENT mode...");
        println!("For Method 2, you don't need a dedicated client app!");
        println!("Just open http://127.0.0.1:3030 in your browser or OBS Browser Source.");
        
        // 検証用にWebViewを立ち上げてそこを開くようにする
        let config = dioxus::desktop::Config::new()
            .with_custom_index(r#"
            <!DOCTYPE html>
            <html>
            <head><style>body { margin: 0; padding: 0; }</style></head>
            <body>
                <h1>Redirecting to LiveView...</h1>
                <script>window.location.href = "http://127.0.0.1:3030";</script>
            </body>
            </html>
            "#.to_string());

        dioxus::LaunchBuilder::desktop().with_cfg(config).launch(|| rsx!{});
    } else {
        eprintln!("Invalid mode. Use --mode host or --mode client");
    }
}
