use crate::{MpegTsMuxer, SrtService, SrtServiceConfig, SrtServiceStatus};

pub struct SrtMpegTsSender {
    service: SrtService,
    muxer: MpegTsMuxer,
}

impl SrtMpegTsSender {
    pub fn new(config: SrtServiceConfig) -> Self {
        Self {
            service: SrtService::new(config),
            muxer: MpegTsMuxer::new(),
        }
    }

    pub fn start(&mut self) -> Result<(), String> {
        self.service.start()
    }

    pub fn stop(&mut self) -> Result<(), String> {
        self.service.stop()
    }

    pub fn status(&self) -> SrtServiceStatus {
        self.service.status()
    }

    pub fn service(&self) -> &SrtService {
        &self.service
    }

    pub fn service_mut(&mut self) -> &mut SrtService {
        &mut self.service
    }

    pub fn send_h264_access_unit(
        &mut self,
        access_unit: &[u8],
        pts_90khz: u64,
        is_random_access: bool,
    ) -> Result<(), String> {
        let payload = self
            .muxer
            .push_h264_access_unit(access_unit, pts_90khz, is_random_access);
        self.service.send(payload)
    }
}
