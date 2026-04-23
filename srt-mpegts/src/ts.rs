const TS_PACKET_SIZE: usize = 188;
const TS_SYNC_BYTE: u8 = 0x47;
const PAT_PID: u16 = 0x0000;
const SDT_PID: u16 = 0x0011;
const PMT_PID: u16 = 0x1000;
const VIDEO_PID: u16 = 0x0100;
const PROGRAM_NUMBER: u16 = 1;
const STREAM_TYPE_H264: u8 = 0x1B;
const STREAM_ID_VIDEO: u8 = 0xE0;
const TIMESCALE_90KHZ: u64 = 90_000;
const SERVICE_TYPE_DIGITAL_TV: u8 = 0x01;
const ORIGINAL_NETWORK_ID: u16 = 0xFF01;
const SERVICE_PROVIDER_NAME: &[u8] = b"FFmpeg";
const SERVICE_NAME: &[u8] = b"Service01";

#[derive(Default)]
pub struct MpegTsMuxer {
    sdt_cc: u8,
    pat_cc: u8,
    pmt_cc: u8,
    video_cc: u8,
    access_unit_count: u64,
}

impl MpegTsMuxer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push_h264_access_unit(
        &mut self,
        access_unit: &[u8],
        pts_90khz: u64,
        is_random_access: bool,
    ) -> Vec<u8> {
        let mut out = Vec::new();

        self.write_sdt(&mut out);
        self.write_pat(&mut out);
        self.write_pmt(&mut out);

        self.write_pes(access_unit, pts_90khz, is_random_access, &mut out);
        self.access_unit_count += 1;
        out
    }

    fn write_sdt(&mut self, out: &mut Vec<u8>) {
        let mut descriptor = Vec::new();
        descriptor.push(0x48);
        descriptor.push((3 + SERVICE_PROVIDER_NAME.len() + SERVICE_NAME.len()) as u8);
        descriptor.push(SERVICE_TYPE_DIGITAL_TV);
        descriptor.push(SERVICE_PROVIDER_NAME.len() as u8);
        descriptor.extend_from_slice(SERVICE_PROVIDER_NAME);
        descriptor.push(SERVICE_NAME.len() as u8);
        descriptor.extend_from_slice(SERVICE_NAME);

        let descriptors_loop_length = descriptor.len() as u16;
        let mut section = Vec::new();
        section.push(0x42);
        section.extend_from_slice(&[0x00, 0x00]);
        section.extend_from_slice(&PROGRAM_NUMBER.to_be_bytes());
        section.push(0xC1);
        section.push(0x00);
        section.push(0x00);
        section.extend_from_slice(&ORIGINAL_NETWORK_ID.to_be_bytes());
        section.push(0xFF);
        section.extend_from_slice(&PROGRAM_NUMBER.to_be_bytes());
        section.push(0xFC);
        section.push(0x80 | ((descriptors_loop_length >> 8) as u8 & 0x0F));
        section.push((descriptors_loop_length & 0xFF) as u8);
        section.extend_from_slice(&descriptor);
        let section_length = (section.len() - 3 + 4) as u16;
        section[1] = 0xF0 | ((section_length >> 8) as u8 & 0x0F);
        section[2] = (section_length & 0xFF) as u8;
        let crc = mpeg_crc32(&section);
        section.extend_from_slice(&crc.to_be_bytes());
        write_psi_packet(SDT_PID, &section, &mut self.sdt_cc, out);
    }

    fn write_pat(&mut self, out: &mut Vec<u8>) {
        let mut section = Vec::with_capacity(16);
        section.push(0x00);
        section.extend_from_slice(&[0xB0, 0x0D]);
        section.extend_from_slice(&PROGRAM_NUMBER.to_be_bytes());
        section.push(0xC1);
        section.push(0x00);
        section.push(0x00);
        section.extend_from_slice(&PROGRAM_NUMBER.to_be_bytes());
        section.push(0xE0 | ((PMT_PID >> 8) as u8 & 0x1F));
        section.push((PMT_PID & 0xFF) as u8);
        let crc = mpeg_crc32(&section);
        section.extend_from_slice(&crc.to_be_bytes());
        write_psi_packet(PAT_PID, &section, &mut self.pat_cc, out);
    }

    fn write_pmt(&mut self, out: &mut Vec<u8>) {
        let mut section = Vec::with_capacity(21);
        section.push(0x02);
        section.extend_from_slice(&[0xB0, 0x12]);
        section.extend_from_slice(&PROGRAM_NUMBER.to_be_bytes());
        section.push(0xC1);
        section.push(0x00);
        section.push(0x00);
        section.push(0xE0 | ((VIDEO_PID >> 8) as u8 & 0x1F));
        section.push((VIDEO_PID & 0xFF) as u8);
        section.extend_from_slice(&[0xF0, 0x00]);
        section.push(STREAM_TYPE_H264);
        section.push(0xE0 | ((VIDEO_PID >> 8) as u8 & 0x1F));
        section.push((VIDEO_PID & 0xFF) as u8);
        section.extend_from_slice(&[0xF0, 0x00]);
        let crc = mpeg_crc32(&section);
        section.extend_from_slice(&crc.to_be_bytes());
        write_psi_packet(PMT_PID, &section, &mut self.pmt_cc, out);
    }

    fn write_pes(
        &mut self,
        access_unit: &[u8],
        pts_90khz: u64,
        is_random_access: bool,
        out: &mut Vec<u8>,
    ) {
        let pes_packet = build_pes_packet(access_unit, pts_90khz);
        let mut offset = 0usize;
        let mut first = true;
        let pcr_27mhz = pts_90khz.saturating_mul(300);

        while offset < pes_packet.len() {
            let remaining = pes_packet.len() - offset;
            let mut packet = [0xFFu8; TS_PACKET_SIZE];

            packet[0] = TS_SYNC_BYTE;
            packet[1] = ((VIDEO_PID >> 8) as u8 & 0x1F) | if first { 0x40 } else { 0x00 };
            packet[2] = (VIDEO_PID & 0xFF) as u8;

            if first {
                let payload_len = remaining.min(176);
                let adaptation_field_length = 183 - payload_len;
                packet[3] = 0x30 | (self.video_cc & 0x0F);
                packet[4] = adaptation_field_length as u8;
                packet[5] = 0x10 | if is_random_access { 0x40 } else { 0x00 };
                write_pcr(&mut packet[6..12], pcr_27mhz);
                if adaptation_field_length > 7 {
                    packet[12..(5 + adaptation_field_length)].fill(0xFF);
                }
                let payload_start = 5 + adaptation_field_length;
                let payload_end = payload_start + payload_len;
                packet[payload_start..payload_end]
                    .copy_from_slice(&pes_packet[offset..offset + payload_len]);
                offset += payload_len;
                first = false;
            } else {
                let payload_len = remaining.min(184);
                let stuffing = 184 - payload_len;
                if stuffing == 0 {
                    packet[3] = 0x10 | (self.video_cc & 0x0F);
                    let end = 4 + payload_len;
                    packet[4..end].copy_from_slice(&pes_packet[offset..offset + payload_len]);
                } else {
                    packet[3] = 0x30 | (self.video_cc & 0x0F);
                    let adaptation_field_length = stuffing - 1;
                    packet[4] = adaptation_field_length as u8;
                    if adaptation_field_length > 0 {
                        packet[5] = 0x00;
                        if adaptation_field_length > 1 {
                            packet[6..(5 + adaptation_field_length)].fill(0xFF);
                        }
                    }
                    let payload_start = 5 + adaptation_field_length;
                    let payload_end = payload_start + payload_len;
                    packet[payload_start..payload_end]
                        .copy_from_slice(&pes_packet[offset..offset + payload_len]);
                }
                offset += payload_len;
            }

            self.video_cc = (self.video_cc + 1) & 0x0F;
            out.extend_from_slice(&packet);
        }
    }
}

fn write_psi_packet(pid: u16, section: &[u8], continuity_counter: &mut u8, out: &mut Vec<u8>) {
    let mut packet = [0xFFu8; TS_PACKET_SIZE];
    packet[0] = TS_SYNC_BYTE;
    packet[1] = 0x40 | ((pid >> 8) as u8 & 0x1F);
    packet[2] = (pid & 0xFF) as u8;
    packet[3] = 0x10 | (*continuity_counter & 0x0F);
    *continuity_counter = (*continuity_counter + 1) & 0x0F;
    packet[4] = 0x00;
    let end = 5 + section.len();
    packet[5..end].copy_from_slice(section);
    out.extend_from_slice(&packet);
}

fn build_pes_packet(access_unit: &[u8], pts_90khz: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(access_unit.len() + 19);
    out.extend_from_slice(&[
        0x00,
        0x00,
        0x01,
        STREAM_ID_VIDEO,
        0x00,
        0x00,
        0x80,
        0x80,
        0x05,
    ]);
    out.extend_from_slice(&encode_pts(pts_90khz));
    out.extend_from_slice(access_unit);
    out
}

fn encode_pts(pts_90khz: u64) -> [u8; 5] {
    let pts = pts_90khz & ((1u64 << 33) - 1);
    [
        (0x20 | (((pts >> 30) as u8 & 0x07) << 1) | 0x01),
        ((pts >> 22) & 0xFF) as u8,
        ((((pts >> 15) as u8) & 0x7F) << 1) | 0x01,
        ((pts >> 7) & 0xFF) as u8,
        (((pts as u8) & 0x7F) << 1) | 0x01,
    ]
}

fn mpeg_crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= (byte as u32) << 24;
        for _ in 0..8 {
            if (crc & 0x8000_0000) != 0 {
                crc = (crc << 1) ^ 0x04C1_1DB7;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

fn write_pcr(buf: &mut [u8], pcr_27mhz: u64) {
    let pcr_base = pcr_27mhz / 300;
    let pcr_ext = pcr_27mhz % 300;
    buf[0] = ((pcr_base >> 25) & 0xFF) as u8;
    buf[1] = ((pcr_base >> 17) & 0xFF) as u8;
    buf[2] = ((pcr_base >> 9) & 0xFF) as u8;
    buf[3] = ((pcr_base >> 1) & 0xFF) as u8;
    buf[4] = (((pcr_base & 0x1) << 7) as u8) | 0x7E | (((pcr_ext >> 8) & 0x1) as u8);
    buf[5] = (pcr_ext & 0xFF) as u8;
}

pub fn pts_from_us(presentation_time_us: i64) -> u64 {
    if presentation_time_us <= 0 {
        return 0;
    }
    (presentation_time_us as u64 * TIMESCALE_90KHZ) / 1_000_000
}
