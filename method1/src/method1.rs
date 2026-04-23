use clap::Parser;
use dioxus::prelude::*;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    #[arg(short, long)]
    mode: String, // "host" or "client"
}

// -----------------------------------------------------------------------------
// 通信用のデータ型
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum SyncEvent {
    NodeSelected(String),
    CounterUpdated(i32),
    DropdownToggled(bool),
    // -------------------------------------------------------------------------
    // NEW: テキスト入力中の状態を同期するイベント
    // -------------------------------------------------------------------------
    TextChanged(String),
}

// ホストモードで Context を使わずにグローバルに送信機を置く
static HOST_TX: OnceLock<tokio::sync::broadcast::Sender<String>> = OnceLock::new();

// -----------------------------------------------------------------------------
// サーバー (Host Mode用) の実装 (axum + WebSocket)
// -----------------------------------------------------------------------------
mod server {
    use axum::{
        extract::{
            ws::{Message, WebSocket, WebSocketUpgrade},
            State,
        },
        routing::get,
        Router,
    };
    use futures_util::{SinkExt, StreamExt};
    use std::sync::Arc;
    use tokio::sync::broadcast;

    struct AppState {
        tx: broadcast::Sender<String>,
    }

    pub async fn run_server(tx: broadcast::Sender<String>) {
        let state = Arc::new(AppState { tx });

        let app = Router::new()
            .route("/ws", get(ws_handler))
            .with_state(state);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:3030")
            .await
            .unwrap();
        println!("Host server listening on 127.0.0.1:3030");
        axum::serve(listener, app).await.unwrap();
    }

    async fn ws_handler(
        ws: WebSocketUpgrade,
        State(state): State<Arc<AppState>>,
    ) -> axum::response::Response {
        ws.on_upgrade(|socket| handle_socket(socket, state))
    }

    async fn handle_socket(socket: WebSocket, state: Arc<AppState>) {
        let (mut sender, mut receiver) = socket.split();
        let mut rx = state.tx.subscribe();

        let mut send_task = tokio::spawn(async move {
            while let Ok(msg) = rx.recv().await {
                if sender.send(Message::Text(msg.into())).await.is_err() {
                    break;
                }
            }
        });

        let mut recv_task = tokio::spawn(async move {
            while let Some(Ok(Message::Text(text))) = receiver.next().await {
                let _ = state.tx.send(text.to_string());
            }
        });

        tokio::select! {
            _ = (&mut send_task) => recv_task.abort(),
            _ = (&mut recv_task) => send_task.abort(),
        }
    }
}

// -----------------------------------------------------------------------------
// クライアント (Client Mode用) の通信クライアント実装
// -----------------------------------------------------------------------------
mod client {
    use super::SyncEvent;
    use futures_util::{SinkExt, StreamExt};
    use tokio::sync::mpsc;
    use tokio_tungstenite::{connect_async, tungstenite::protocol::Message};

    pub async fn connect_to_host(
        mut rx_out: mpsc::Receiver<SyncEvent>,
        tx_in: mpsc::Sender<SyncEvent>,
    ) {
        let url = "ws://127.0.0.1:3030/ws";
        let (ws_stream, _) = match connect_async(url).await {
            Ok(res) => res,
            Err(e) => {
                eprintln!("Failed to connect to host: {}", e);
                return;
            }
        };
        println!("Connected to host at {}", url);

        let (mut write, mut read) = ws_stream.split();

        let send_task = tokio::spawn(async move {
            while let Some(event) = rx_out.recv().await {
                if let Ok(json) = serde_json::to_string(&event) {
                    if write.send(Message::Text(json.into())).await.is_err() {
                        break;
                    }
                }
            }
        });

        let recv_task = tokio::spawn(async move {
            while let Some(Ok(Message::Text(text))) = read.next().await {
                if let Ok(event) = serde_json::from_str::<SyncEvent>(&text) {
                    let _ = tx_in.send(event).await;
                }
            }
        });

        tokio::select! {
            _ = send_task => {},
            _ = recv_task => {},
        }
    }
}

// -----------------------------------------------------------------------------
// UI アプリケーション: 共通の「操作パネル」コンポーネント
// -----------------------------------------------------------------------------

#[component]
fn SharedUI(
    mode: String,
    counter: Signal<i32>,
    selected_node: Signal<String>,
    dropdown_open: Signal<bool>,
    text_content: Signal<String>,
    on_increment: EventHandler<()>,
    on_dropdown_toggle: EventHandler<()>,
    on_select_option: EventHandler<String>,
    on_text_change: EventHandler<String>,
) -> Element {
    let is_host = mode == "host";
    let is_client = mode == "client";
    let bg_color = if is_host { "#ffffff" } else { "#f0f8ff" };
    let title = if is_host {
        "Host (Smartphone) UI"
    } else {
        "Client (OBS Sync) UI"
    };

    rsx! {
        div { padding: "20px", background_color: "{bg_color}", height: "100vh",
            h1 { "{title}" }
            if is_client {
                p { "This window mirrors the host's state, including temporary UI states." }
                p { "Note: This is a read-only view." }
            } else {
                p { "This is the main operating screen." }
            }

            div { margin_bottom: "20px",
                button {
                    disabled: is_client,
                    onclick: move |_| on_increment.call(()),
                    "Increment Data Counter ({counter})"
                }
            }

            // -----------------------------------------------------------------
            // テキスト入力のリアルタイム同期UI
            // -----------------------------------------------------------------
            div { margin_bottom: "20px",
                p { "Type something to sync in real-time:" }
                input {
                    r#type: "text",
                    value: "{text_content}",
                    disabled: is_client,
                    style: "width: 100%; padding: 5px;",
                    oninput: move |evt| {
                        if is_host {
                            on_text_change.call(evt.value());
                        }
                    }
                }
            }

            // -----------------------------------------------------------------
            // カスタムプルダウンメニューのUI
            // -----------------------------------------------------------------
            div { margin_bottom: "20px", position: "relative",
                p { "Select a node to focus (Custom Dropdown):" }
                
                // ドロップダウンのトリガーボタン
                button {
                    disabled: is_client,
                    onclick: move |_| on_dropdown_toggle.call(()),
                    style: "width: 200px; text-align: left; padding: 5px;",
                    "{selected_node} ▼"
                }

                // ドロップダウンが開いている時だけ選択肢を描画する
                if dropdown_open() {
                    div {
                        style: "position: absolute; top: 100%; left: 0; width: 200px; border: 1px solid #ccc; background: white; z-index: 10;",
                        
                        div {
                            style: "padding: 5px; cursor: pointer; border-bottom: 1px solid #eee;",
                            onclick: move |_| {
                                if is_host {
                                    on_select_option.call("Iron Ore".to_string());
                                }
                            },
                            "Iron Ore"
                        }
                        div {
                            style: "padding: 5px; cursor: pointer;",
                            onclick: move |_| {
                                if is_host {
                                    on_select_option.call("Copper Ingot".to_string());
                                }
                            },
                            "Copper Ingot"
                        }
                    }
                }
            }

            hr { style: "margin-top: 100px;" }

            div {
                h2 { "Current State" }
                p { "Data Counter: ", b { "{counter}" } }
                p { "Focused Node: ", b { "{selected_node}" } }
                p { "Dropdown Open: ", b { "{dropdown_open}" } }
            }
        }
    }
}

// -----------------------------------------------------------------------------
// Host Mode Root
// -----------------------------------------------------------------------------
#[component]
fn HostApp() -> Element {
    let mut counter = use_signal(|| 0);
    let mut selected_node = use_signal(|| "None".to_string());
    let mut dropdown_open = use_signal(|| false);
    let mut text_content = use_signal(|| "".to_string());

    let send_event = move |event: SyncEvent| {
        if let Ok(json) = serde_json::to_string(&event) {
            if let Some(tx) = HOST_TX.get() {
                let _ = tx.send(json);
            }
        }
    };

    rsx! {
        SharedUI {
            mode: "host".to_string(),
            counter: counter.clone(),
            selected_node: selected_node.clone(),
            dropdown_open: dropdown_open.clone(),
            text_content: text_content.clone(),
            
            on_increment: move |_| {
                let new_val = counter() + 1;
                counter.set(new_val);
                send_event(SyncEvent::CounterUpdated(new_val));
            },
            on_dropdown_toggle: move |_| {
                let new_state = !dropdown_open();
                dropdown_open.set(new_state);
                send_event(SyncEvent::DropdownToggled(new_state));
            },
            on_select_option: move |node: String| {
                dropdown_open.set(false);
                send_event(SyncEvent::DropdownToggled(false));
                
                selected_node.set(node.clone());
                send_event(SyncEvent::NodeSelected(node));
            },
            on_text_change: move |text: String| {
                text_content.set(text.clone());
                send_event(SyncEvent::TextChanged(text));
            }
        }
    }
}

// -----------------------------------------------------------------------------
// Client Mode Root
// -----------------------------------------------------------------------------
#[component]
fn ClientApp() -> Element {
    let mut counter = use_signal(|| 0);
    let mut selected_node = use_signal(|| "None".to_string());
    let mut dropdown_open = use_signal(|| false);
    let mut text_content = use_signal(|| "".to_string());

    use_coroutine(move |mut _rx_out: UnboundedReceiver<SyncEvent>| {
        let (tx_in, mut rx_in) = tokio::sync::mpsc::channel(100);
        let (_tx_out, rx_out) = tokio::sync::mpsc::channel(100);

        async move {
            tokio::spawn(async move {
                client::connect_to_host(rx_out, tx_in).await;
            });

            while let Some(event) = rx_in.recv().await {
                match event {
                    SyncEvent::CounterUpdated(val) => {
                        counter.set(val);
                    }
                    SyncEvent::NodeSelected(node) => {
                        selected_node.set(node);
                    }
                    SyncEvent::DropdownToggled(is_open) => {
                        dropdown_open.set(is_open);
                    }
                    SyncEvent::TextChanged(text) => {
                        text_content.set(text);
                    }
                }
            }
        }
    });

    rsx! {
        SharedUI {
            mode: "client".to_string(),
            counter: counter.clone(),
            selected_node: selected_node.clone(),
            dropdown_open: dropdown_open.clone(),
            text_content: text_content.clone(),
            
            on_increment: move |_| {},
            on_dropdown_toggle: move |_| {},
            on_select_option: move |_| {},
            on_text_change: move |_| {}
        }
    }
}

// -----------------------------------------------------------------------------
// Main
// -----------------------------------------------------------------------------

pub fn run(mode: String) {
    dioxus_logger::init(tracing::Level::INFO).expect("failed to init logger");

    if mode == "host" {
        println!("Starting in HOST mode...");

        let (tx, _) = tokio::sync::broadcast::channel::<String>(100);
        let tx_clone = tx.clone();
        
        let _ = HOST_TX.set(tx);

        std::thread::spawn(move || {
            let rt = tokio::runtime::Runtime::new().unwrap();
            rt.block_on(async {
                server::run_server(tx_clone).await;
            });
        });

        let config = dioxus::desktop::Config::new()
            .with_custom_head(r#"<style>body { margin: 0; padding: 0; }</style>"#.to_string());

        dioxus::LaunchBuilder::desktop().with_cfg(config).launch(HostApp);
    } else if mode == "client" {
        println!("Starting in CLIENT mode...");
        
        let config = dioxus::desktop::Config::new()
            .with_custom_head(r#"<style>body { margin: 0; padding: 0; }</style>"#.to_string());

        dioxus::LaunchBuilder::desktop().with_cfg(config).launch(ClientApp);
    } else {
        eprintln!("Invalid mode. Use --mode host or --mode client");
    }
}
