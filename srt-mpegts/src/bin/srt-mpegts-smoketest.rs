use std::{
    env, fs, io,
    net::SocketAddr,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use srt_mpegts::{SrtMpegTsSender, SrtRole, SrtServiceConfig};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = Config::from_env()?;
    println!("starting srt-mpegts-smoketest with {config:?}");

    let work_dir = make_temp_dir("srt-mpegts-smoketest")?;
    let h264_path = work_dir.join("sample.h264");
    generate_h264_sample(
        &h264_path,
        config.sample_width,
        config.sample_height,
        config.sample_rate,
    )?;
    let access_units = load_h264_access_units(&h264_path)?;
    if access_units.is_empty() {
        return Err("no H264 access units generated".into());
    }

    let mut sender = SrtMpegTsSender::new(config.build_srt_service_config());
    sender.start().map_err(io::Error::other)?;
    println!("receiver URL: {}", config.receiver_url_hint());

    let frame_period = Duration::from_secs_f64(1.0 / f64::from(config.sample_rate.max(1)));
    let frame_period_90khz = 90_000u64 / u64::from(config.sample_rate.max(1));
    let started_at = Instant::now();
    let deadline = started_at + Duration::from_secs(u64::from(config.run_seconds));
    let mut frame_index = 0usize;
    let mut next_status_at = started_at;
    let mut last_connection_state = None;
    let mut sent_initial_burst = false;

    while Instant::now() < deadline {
        let now = Instant::now();
        let status = sender.status();
        if status.connection_state != last_connection_state {
            println!(
                "connection state changed: {:?}, peer={:?}",
                status.connection_state, status.peer_addr
            );
            last_connection_state = status.connection_state;
            if matches!(
                status.connection_state,
                Some(shiguredo_srt::ConnectionState::Connected)
            ) && !sent_initial_burst
            {
                let burst_count = send_initial_burst(
                    &config,
                    &access_units,
                    &mut sender,
                    &mut frame_index,
                    frame_period_90khz,
                )?;
                sent_initial_burst = true;
                println!("sent initial burst: {burst_count} frames");
            }
        }
        if now >= next_status_at {
            println!("status after {frame_index} frames: {:?}", status);
            next_status_at = now + Duration::from_secs(1);
        }

        if !matches!(
            status.connection_state,
            Some(shiguredo_srt::ConnectionState::Connected)
        ) {
            thread::sleep(Duration::from_millis(50));
            continue;
        }

        let access_unit = &access_units[frame_index % access_units.len()];
        let pts_90khz = config.pts_for_frame(frame_index, frame_period_90khz);
        sender
            .send_h264_access_unit(access_unit, pts_90khz, true)
            .map_err(io::Error::other)?;
        frame_index += 1;

        let sleep_until = now + frame_period;
        if sleep_until >= deadline {
            break;
        }
        thread::sleep(frame_period);
    }

    println!("stopping service after {} frames", frame_index);
    sender.stop().map_err(io::Error::other)?;
    println!("final status: {:?}", sender.status());
    Ok(())
}

#[derive(Debug)]
struct Config {
    role: SrtRole,
    bind_addr: SocketAddr,
    peer_addr: Option<SocketAddr>,
    public_host: Option<String>,
    stream_id: Option<String>,
    tsbpd_delay_ms: u16,
    debug: bool,
    run_seconds: u32,
    sample_width: u32,
    sample_height: u32,
    sample_rate: u32,
    initial_burst_frames: u32,
    pts_offset_90khz: u64,
}

impl Config {
    fn from_env() -> Result<Self, Box<dyn std::error::Error>> {
        let role = match env::var("SRT_ROLE")
            .unwrap_or_else(|_| "listener".to_string())
            .to_ascii_lowercase()
            .as_str()
        {
            "listener" => SrtRole::Listener,
            "caller" => SrtRole::Caller,
            other => return Err(format!("unsupported SRT_ROLE: {other}").into()),
        };
        let bind_addr = parse_socket_addr(
            &env::var("SRT_BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:9000".to_string()),
        )?;
        let peer_addr = match env::var("SRT_PEER_ADDR") {
            Ok(value) if !value.trim().is_empty() => Some(parse_socket_addr(&value)?),
            _ => None,
        };
        let stream_id = match env::var("SRT_STREAM_ID") {
            Ok(value) if !value.trim().is_empty() => Some(value),
            _ => None,
        };
        let public_host = match env::var("SRT_PUBLIC_HOST") {
            Ok(value) if !value.trim().is_empty() => Some(value),
            _ => None,
        };
        let tsbpd_delay_ms = env::var("SRT_TSBPD_DELAY_MS")
            .ok()
            .as_deref()
            .unwrap_or("120")
            .parse()?;
        let debug = parse_bool_env("SRT_DEBUG", true)?;
        let run_seconds = env::var("SMOKETEST_RUN_SECONDS")
            .or_else(|_| env::var("RUN_SECONDS"))
            .ok()
            .as_deref()
            .unwrap_or("15")
            .parse()?;
        let sample_width = env::var("SAMPLE_WIDTH")
            .ok()
            .as_deref()
            .unwrap_or("1280")
            .parse()?;
        let sample_height = env::var("SAMPLE_HEIGHT")
            .ok()
            .as_deref()
            .unwrap_or("720")
            .parse()?;
        let sample_rate = env::var("SAMPLE_RATE")
            .ok()
            .as_deref()
            .unwrap_or("30")
            .parse()?;
        let initial_burst_frames = env::var("INITIAL_BURST_FRAMES")
            .ok()
            .as_deref()
            .unwrap_or("0")
            .parse()?;
        let pts_offset_90khz = env::var("PTS_OFFSET_90KHZ")
            .ok()
            .as_deref()
            .unwrap_or("0")
            .parse()?;

        Ok(Self {
            role,
            bind_addr,
            peer_addr,
            public_host,
            stream_id,
            tsbpd_delay_ms,
            debug,
            run_seconds,
            sample_width,
            sample_height,
            sample_rate,
            initial_burst_frames,
            pts_offset_90khz,
        })
    }

    fn build_srt_service_config(&self) -> SrtServiceConfig {
        let mut config = SrtServiceConfig::new(self.role, self.bind_addr)
            .with_tsbpd_delay_ms(self.tsbpd_delay_ms)
            .with_debug(self.debug);
        if let Some(peer_addr) = self.peer_addr {
            config = config.with_peer_addr(peer_addr);
        }
        if let Some(stream_id) = &self.stream_id {
            config = config.with_stream_id(stream_id.clone());
        }
        config
    }

    fn receiver_url_hint(&self) -> String {
        match self.role {
            SrtRole::Listener => {
                let host = self.public_host.clone().unwrap_or_else(|| {
                    match self.bind_addr.ip().is_unspecified() {
                        true => "HOST_IP_OR_DNS".to_string(),
                        false => self.bind_addr.ip().to_string(),
                    }
                });
                let mut url = format!(
                    "srt://{}:{}?mode=caller&latency={}",
                    host,
                    self.bind_addr.port(),
                    u32::from(self.tsbpd_delay_ms) * 1000
                );
                if let Some(stream_id) = &self.stream_id {
                    url.push_str("&streamid=");
                    url.push_str(stream_id);
                }
                url
            }
            SrtRole::Caller => {
                let peer_addr = self
                    .peer_addr
                    .map(|addr| addr.to_string())
                    .unwrap_or_else(|| "PEER_ADDR_REQUIRED".to_string());
                format!(
                    "srt://{}?mode=listener&latency={}",
                    peer_addr,
                    u32::from(self.tsbpd_delay_ms) * 1000
                )
            }
        }
    }

    fn pts_for_frame(&self, frame_index: usize, frame_period_90khz: u64) -> u64 {
        self.pts_offset_90khz
            .saturating_add((frame_index as u64).saturating_mul(frame_period_90khz))
    }
}

fn parse_socket_addr(value: &str) -> Result<SocketAddr, Box<dyn std::error::Error>> {
    Ok(value.parse()?)
}

fn parse_bool_env(name: &str, default: bool) -> Result<bool, Box<dyn std::error::Error>> {
    let Some(value) = env::var(name).ok() else {
        return Ok(default);
    };
    match value.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Ok(true),
        "0" | "false" | "no" | "off" => Ok(false),
        _ => Err(format!("invalid boolean for {name}: {value}").into()),
    }
}

fn make_temp_dir(prefix: &str) -> io::Result<PathBuf> {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let path = std::env::temp_dir().join(format!("{prefix}-{nonce}"));
    fs::create_dir_all(&path)?;
    Ok(path)
}

fn send_initial_burst(
    config: &Config,
    access_units: &[Vec<u8>],
    sender: &mut SrtMpegTsSender,
    frame_index: &mut usize,
    frame_period_90khz: u64,
) -> io::Result<u32> {
    if config.initial_burst_frames == 0 || access_units.is_empty() {
        return Ok(0);
    }

    let mut sent = 0u32;

    while sent < config.initial_burst_frames {
        let access_unit = &access_units[*frame_index % access_units.len()];
        let pts_90khz = config.pts_for_frame(*frame_index, frame_period_90khz);
        sender
            .send_h264_access_unit(access_unit, pts_90khz, true)
            .map_err(io::Error::other)?;
        *frame_index += 1;
        sent += 1;
    }

    Ok(sent)
}

fn generate_h264_sample(
    path: &Path,
    sample_width: u32,
    sample_height: u32,
    sample_rate: u32,
) -> io::Result<()> {
    let rate = sample_rate.max(1);
    let width = sample_width.max(16);
    let height = sample_height.max(16);
    let status = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            &format!("testsrc=size={}x{}:rate={rate}", width, height),
            "-frames:v",
            &rate.to_string(),
            "-pix_fmt",
            "yuv420p",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-tune",
            "zerolatency",
            "-x264-params",
            "keyint=1:min-keyint=1:scenecut=0:aud=1:repeat-headers=1",
            "-an",
            "-f",
            "h264",
            path.to_str().unwrap(),
        ])
        .status()?;

    if !status.success() {
        return Err(io::Error::other("ffmpeg failed to generate H264 sample"));
    }
    Ok(())
}

fn load_h264_access_units(path: &Path) -> io::Result<Vec<Vec<u8>>> {
    let bytes = fs::read(path)?;
    let nals = split_annex_b_nals(&bytes);
    let mut access_units = Vec::new();
    let mut current = Vec::new();

    for nal in nals {
        if nal.is_empty() {
            continue;
        }
        let nal_type = nal[0] & 0x1F;
        if nal_type == 9 && !current.is_empty() {
            access_units.push(current);
            current = Vec::new();
        }
        current.extend_from_slice(&[0x00, 0x00, 0x00, 0x01]);
        current.extend_from_slice(nal);
    }

    if !current.is_empty() {
        access_units.push(current);
    }

    Ok(access_units)
}

fn split_annex_b_nals(sample: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut index = 0usize;

    while let Some((start, prefix_len)) = find_start_code(sample, index) {
        let nal_start = start + prefix_len;
        let next = find_start_code(sample, nal_start)
            .map(|(pos, _)| pos)
            .unwrap_or(sample.len());
        if nal_start < next {
            out.push(&sample[nal_start..next]);
        }
        index = next;
    }

    out
}

fn find_start_code(sample: &[u8], from: usize) -> Option<(usize, usize)> {
    let mut index = from;
    while index + 3 < sample.len() {
        if sample[index] == 0 && sample[index + 1] == 0 {
            if sample[index + 2] == 1 {
                return Some((index, 3));
            }
            if index + 4 < sample.len() && sample[index + 2] == 0 && sample[index + 3] == 1 {
                return Some((index, 4));
            }
        }
        index += 1;
    }
    None
}
