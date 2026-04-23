use clap::Parser;
use eframe::egui;
use eframe::epaint::ColorImage;
use log::{info, warn};
use method3::protocol::Message;
use std::sync::Arc;
use std::sync::mpsc;
use tokio::io::AsyncReadExt;
use tokio::net::TcpListener;
use tokio::runtime::Runtime;

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    #[arg(short, long, default_value = "0.0.0.0:8080")]
    bind: String,
}

fn main() -> eframe::Result<()> {
    env_logger::init();
    let args = Args::parse();

    let rt = Arc::new(Runtime::new().expect("Failed to create Tokio runtime"));

    let (tx, rx) = mpsc::channel();

    let bind_addr = args.bind.clone();
    rt.spawn(async move {
        let listener = match TcpListener::bind(&bind_addr).await {
            Ok(l) => l,
            Err(e) => {
                log::error!("Failed to bind TCP listener: {}", e);
                return;
            }
        };
        info!(
            "Successfully bound TCP listener to: {}",
            listener.local_addr().unwrap()
        );

        loop {
            match listener.accept().await {
                Ok((mut socket, addr)) => {
                    info!("Accepted connection from: {}", addr);
                    let tx = tx.clone();
                    tokio::spawn(async move {
                        loop {
                            let mut len_buf = [0u8; 4];
                            if let Err(_) = socket.read_exact(&mut len_buf).await {
                                info!("Client {} disconnected (failed to read length)", addr);
                                break;
                            }
                            let len = u32::from_le_bytes(len_buf) as usize;

                            let mut buf = vec![0u8; len];
                            if let Err(_) = socket.read_exact(&mut buf).await {
                                info!("Client {} disconnected (failed to read payload)", addr);
                                break;
                            }

                            if let Ok(msg) = bincode::deserialize::<Message>(&buf) {
                                if tx.send(msg).is_err() {
                                    break;
                                }
                            } else {
                                warn!("Failed to deserialize message of length {}", len);
                            }
                        }
                    });
                }
                Err(e) => log::error!("Failed to accept connection: {}", e),
            }
        }
    });

    info!("Starting Receiver UI...");

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([800.0, 600.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Method3 Client (Receiver)",
        options,
        Box::new(move |cc| {
            method3::setup_fonts(&cc.egui_ctx);
            Ok(Box::new(ReceiverApp::new(rx, rt)))
        }),
    )
}

struct ReceiverApp {
    rx: mpsc::Receiver<Message>,
    _rt: Arc<Runtime>, // Keep the runtime alive
    frame_buffer: Option<ColorImage>,
    texture: Option<egui::TextureHandle>,
}

impl ReceiverApp {
    fn new(rx: mpsc::Receiver<Message>, rt: Arc<Runtime>) -> Self {
        Self {
            rx,
            _rt: rt,
            frame_buffer: None,
            texture: None,
        }
    }

    fn apply_message(&mut self, msg: Message) {
        match msg {
            Message::FullFrame {
                width,
                height,
                pixels,
            } => {
                let img = color_image_from_rgba(width as usize, height as usize, &pixels);
                self.frame_buffer = Some(img);
            }
            Message::DeltaFrame {
                x,
                y,
                width,
                height,
                pixels,
            } => {
                if let Some(fb) = &mut self.frame_buffer {
                    let min_x = x as usize;
                    let min_y = y as usize;
                    let max_x = min_x + width as usize;
                    let max_y = min_y + height as usize;
                    let fb_width = fb.width();

                    // Basic bounds check
                    if max_x <= fb_width && max_y <= fb.height() {
                        let mut px_idx = 0;
                        for py in min_y..max_y {
                            for px in min_x..max_x {
                                let fb_idx = py * fb_width + px;
                                fb.pixels[fb_idx] = egui::Color32::from_rgba_unmultiplied(
                                    pixels[px_idx],
                                    pixels[px_idx + 1],
                                    pixels[px_idx + 2],
                                    pixels[px_idx + 3],
                                );
                                px_idx += 4;
                            }
                        }
                    }
                }
            }
        }
    }
}

fn color_image_from_rgba(width: usize, height: usize, rgba: &[u8]) -> ColorImage {
    let mut pixels = Vec::with_capacity(width * height);
    for chunk in rgba.chunks_exact(4) {
        pixels.push(egui::Color32::from_rgba_unmultiplied(
            chunk[0], chunk[1], chunk[2], chunk[3],
        ));
    }
    ColorImage {
        size: [width, height],
        pixels,
    }
}

impl eframe::App for ReceiverApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut updated = false;

        while let Ok(msg) = self.rx.try_recv() {
            self.apply_message(msg);
            updated = true;
        }

        if updated {
            if let Some(fb) = &self.frame_buffer {
                self.texture = Some(ctx.load_texture(
                    "remote_screen",
                    fb.clone(),
                    egui::TextureOptions::LINEAR,
                ));
            }
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Method 3 Client (Windows Receiver)");

            if let Some(tex) = &self.texture {
                ui.image((tex.id(), tex.size_vec2()));
            } else {
                ui.label("Waiting for video stream...");
            }
        });

        // Request repaint continuously to poll UDP
        ctx.request_repaint();
    }
}
