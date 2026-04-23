use eframe::egui;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::runtime::Runtime;

pub mod diff;
pub mod protocol;
pub mod test_used_rect;
pub mod test_wgpu;

pub fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    fonts.font_data.insert(
        "NotoSansJP".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/NotoSansJP-Regular.ttf"
        ))),
    );

    fonts
        .families
        .get_mut(&egui::FontFamily::Proportional)
        .unwrap()
        .insert(0, "NotoSansJP".to_owned());

    fonts
        .families
        .get_mut(&egui::FontFamily::Monospace)
        .unwrap()
        .insert(0, "NotoSansJP".to_owned());

    ctx.set_fonts(fonts);
}

pub struct HostApp {
    target_addr: String,
    counter: i32,
    text_input: String,
    combo_selected: usize,
    rt: Arc<Runtime>,
    last_used_rect: Option<egui::Rect>,
    last_image: Option<eframe::epaint::ColorImage>,
    last_screenshot_request: Instant,
}

impl HostApp {
    pub fn new(cc: &eframe::CreationContext<'_>, target_addr: String) -> Self {
        setup_fonts(&cc.egui_ctx);

        let rt = Arc::new(Runtime::new().expect("Failed to create Tokio runtime"));

        Self {
            target_addr,
            counter: 0,
            text_input: String::new(),
            combo_selected: 0,
            rt,
            last_used_rect: None,
            last_image: None,
            last_screenshot_request: Instant::now(),
        }
    }
}

impl eframe::App for HostApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut new_image = None;

        ctx.input(|i| {
            for event in &i.events {
                if let egui::Event::Screenshot { image, .. } = event {
                    new_image = Some(image.as_ref().clone());
                }
            }
        });

        if let Some(img) = new_image {
            let prev_img_opt = self.last_image.clone();
            let current_img = img.clone();
            let target_addr = self.target_addr.clone();

            // Spawn blocking task so diff calculation doesn't lag UI
            self.rt.spawn_blocking(move || {
                let message = if let Some(prev_img) = prev_img_opt {
                    if let Some(dirty_rect) = diff::find_dirty_rect(&prev_img, &current_img) {
                        log::info!("Dirty rect found: {:?}", dirty_rect);
                        let cropped = diff::crop_image(&current_img, dirty_rect);
                        Some(protocol::Message::DeltaFrame {
                            x: dirty_rect.min.x as u32,
                            y: dirty_rect.min.y as u32,
                            width: dirty_rect.width() as u32,
                            height: dirty_rect.height() as u32,
                            pixels: cropped,
                        })
                    } else {
                        None
                    }
                } else {
                    log::info!(
                        "First screenshot captured. Size: {}x{}",
                        current_img.width(),
                        current_img.height()
                    );
                    Some(protocol::Message::FullFrame {
                        width: current_img.width() as u32,
                        height: current_img.height() as u32,
                        pixels: diff::color_image_to_rgba(&current_img),
                    })
                };

                if let Some(msg) = message {
                    let msg_type = std::mem::discriminant(&msg);
                    if let Ok(bytes) = bincode::serialize(&msg) {
                        // Use std::net::TcpStream for synchronous block
                        if let Ok(mut stream) = std::net::TcpStream::connect(&target_addr) {
                            use std::io::Write;
                            let len = bytes.len() as u32;
                            if stream.write_all(&len.to_le_bytes()).is_ok() {
                                match stream.write_all(&bytes) {
                                    Ok(_) => log::info!(
                                        "Successfully sent {} bytes ({:?}) to {}",
                                        bytes.len(),
                                        msg_type,
                                        target_addr
                                    ),
                                    Err(e) => log::error!("Failed to send TCP packet: {}", e),
                                }
                            }
                        } else {
                            log::warn!("Could not connect to TCP {}", target_addr);
                        }
                    } else {
                        log::error!("Failed to serialize message");
                    }
                }
            });

            self.last_image = Some(img);
        }

        // Just to simulate changes automatically for testing Dirty Rects
        self.counter += 1;

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Method 3 Host (Android Sender) - 日本語テスト");

            ui.horizontal(|ui| {
                ui.label("Target Address (宛先IP:ポート):");
                ui.text_edit_singleline(&mut self.target_addr);
            });

            ui.separator();

            ui.label(format!("Auto Counter (自動カウンタ): {}", self.counter));

            ui.horizontal(|ui| {
                ui.label("Text input (テキスト入力):");
                ui.text_edit_singleline(&mut self.text_input);
            });

            ui.horizontal(|ui| {
                ui.label("Combo box (選択):");
                egui::ComboBox::from_id_source("my_combobox")
                    .selected_text(format!("選択肢 {}", self.combo_selected))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.combo_selected, 0, "選択肢 0");
                        ui.selectable_value(&mut self.combo_selected, 1, "選択肢 1");
                        ui.selectable_value(&mut self.combo_selected, 2, "選択肢 2");
                    });
            });

            ui.separator();

            ui.label("Scroll Area (スクロール領域):");
            egui::ScrollArea::vertical()
                .max_height(100.0)
                .show(ui, |ui| {
                    for i in 1..=20 {
                        ui.label(format!(
                            "スクロール項目 {} - これは日本語の長いテキストを表示してスクロール更新をテストするためのものです",
                            i
                        ));
                    }
                });

            ui.separator();

            if ui.button("Click me! (クリックしてね)").clicked() {
                self.text_input = "Button clicked! (ボタンが押されました)".to_string();
            }
        });

        self.last_used_rect = Some(ctx.used_rect());

        let now = Instant::now();
        // Limit to ~30 FPS (33ms per frame)
        if now.duration_since(self.last_screenshot_request) >= Duration::from_millis(33) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            self.last_screenshot_request = now;
        }

        // Still request repaint so the UI itself is responsive, but we only screenshot periodically
        ctx.request_repaint();
    }
}

// Android entry point

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    unsafe {
        std::env::set_var("RUST_BACKTRACE", "full");
    }
    android_logger::init_once(
        android_logger::Config::default().with_max_level(log::LevelFilter::Info),
    );

    let options = eframe::NativeOptions {
        android_app: Some(app),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    let _ = eframe::run_native(
        "Method3 Host",
        options,
        Box::new(|cc| Ok(Box::new(HostApp::new(cc, "192.168.0.100:8080".to_string())))),
    );
}
