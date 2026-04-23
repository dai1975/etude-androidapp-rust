#[cfg(target_os = "android")]
use srt_mpegts::MpegTsMuxer;
#[cfg(target_os = "android")]
use srt_mpegts::pts_from_us;

#[cfg(target_os = "android")]
use ndk::{
    media::media_codec::{MediaCodec, MediaCodecDirection, MediaFormat, DequeuedOutputBufferInfoResult},
    native_window::NativeWindow,
};
#[cfg(target_os = "android")]
use khronos_egl as egl;
#[cfg(target_os = "android")]
use std::ffi::CString;
#[cfg(target_os = "android")]
use std::time::Duration;

pub struct VideoEncoder {
    #[cfg(target_os = "android")]
    state: Option<EncoderState>,
    #[cfg(target_os = "android")]
    ts_muxer: MpegTsMuxer,
    config: VideoEncoderConfig,
    pub fps: f64,
    pub encoded_count: u64,
    pub last_packet_size: usize,
    frame_count: u64,
    last_time: f64,
}

#[derive(Clone, Debug)]
pub struct VideoEncoderConfig {
    pub bitrate: i32,
    pub frame_rate: i32,
    pub i_frame_interval: i32,
}

impl Default for VideoEncoderConfig {
    fn default() -> Self {
        Self {
            bitrate: 3_000_000,
            frame_rate: 30,
            i_frame_interval: 1,
        }
    }
}

impl Default for VideoEncoder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(target_os = "android")]
type EglPresentationTimeAndroid = unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, i64) -> u32;

#[cfg(target_os = "android")]
struct EncoderState {
    codec: MediaCodec,
    _input_surface: NativeWindow,
    egl_display: egl::Display,
    egl_context: egl::Context,
    egl_surface: egl::Surface,
    egl_instance: egl::DynamicInstance<egl::EGL1_4>,
    shader_program: u32,
    vbo: u32,
    width: i32,
    height: i32,
    set_presentation_time: Option<EglPresentationTimeAndroid>,
    codec_config: H264CodecConfig,
}

#[cfg(target_os = "android")]
#[derive(Default)]
struct H264CodecConfig {
    parameter_sets: Vec<Vec<u8>>,
}

impl VideoEncoder {
    pub fn new() -> Self {
        Self {
            #[cfg(target_os = "android")]
            state: None,
            #[cfg(target_os = "android")]
            ts_muxer: MpegTsMuxer::new(),
            config: VideoEncoderConfig::default(),
            fps: 0.0,
            encoded_count: 0,
            last_packet_size: 0,
            frame_count: 0,
            last_time: 0.0,
        }
    }

    pub fn config(&self) -> &VideoEncoderConfig {
        &self.config
    }

    pub fn set_config(&mut self, config: VideoEncoderConfig) {
        #[cfg(target_os = "android")]
        let changed = self.config.bitrate != config.bitrate
            || self.config.frame_rate != config.frame_rate
            || self.config.i_frame_interval != config.i_frame_interval;
        self.config = config;
        #[cfg(target_os = "android")]
        if changed {
            self.state = None;
        }
    }

    #[cfg(not(target_os = "android"))]
    pub fn encode_frame(
        &mut self,
        _gl_texture: u32,
        time: f64,
        _width: i32,
        _height: i32,
        _packet_sink: &mut dyn FnMut(Vec<u8>),
    ) {
        self.frame_count += 1;
        if time - self.last_time >= 1.0 {
            self.fps = self.frame_count as f64 / (time - self.last_time);
            self.frame_count = 0;
            self.last_time = time;
            makepad_widgets::log!("Encoded FPS (dummy): {:.2}", self.fps);
        }
    }

    #[cfg(target_os = "android")]
    pub fn encode_frame(
        &mut self,
        gl_texture: u32,
        time: f64,
        width: i32,
        height: i32,
        packet_sink: &mut dyn FnMut(Vec<u8>),
    ) {
        if gl_texture == 0 {
            return;
        }

        if self
            .state
            .as_ref()
            .map(|state| state.width != width || state.height != height)
            .unwrap_or(true)
        {
            if let Err(e) = self.init_encoder(width, height) {
                makepad_widgets::log!("Failed to init encoder: {:?}", e);
                return;
            }
        }

        if let Some(state) = &mut self.state {
            let current_draw_surface = state.egl_instance.get_current_surface(egl::DRAW);
            let current_read_surface = state.egl_instance.get_current_surface(egl::READ);
            let current_context = state.egl_instance.get_current_context();

            // Switch to encoder context and surface
            if let Err(e) = state.egl_instance.make_current(
                state.egl_display,
                Some(state.egl_surface),
                Some(state.egl_surface),
                Some(state.egl_context)
            ) {
                makepad_widgets::log!("Failed to switch to encoder EGL context: {:?}", e);
                return;
            }

            // Draw the texture
            unsafe {
                gl::Viewport(0, 0, state.width, state.height);
                gl::ClearColor(0.0, 0.0, 0.0, 1.0);
                gl::Clear(gl::COLOR_BUFFER_BIT);

                gl::UseProgram(state.shader_program);

                gl::ActiveTexture(gl::TEXTURE0);
                gl::BindTexture(gl::TEXTURE_2D, gl_texture);
                let loc_sampler = gl::GetUniformLocation(state.shader_program, b"u_texture\0".as_ptr() as *const _);
                gl::Uniform1i(loc_sampler, 0);

                gl::BindBuffer(gl::ARRAY_BUFFER, state.vbo);
                let loc_pos = gl::GetAttribLocation(state.shader_program, b"position\0".as_ptr() as *const _);
                let loc_uv = gl::GetAttribLocation(state.shader_program, b"tex_coord\0".as_ptr() as *const _);
                gl::EnableVertexAttribArray(loc_pos as u32);
                gl::EnableVertexAttribArray(loc_uv as u32);
                gl::VertexAttribPointer(
                    loc_pos as u32,
                    2,
                    gl::FLOAT,
                    gl::FALSE,
                    (4 * std::mem::size_of::<f32>()) as i32,
                    std::ptr::null(),
                );
                gl::VertexAttribPointer(
                    loc_uv as u32,
                    2,
                    gl::FLOAT,
                    gl::FALSE,
                    (4 * std::mem::size_of::<f32>()) as i32,
                    (2 * std::mem::size_of::<f32>()) as *const _,
                );

                gl::DrawArrays(gl::TRIANGLE_STRIP, 0, 4);

                gl::DisableVertexAttribArray(loc_pos as u32);
                gl::DisableVertexAttribArray(loc_uv as u32);
                gl::BindBuffer(gl::ARRAY_BUFFER, 0);
                gl::BindTexture(gl::TEXTURE_2D, 0);
            }

            // Set presentation time
            if let Some(set_pts) = state.set_presentation_time {
                let pts_ns = std::time::SystemTime::now().duration_since(std::time::SystemTime::UNIX_EPOCH).unwrap().as_nanos() as i64;
                unsafe {
                    set_pts(state.egl_display.as_ptr(), state.egl_surface.as_ptr(), pts_ns);
                }
            }

            // Swap buffers to send frame to MediaCodec
            if let Err(e) = state.egl_instance.swap_buffers(state.egl_display, state.egl_surface) {
                makepad_widgets::log!("eglSwapBuffers failed: {:?}", e);
            }

            // Restore original context
            if let Err(e) = state.egl_instance.make_current(
                state.egl_display,
                current_draw_surface,
                current_read_surface,
                current_context
            ) {
                makepad_widgets::log!("Failed to restore original EGL context: {:?}", e);
            }

            // Drain output buffers
            loop {
                match state.codec.dequeue_output_buffer(Duration::from_millis(0)) {
                    Ok(DequeuedOutputBufferInfoResult::Buffer(buffer)) => {
                        let info = buffer.info();
                        let offset = info.offset().max(0) as usize;
                        let size = info.size().max(0) as usize;
                        let flags = info.flags();
                        let buf = buffer.buffer();
                        let end = offset.saturating_add(size).min(buf.len());

                        if offset < end {
                            let sample = &buf[offset..end];
                            if let Some(ts_chunk) = Self::encode_sample_to_ts(
                                &mut self.ts_muxer,
                                sample,
                                flags,
                                info.presentation_time_us(),
                                &mut state.codec_config,
                            ) {
                                packet_sink(ts_chunk);
                            }
                        }

                        self.encoded_count += 1;
                        self.last_packet_size = size;
                        state.codec.release_output_buffer(buffer, false).unwrap();
                    }
                    Ok(DequeuedOutputBufferInfoResult::OutputFormatChanged) => {
                        let format = state.codec.output_format();
                        state.codec_config.update_from_format(&format);
                        makepad_widgets::log!("Encoder output format changed: {}", format);
                    }
                    Ok(DequeuedOutputBufferInfoResult::OutputBuffersChanged) => {
                        makepad_widgets::log!("Encoder output buffers changed");
                    }
                    Ok(DequeuedOutputBufferInfoResult::TryAgainLater) => {
                        break;
                    }
                    Err(e) => {
                        makepad_widgets::log!("Encoder dequeue error: {:?}", e);
                        break;
                    }
                }
            }

            // Measure FPS
            self.frame_count += 1;
            if time - self.last_time >= 1.0 {
                self.fps = self.frame_count as f64 / (time - self.last_time);
                self.frame_count = 0;
                self.last_time = time;
                makepad_widgets::log!("Encoded FPS (Android MediaCodec): {:.2}, Total Packets: {}, Last Size: {}", self.fps, self.encoded_count, self.last_packet_size);
            }
        }
    }

    #[cfg(target_os = "android")]
    fn init_encoder(&mut self, width: i32, height: i32) -> Result<(), String> {
        let egl_instance = unsafe { egl::DynamicInstance::<egl::EGL1_4>::load_required() }.map_err(|e| e.to_string())?;
        
        let egl_display = egl_instance.get_current_display().ok_or("No current EGL display")?;
        let current_context = egl_instance.get_current_context().ok_or("No current EGL context")?;
        
        let egl_recordable_android: i32 = 0x3142;
        let attribs = [
            egl::RED_SIZE, 8,
            egl::GREEN_SIZE, 8,
            egl::BLUE_SIZE, 8,
            egl::ALPHA_SIZE, 8,
            egl::RENDERABLE_TYPE, egl::OPENGL_ES2_BIT,
            egl_recordable_android, egl::TRUE as i32,
            egl::NONE
        ];
        
        let config = egl_instance.choose_first_config(egl_display, &attribs)
            .map_err(|e| e.to_string())?
            .ok_or("No matching recordable EGL config found")?;

        let codec = MediaCodec::from_encoder_type("video/avc").ok_or("Failed to create video/avc encoder")?;
        let mut format = MediaFormat::new();
        format.set_str("mime", "video/avc");
        format.set_i32("width", width);
        format.set_i32("height", height);
        format.set_i32("bitrate", self.config.bitrate);
        format.set_i32("frame-rate", self.config.frame_rate);
        format.set_i32("i-frame-interval", self.config.i_frame_interval);

        makepad_widgets::log!(
            "VideoEncoder init: {}x{} @ {}fps {}bps ifr={}",
            width,
            height,
            self.config.frame_rate,
            self.config.bitrate,
            self.config.i_frame_interval
        );

        codec.configure(&format, None, MediaCodecDirection::Encoder).map_err(|e| format!("Codec config failed: {:?}", e))?;
        
        let input_surface = codec.create_input_surface().map_err(|e| format!("Failed to create input surface: {:?}", e))?;
        codec.start().map_err(|e| format!("Failed to start codec: {:?}", e))?;

        let surface_attribs = [egl::NONE];
        let native_window_ptr = input_surface.ptr().as_ptr() as *mut std::ffi::c_void;
        let egl_surface = unsafe { egl_instance.create_window_surface(egl_display, config, native_window_ptr, Some(&surface_attribs)) }.map_err(|e| e.to_string())?;

        let context_attribs = [egl::CONTEXT_CLIENT_VERSION, 2, egl::NONE];
        let egl_context = egl_instance.create_context(egl_display, config, Some(current_context), &context_attribs).map_err(|e| e.to_string())?;

        gl::load_with(|s| egl_instance.get_proc_address(s).map_or(std::ptr::null(), |p| p as *const _));

        // Make current temporarily to setup OpenGL objects
        let old_draw = egl_instance.get_current_surface(egl::DRAW);
        let old_read = egl_instance.get_current_surface(egl::READ);
        egl_instance
            .make_current(egl_display, Some(egl_surface), Some(egl_surface), Some(egl_context))
            .map_err(|e| format!("Failed to activate encoder EGL context: {:?}", e))?;

        let (shader_program, vbo) = Self::setup_opengl()?;

        let set_presentation_time: Option<EglPresentationTimeAndroid> = unsafe {
            let proc_name = std::ffi::CString::new("eglPresentationTimeANDROID").unwrap();
            let addr = egl_instance.get_proc_address(proc_name.to_str().unwrap());
            if let Some(addr) = addr {
                Some(std::mem::transmute(addr))
            } else {
                None
            }
        };
        makepad_widgets::log!("eglPresentationTimeANDROID loaded: {}", set_presentation_time.is_some());

        egl_instance
            .make_current(egl_display, old_draw, old_read, Some(current_context))
            .map_err(|e| format!("Failed to restore Makepad EGL context: {:?}", e))?;

        self.state = Some(EncoderState {
            codec,
            _input_surface: input_surface,
            egl_display,
            egl_context,
            egl_surface,
            egl_instance,
            shader_program,
            vbo,
            width,
            height,
            set_presentation_time,
            codec_config: H264CodecConfig::default(),
        });

        Ok(())
    }

    #[cfg(target_os = "android")]
    fn setup_opengl() -> Result<(u32, u32), String> {
        unsafe {
            let vs_src = CString::new(r#"
                attribute vec2 position;
                attribute vec2 tex_coord;
                varying vec2 v_uv;
                void main() {
                    v_uv = tex_coord;
                    gl_Position = vec4(position, 0.0, 1.0);
                }
            "#).unwrap();
            
            let fs_src = CString::new(r#"
                precision mediump float;
                varying vec2 v_uv;
                uniform sampler2D u_texture;
                void main() {
                    gl_FragColor = texture2D(u_texture, v_uv);
                }
            "#).unwrap();

            let vs = gl::CreateShader(gl::VERTEX_SHADER);
            gl::ShaderSource(vs, 1, &vs_src.as_ptr(), std::ptr::null());
            gl::CompileShader(vs);

            let fs = gl::CreateShader(gl::FRAGMENT_SHADER);
            gl::ShaderSource(fs, 1, &fs_src.as_ptr(), std::ptr::null());
            gl::CompileShader(fs);

            let program = gl::CreateProgram();
            gl::AttachShader(program, vs);
            gl::AttachShader(program, fs);
            gl::LinkProgram(program);

            let mut success = 0;
            gl::GetProgramiv(program, gl::LINK_STATUS, &mut success);
            if success == 0 {
                return Err("Failed to link shader".to_string());
            }

            let mut vbo = 0;
            gl::GenBuffers(1, &mut vbo);
            gl::BindBuffer(gl::ARRAY_BUFFER, vbo);
            
            // Full-screen quad with explicit UVs.
            let vertices: [f32; 16] = [
                -1.0, -1.0, 0.0, 0.0,
                 1.0, -1.0, 1.0, 0.0,
                -1.0,  1.0, 0.0, 1.0,
                 1.0,  1.0, 1.0, 1.0,
            ];
            gl::BufferData(gl::ARRAY_BUFFER, (vertices.len() * 4) as isize, vertices.as_ptr() as *const _, gl::STATIC_DRAW);
            gl::BindBuffer(gl::ARRAY_BUFFER, 0);

            Ok((program, vbo))
        }
    }

    #[cfg(target_os = "android")]
    fn encode_sample_to_ts(
        ts_muxer: &mut MpegTsMuxer,
        sample: &[u8],
        flags: u32,
        presentation_time_us: i64,
        codec_config: &mut H264CodecConfig,
    ) -> Option<Vec<u8>> {
        const BUFFER_FLAG_KEY_FRAME: u32 = ndk_sys::AMEDIACODEC_BUFFER_FLAG_KEY_FRAME as u32;
        const BUFFER_FLAG_CODEC_CONFIG: u32 = ndk_sys::AMEDIACODEC_BUFFER_FLAG_CODEC_CONFIG as u32;

        if (flags & BUFFER_FLAG_CODEC_CONFIG) != 0 {
            codec_config.update_from_sample(sample);
            return None;
        }

        let mut access_unit = normalize_h264_sample(sample);
        if access_unit.is_empty() {
            return None;
        }

        let is_key_frame =
            (flags & BUFFER_FLAG_KEY_FRAME) != 0 || access_unit_contains_idr(&access_unit);
        prepend_access_unit_delimiter(&mut access_unit);
        if !codec_config.parameter_sets.is_empty() {
            prepend_parameter_sets(&mut access_unit, &codec_config.parameter_sets);
        }

        let pts_90khz = pts_from_us(presentation_time_us);
        Some(ts_muxer.push_h264_access_unit(&access_unit, pts_90khz, is_key_frame))
    }
}

#[cfg(target_os = "android")]
impl H264CodecConfig {
    fn update_from_format(&mut self, format: &MediaFormat) {
        let mut parameter_sets = Vec::new();
        if let Some(csd0) = format.buffer("csd-0") {
            parameter_sets.extend(split_parameter_sets(csd0));
        }
        if let Some(csd1) = format.buffer("csd-1") {
            parameter_sets.extend(split_parameter_sets(csd1));
        }
        if !parameter_sets.is_empty() {
            self.parameter_sets = parameter_sets;
            makepad_widgets::log!(
                "H264 codec config updated from format: {} parameter sets",
                self.parameter_sets.len()
            );
        }
    }

    fn update_from_sample(&mut self, sample: &[u8]) {
        let parameter_sets = split_parameter_sets(sample);
        if !parameter_sets.is_empty() {
            self.parameter_sets = parameter_sets;
            makepad_widgets::log!(
                "H264 codec config updated from sample: {} parameter sets",
                self.parameter_sets.len()
            );
        }
    }
}

#[cfg(target_os = "android")]
fn normalize_h264_sample(sample: &[u8]) -> Vec<u8> {
    if sample.is_empty() {
        return Vec::new();
    }

    let nals = split_nals(sample);
    let mut out = Vec::with_capacity(sample.len() + nals.len() * 4);
    for nal in nals {
        if nal.is_empty() {
            continue;
        }
        out.extend_from_slice(&[0x00, 0x00, 0x00, 0x01]);
        out.extend_from_slice(nal);
    }
    out
}

#[cfg(target_os = "android")]
fn split_parameter_sets(sample: &[u8]) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = split_nals(sample)
        .into_iter()
        .filter(|nal| matches!(nal_type(nal), Some(7 | 8)))
        .map(|nal| nal.to_vec())
        .collect();

    if out.is_empty() {
        if matches!(nal_type(sample), Some(7 | 8)) {
            out.push(sample.to_vec());
        } else if let Some(avcc_sets) = split_avcc_parameter_sets(sample) {
            out.extend(avcc_sets);
        }
    }

    out
}

#[cfg(target_os = "android")]
fn prepend_parameter_sets(access_unit: &mut Vec<u8>, parameter_sets: &[Vec<u8>]) {
    if access_unit_already_has_parameter_sets(access_unit) {
        return;
    }

    let mut prefixed = Vec::with_capacity(
        access_unit.len() + parameter_sets.iter().map(|ps| ps.len() + 4).sum::<usize>(),
    );
    for parameter_set in parameter_sets {
        prefixed.extend_from_slice(&[0x00, 0x00, 0x00, 0x01]);
        prefixed.extend_from_slice(parameter_set);
    }
    prefixed.extend_from_slice(access_unit);
    *access_unit = prefixed;
}

#[cfg(target_os = "android")]
fn prepend_access_unit_delimiter(access_unit: &mut Vec<u8>) {
    if access_unit_has_aud(access_unit) {
        return;
    }

    let mut prefixed = Vec::with_capacity(access_unit.len() + 6);
    prefixed.extend_from_slice(&[0x00, 0x00, 0x00, 0x01, 0x09, 0xF0]);
    prefixed.extend_from_slice(access_unit);
    *access_unit = prefixed;
}

#[cfg(target_os = "android")]
fn access_unit_contains_idr(access_unit: &[u8]) -> bool {
    split_nals(access_unit)
        .into_iter()
        .any(|nal| matches!(nal_type(nal), Some(5)))
}

#[cfg(target_os = "android")]
fn access_unit_has_aud(access_unit: &[u8]) -> bool {
    split_nals(access_unit)
        .into_iter()
        .any(|nal| matches!(nal_type(nal), Some(9)))
}

#[cfg(target_os = "android")]
fn access_unit_already_has_parameter_sets(access_unit: &[u8]) -> bool {
    let mut has_sps = false;
    let mut has_pps = false;
    for nal in split_nals(access_unit) {
        match nal_type(nal) {
            Some(7) => has_sps = true,
            Some(8) => has_pps = true,
            _ => {}
        }
    }
    has_sps && has_pps
}

#[cfg(target_os = "android")]
fn split_nals(sample: &[u8]) -> Vec<&[u8]> {
    if sample.is_empty() {
        return Vec::new();
    }

    if has_start_code(sample) {
        split_annex_b_nals(sample)
    } else {
        split_length_prefixed_nals(sample)
    }
}

#[cfg(target_os = "android")]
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

#[cfg(target_os = "android")]
fn split_length_prefixed_nals(sample: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut index = 0usize;

    while index + 4 <= sample.len() {
        let len = u32::from_be_bytes([
            sample[index],
            sample[index + 1],
            sample[index + 2],
            sample[index + 3],
        ]) as usize;
        index += 4;
        if len == 0 || index + len > sample.len() {
            return Vec::new();
        }
        out.push(&sample[index..index + len]);
        index += len;
    }

    if index == sample.len() {
        out
    } else {
        Vec::new()
    }
}

#[cfg(target_os = "android")]
fn has_start_code(sample: &[u8]) -> bool {
    find_start_code(sample, 0).is_some()
}

#[cfg(target_os = "android")]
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

#[cfg(target_os = "android")]
fn nal_type(nal: &[u8]) -> Option<u8> {
    nal.first().map(|byte| byte & 0x1F)
}

#[cfg(target_os = "android")]
fn split_avcc_parameter_sets(sample: &[u8]) -> Option<Vec<Vec<u8>>> {
    if sample.len() < 7 || sample[0] != 1 {
        return None;
    }

    let mut offset = 5usize;
    let sps_count = (sample[offset] & 0x1F) as usize;
    offset += 1;
    let mut out = Vec::new();

    for _ in 0..sps_count {
        if offset + 2 > sample.len() {
            return None;
        }
        let len = u16::from_be_bytes([sample[offset], sample[offset + 1]]) as usize;
        offset += 2;
        if offset + len > sample.len() {
            return None;
        }
        out.push(sample[offset..offset + len].to_vec());
        offset += len;
    }

    if offset >= sample.len() {
        return Some(out);
    }

    let pps_count = sample[offset] as usize;
    offset += 1;
    for _ in 0..pps_count {
        if offset + 2 > sample.len() {
            return None;
        }
        let len = u16::from_be_bytes([sample[offset], sample[offset + 1]]) as usize;
        offset += 2;
        if offset + len > sample.len() {
            return None;
        }
        out.push(sample[offset..offset + len].to_vec());
        offset += len;
    }

    Some(out)
}
