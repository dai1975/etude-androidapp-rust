use std::net::SocketAddr;

use srt_mpegts::{SrtService, SrtServiceConfig};

#[derive(Clone, Debug, Default)]
pub struct StreamTransportStatus {
    pub transport_name: &'static str,
    pub mode_label: String,
    pub bind_addr: Option<SocketAddr>,
    pub peer_addr: Option<SocketAddr>,
    pub state_label: String,
    pub packets_sent: u64,
    pub bytes_sent: u64,
    pub packets_received: u64,
    pub bytes_received: u64,
    pub payloads_dropped: u64,
    pub bytes_dropped: u64,
    pub last_error: Option<String>,
}

pub trait StreamTransport: Send {
    fn transport_name(&self) -> &'static str;
    fn mode_label(&self) -> String;
    fn start(&mut self) -> Result<(), String>;
    fn send(&self, payload: Vec<u8>) -> Result<(), String>;
    fn status(&self) -> StreamTransportStatus;
}

pub struct SrtTransport {
    service: SrtService,
}

impl SrtTransport {
    pub fn new(config: SrtServiceConfig) -> Self {
        Self {
            service: SrtService::new(config),
        }
    }
}

impl StreamTransport for SrtTransport {
    fn transport_name(&self) -> &'static str {
        "srt"
    }

    fn mode_label(&self) -> String {
        self.service.role().as_str().to_string()
    }

    fn start(&mut self) -> Result<(), String> {
        self.service.start()
    }

    fn send(&self, payload: Vec<u8>) -> Result<(), String> {
        self.service.send(payload)
    }

    fn status(&self) -> StreamTransportStatus {
        let status = self.service.status();
        StreamTransportStatus {
            transport_name: self.transport_name(),
            mode_label: self.mode_label(),
            bind_addr: Some(self.service.bind_addr()),
            peer_addr: status.peer_addr,
            state_label: format!("{:?}/{:?}", status.state, status.connection_state),
            packets_sent: status.packets_sent,
            bytes_sent: status.bytes_sent,
            packets_received: status.packets_received,
            bytes_received: status.bytes_received,
            payloads_dropped: status.payloads_dropped,
            bytes_dropped: status.bytes_dropped,
            last_error: status.last_error,
        }
    }
}
