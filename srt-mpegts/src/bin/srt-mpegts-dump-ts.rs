use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use srt_mpegts::MpegTsMuxer;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output_path = env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("sample.ts"));
    let width = parse_u32_env("SAMPLE_WIDTH", 1280);
    let height = parse_u32_env("SAMPLE_HEIGHT", 720);
    let rate = parse_u32_env("SAMPLE_RATE", 30).max(1);
    let frame_count = parse_u32_env("FRAME_COUNT", rate.max(30));

    let work_dir = make_temp_dir("srt-mpegts-dump-ts")?;
    let h264_path = work_dir.join("sample.h264");
    generate_h264_sample(&h264_path, width, height, rate, frame_count)?;
    let access_units = load_h264_access_units(&h264_path)?;
    if access_units.is_empty() {
        return Err("no H264 access units generated".into());
    }

    let frame_period_90khz = 90_000u64 / u64::from(rate);
    let mut muxer = MpegTsMuxer::new();
    let mut ts_bytes = Vec::new();
    for (index, access_unit) in access_units.iter().enumerate() {
        let pts_90khz = (index as u64).saturating_mul(frame_period_90khz);
        ts_bytes.extend_from_slice(&muxer.push_h264_access_unit(access_unit, pts_90khz, true));
    }
    fs::write(&output_path, ts_bytes)?;
    println!(
        "wrote TS sample: path={} frames={} size={}x{} rate={}",
        output_path.display(),
        access_units.len(),
        width,
        height,
        rate
    );
    Ok(())
}

fn parse_u32_env(name: &str, default: u32) -> u32 {
    env::var(name)
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(default)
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

fn generate_h264_sample(
    path: &Path,
    sample_width: u32,
    sample_height: u32,
    sample_rate: u32,
    frame_count: u32,
) -> io::Result<()> {
    let status = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            &format!(
                "testsrc=size={}x{}:rate={sample_rate}",
                sample_width.max(16),
                sample_height.max(16)
            ),
            "-frames:v",
            &frame_count.max(1).to_string(),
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
