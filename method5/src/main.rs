use makepad_widgets::*;
use srt_mpegts::{SrtRole, SrtServiceConfig};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

pub mod encoder;
pub mod transport;
use encoder::{VideoEncoder, VideoEncoderConfig};
use transport::{SrtTransport, StreamTransport};

const BUILD_MARKER: &str = "method5 build r30";
const SRT_PORT: u16 = 9000;
const DEFAULT_SRT_ROLE: SrtRole = SrtRole::Listener;
const DEFAULT_SRT_CALLER_PEER: Option<SocketAddr> = None;
const DEFAULT_SRT_STREAM_ID: &str = "#!::r=live/techdemo-obsview/method5,m=publish";
const DEFAULT_SRT_TSBPD_DELAY_MS: u16 = 120;
const DEFAULT_SRT_DEBUG: bool = true;
const DEFAULT_VIDEO_BITRATE: i32 = 3_000_000;
const DEFAULT_VIDEO_FRAME_RATE: i32 = 30;
const DEFAULT_VIDEO_I_FRAME_INTERVAL: i32 = 1;
const DEFAULT_PORTRAIT_STREAM_SIZE: (i32, i32) = (720, 1280);
const DEFAULT_LANDSCAPE_STREAM_SIZE: (i32, i32) = (1280, 720);

#[derive(Clone, Debug)]
struct StreamSizePreset {
    portrait: (i32, i32),
    landscape: (i32, i32),
}

impl StreamSizePreset {
    fn dimensions_for(&self, window_size: DVec2) -> (i32, i32) {
        if window_size.y >= window_size.x {
            self.portrait
        } else {
            self.landscape
        }
    }
}

#[derive(Clone, Debug)]
struct AppConfig {
    srt_role: SrtRole,
    bind_addr: SocketAddr,
    peer_addr: Option<SocketAddr>,
    stream_id: &'static str,
    tsbpd_delay_ms: u16,
    srt_debug: bool,
    encoder: VideoEncoderConfig,
    stream_size: StreamSizePreset,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            srt_role: DEFAULT_SRT_ROLE,
            bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), SRT_PORT),
            peer_addr: DEFAULT_SRT_CALLER_PEER,
            stream_id: DEFAULT_SRT_STREAM_ID,
            tsbpd_delay_ms: DEFAULT_SRT_TSBPD_DELAY_MS,
            srt_debug: DEFAULT_SRT_DEBUG,
            encoder: VideoEncoderConfig {
                bitrate: DEFAULT_VIDEO_BITRATE,
                frame_rate: DEFAULT_VIDEO_FRAME_RATE,
                i_frame_interval: DEFAULT_VIDEO_I_FRAME_INTERVAL,
            },
            stream_size: StreamSizePreset {
                portrait: DEFAULT_PORTRAIT_STREAM_SIZE,
                landscape: DEFAULT_LANDSCAPE_STREAM_SIZE,
            },
        }
    }
}

impl AppConfig {
    fn stream_dimensions(&self, window_size: DVec2) -> (i32, i32) {
        self.stream_size.dimensions_for(window_size)
    }

    fn build_srt_config(&self) -> SrtServiceConfig {
        let mut config = SrtServiceConfig::new(self.srt_role, self.bind_addr)
            .with_stream_id(self.stream_id)
            .with_tsbpd_delay_ms(self.tsbpd_delay_ms)
            .with_debug(self.srt_debug);
        if let Some(peer_addr) = self.peer_addr {
            config = config.with_peer_addr(peer_addr);
        }
        config
    }

    fn build_transport(&self) -> Box<dyn StreamTransport> {
        Box::new(SrtTransport::new(self.build_srt_config()))
    }

    fn build_label_text(&self) -> String {
        format!(
            "{}\nrole={} stream={}x{}|{}x{} enc={}fps {}kbps ifr={} tsbpd={}ms",
            BUILD_MARKER,
            self.srt_role.as_str(),
            self.stream_size.portrait.0,
            self.stream_size.portrait.1,
            self.stream_size.landscape.0,
            self.stream_size.landscape.1,
            self.encoder.frame_rate,
            self.encoder.bitrate / 1000,
            self.encoder.i_frame_interval,
            self.tsbpd_delay_ms
        )
    }
}

fn url_encode_query_value(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char)
            }
            _ => {
                encoded.push('%');
                encoded.push_str(&format!("{byte:02X}"));
            }
        }
    }
    encoded
}

app_main!(App);

script_mod! {
    use mod.prelude.widgets.*

    mod.widgets.FlippedCachedView = mod.widgets.CachedView {
        draw_bg +: {
            pixel: fn() -> vec4 {
                let uv = self.pos * self.scale + self.shift;
                return self.image.sample(vec2(
                    uv.x,
                    1.0 - uv.y
                ))
            }
        }
    }

    let app = startup() do #(App::script_component(vm)) {
        ui: Root {
            main_window := Window {
                pass.clear_color: vec4(0.12, 0.12, 0.14, 1.0)
                window.inner_size: vec2(1280, 720)

                body +: {
                    capture_view := mod.widgets.FlippedCachedView {
                        width: Fill
                        height: Fill

                        ScrollYView {
                            width: Fill
                            height: Fill
                            flow: Down
                            spacing: 14
                            padding: 20
                            show_bg: true
                            draw_bg.color: #1e1e1e

                            Label {
                                draw_text.color: #fff
                                draw_text.text_style: theme.font_regular { font_size: 24.0 }
                                text: "Method 5: Makepad IME + Encoder Test"
                            }

                            build_label := Label {
                                draw_text.color: #f66
                                draw_text.text_style: theme.font_regular { font_size: 18.0 }
                                text: ""
                            }

                            View {
                                width: Fill
                                height: Fit
                                flow: Right
                                spacing: 12

                                Label {
                                    width: Fit
                                    draw_text.color: #fc6
                                    draw_text.text_style: theme.font_regular { font_size: 16.0 }
                                    text: "Test Dropdown:"
                                }

                                test_dropdown := DropDown {
                                    width: 180
                                    labels: ["Option A" "Option B" "Option C"]
                                }
                            }

                            dropdown_label := Label {
                                draw_text.color: #fc6
                                draw_text.text_style: theme.font_regular { font_size: 14.0 }
                                text: "Dropdown: Option A (0)"
                            }

                            Label {
                                draw_text.color: #fff
                                draw_text.text_style: theme.font_regular { font_size: 20.0 }
                                text: "日本語表示テスト: こんにちは、世界！"
                            }

                            TextInput {
                                width: Fill
                                height: 130
                                draw_text.color: #fff
                                draw_text.text_style: theme.font_regular { font_size: 16.0 }
                                is_multiline: true
                                empty_text: "日本語を入力してください..."
                            }

                            View { height: 40 }

                            Label {
                                draw_text.color: #0f0
                                draw_text.text_style: theme.font_regular { font_size: 18.0 }
                                text: "Hardware Encoder Status:"
                            }

                            fps_label := Label {
                                draw_text.color: #0f0
                                draw_text.text_style: theme.font_regular { font_size: 16.0 }
                                text: "FPS: 0.00"
                            }

                            packet_label := Label {
                                draw_text.color: #0f0
                                draw_text.text_style: theme.font_regular { font_size: 16.0 }
                                text: "Total Packets: 0"
                            }

                            size_label := Label {
                                draw_text.color: #0f0
                                draw_text.text_style: theme.font_regular { font_size: 16.0 }
                                text: "Last Size: 0 bytes"
                            }

                            texture_label := Label {
                                draw_text.color: #8cf
                                draw_text.text_style: theme.font_regular { font_size: 14.0 }
                                text: "Texture: none"
                            }

                            srt_label := Label {
                                draw_text.color: #fc6
                                draw_text.text_style: theme.font_regular { font_size: 14.0 }
                                text: "SRT: idle"
                            }
                        }
                    }
                }
            }
        }
    }
    app
}

#[derive(Script, ScriptHook)]
pub struct App {
    #[live]
    ui: WidgetRef,
    #[rust]
    encoder: VideoEncoder,
    #[rust]
    transport: Option<Box<dyn StreamTransport>>,
    #[rust]
    config: AppConfig,
    #[rust]
    selected_test_option: usize,
}

impl MatchEvent for App {
    fn handle_actions(&mut self, cx: &mut Cx, actions: &Actions) {
        if let Some(selected) = self.ui.drop_down(cx, ids!(test_dropdown)).selected(actions) {
            self.selected_test_option = selected;
            let label = match selected {
                0 => "Option A",
                1 => "Option B",
                2 => "Option C",
                _ => "Unknown",
            };
            self.ui
                .label(cx, ids!(dropdown_label))
                .set_text(cx, &format!("Dropdown: {label} ({selected})"));
            makepad_widgets::log!("{BUILD_MARKER} dropdown changed: {label} ({selected})");
        }
    }

    fn handle_startup(&mut self, cx: &mut Cx) {
        self.encoder.set_config(self.config.encoder.clone());
        let mut transport = self.config.build_transport();
        let mode_label = transport.mode_label();
        let transport_name = transport.transport_name();
        self.ui
            .drop_down(cx, ids!(test_dropdown))
            .set_selected_item(cx, self.selected_test_option);
        self.ui
            .label(cx, ids!(dropdown_label))
            .set_text(cx, "Dropdown: Option A (0)");

        makepad_widgets::log!(
            "{} startup: transport={} mode={} bind={}, peer={:?}, stream_id={}, stream={}x{}|{}x{}, enc={}fps {}bps ifr={}, tsbpd={}ms",
            BUILD_MARKER,
            transport_name,
            mode_label,
            self.config.bind_addr,
            self.config.peer_addr,
            self.config.stream_id,
            self.config.stream_size.portrait.0,
            self.config.stream_size.portrait.1,
            self.config.stream_size.landscape.0,
            self.config.stream_size.landscape.1,
            self.config.encoder.frame_rate,
            self.config.encoder.bitrate,
            self.config.encoder.i_frame_interval,
            self.config.tsbpd_delay_ms
        );

        match transport.start() {
            Ok(()) => {
                let status = transport.status();
                let obs_input_hint = match self.config.srt_role {
                    SrtRole::Listener => format!(
                        "simple=srt://PHONE_LAN_IP:{}?mode=caller&latency={}\nadvanced=srt://PHONE_LAN_IP:{}?mode=caller&latency={}&srt_streamid={}",
                        self.config.bind_addr.port(),
                        u32::from(self.config.tsbpd_delay_ms) * 1000,
                        self.config.bind_addr.port(),
                        u32::from(self.config.tsbpd_delay_ms) * 1000,
                        url_encode_query_value(self.config.stream_id)
                    ),
                    SrtRole::Caller => format!(
                        "srt://0.0.0.0:{}?mode=listener&latency={}&timeout=5000000",
                        self.config.bind_addr.port(),
                        u32::from(self.config.tsbpd_delay_ms) * 1000
                    ),
                };
                makepad_widgets::log!(
                    "{} {} transport started on {} as {}",
                    BUILD_MARKER,
                    transport_name,
                    status.bind_addr.unwrap_or(self.config.bind_addr),
                    mode_label
                );
                makepad_widgets::log!(
                    "{} OBS media source hint: input={}",
                    BUILD_MARKER,
                    obs_input_hint
                );
                self.transport = Some(transport);
            }
            Err(err) => {
                makepad_widgets::log!(
                    "{} failed to start {} transport: {}",
                    BUILD_MARKER,
                    transport_name,
                    err
                );
            self.transport = None;
            }
        }
    }
}

impl AppMain for App {
    fn script_mod(vm: &mut ScriptVm) -> ScriptValue {
        ::makepad_widgets::script_mod(vm);
        self::script_mod(vm)
    }

    fn handle_event(&mut self, cx: &mut Cx, event: &Event) {
        self.match_event(cx, event);
        self.ui.handle_event(cx, event, &mut Scope::empty());

        match event {
            Event::NextFrame(ne) => {
                let capture_view = self.ui.view(cx, ids!(capture_view));
                let window_size = self.ui.window(cx, ids!(main_window)).get_inner_size(cx);
                #[cfg(target_os = "android")]
                let dpi_factor = cx.get_dpi_factor_of(&capture_view.area()).max(1.0);
                let (encoder_width, encoder_height) = self.config.stream_dimensions(window_size);
                let texture_status = if let Some(texture_id) = capture_view.cached_texture_id() {
                    #[cfg(target_os = "android")]
                    {
                        let gl_texture = cx.textures[texture_id].os.gl_texture.unwrap_or(0);
                        if let Some(transport) = self.transport.as_ref() {
                            self.encoder.encode_frame(
                                gl_texture,
                                ne.time,
                                encoder_width,
                                encoder_height,
                                &mut |packet| {
                                    if let Err(err) = transport.send(packet) {
                                        makepad_widgets::log!(
                                            "{} transport send failed: {}",
                                            BUILD_MARKER,
                                            err
                                        );
                                    }
                                },
                            );
                        } else {
                            self.encoder.encode_frame(
                                gl_texture,
                                ne.time,
                                encoder_width,
                                encoder_height,
                                &mut |_| {},
                            );
                        }
                        format!(
                            "TextureId: {:?},\n  GL: {},\n  Stream: {}x{},\n  Window: {:.0}x{:.0},\n  DPI: {:.2}",
                            texture_id,
                            gl_texture,
                            encoder_width,
                            encoder_height,
                            window_size.x,
                            window_size.y,
                            dpi_factor
                        )
                    }
                    #[cfg(not(target_os = "android"))]
                    {
                        if let Some(transport) = self.transport.as_ref() {
                            self.encoder.encode_frame(
                                0,
                                ne.time,
                                encoder_width,
                                encoder_height,
                                &mut |packet| {
                                    if let Err(err) = transport.send(packet) {
                                        makepad_widgets::log!(
                                            "{} transport send failed: {}",
                                            BUILD_MARKER,
                                            err
                                        );
                                    }
                                },
                            );
                        } else {
                            self.encoder.encode_frame(
                                0,
                                ne.time,
                                encoder_width,
                                encoder_height,
                                &mut |_| {},
                            );
                        }
                        format!("TextureId: {:?}", texture_id)
                    }
                } else {
                    "Texture: waiting for cache".to_string()
                };

                let srt_status = if let Some(transport) = self.transport.as_ref() {
                    let status = transport.status();
                    format!(
                        "Transport: {}\n  mode={}\n  bind={:?}\n  peer={:?}\n  state={}\n  tx={}pkts {}B\n  rx={}pkts {}B\n  drop={}pkts {}B\n  err={}",
                        status.transport_name,
                        status.mode_label,
                        status.bind_addr,
                        status.peer_addr,
                        status.state_label,
                        status.packets_sent,
                        status.bytes_sent,
                        status.packets_received,
                        status.bytes_received,
                        status.payloads_dropped,
                        status.bytes_dropped,
                        status.last_error.as_deref().unwrap_or("-"),
                    )
                } else {
                    "Transport: unavailable".to_string()
                };

                self.ui
                    .label(cx, ids!(build_label))
                    .set_text(cx, &self.config.build_label_text());
                self.ui
                    .label(cx, ids!(fps_label))
                    .set_text(cx, &format!("FPS: {:.2}", self.encoder.fps));
                self.ui
                    .label(cx, ids!(packet_label))
                    .set_text(cx, &format!("Total Packets: {}", self.encoder.encoded_count));
                self.ui
                    .label(cx, ids!(size_label))
                    .set_text(cx, &format!("Last Size: {} bytes", self.encoder.last_packet_size));
                self.ui
                    .label(cx, ids!(texture_label))
                    .set_text(cx, &texture_status);
                self.ui
                    .label(cx, ids!(srt_label))
                    .set_text(cx, &srt_status);

                cx.redraw_all();
                cx.new_next_frame();
            }
            Event::Startup => {
                cx.redraw_all();
                cx.new_next_frame();
            }
            _ => {}
        }
    }
}
