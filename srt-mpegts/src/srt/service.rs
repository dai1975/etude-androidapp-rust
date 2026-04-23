use std::{
    collections::{HashMap, VecDeque},
    net::SocketAddr,
    sync::{Arc, Mutex},
    thread,
    time::Instant,
};

use getrandom::fill as getrandom_fill;
use shiguredo_srt::{
    ConnectionEvent, ConnectionOptions, ConnectionOutput, ConnectionRole, ConnectionState,
    SrtConnection, TimerId, Timestamp,
};
use tokio::{net::UdpSocket, runtime::Runtime, sync::mpsc};

const PKG_VERSION: &str = env!("CARGO_PKG_VERSION");
const TS_PACKET_SIZE: usize = 188;
const SRT_PAYLOAD_SIZE: usize = TS_PACKET_SIZE * 7;
const MAX_PENDING_PAYLOADS: usize = 256;
const MAX_PENDING_BYTES: usize = 512 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SrtRole {
    Listener,
    Caller,
}

impl SrtRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Listener => "listener",
            Self::Caller => "caller",
        }
    }

    pub fn is_listener(self) -> bool {
        matches!(self, Self::Listener)
    }

    pub fn is_caller(self) -> bool {
        matches!(self, Self::Caller)
    }

    fn to_connection_role(self) -> ConnectionRole {
        match self {
            Self::Listener => ConnectionRole::Listener,
            Self::Caller => ConnectionRole::Caller,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SrtServiceConfig {
    pub role: SrtRole,
    pub bind_addr: SocketAddr,
    pub peer_addr: Option<SocketAddr>,
    pub stream_id: Option<String>,
    pub passphrase: Option<String>,
    pub tsbpd_delay_ms: u16,
    pub debug: bool,
}

impl SrtServiceConfig {
    pub fn new(role: SrtRole, bind_addr: SocketAddr) -> Self {
        Self {
            role,
            bind_addr,
            peer_addr: None,
            stream_id: None,
            passphrase: None,
            tsbpd_delay_ms: 120,
            debug: false,
        }
    }

    pub fn with_peer_addr(mut self, peer_addr: SocketAddr) -> Self {
        self.peer_addr = Some(peer_addr);
        self
    }

    pub fn with_stream_id(mut self, stream_id: impl Into<String>) -> Self {
        self.stream_id = Some(stream_id.into());
        self
    }

    pub fn with_passphrase(mut self, passphrase: impl Into<String>) -> Self {
        self.passphrase = Some(passphrase.into());
        self
    }

    pub fn with_tsbpd_delay_ms(mut self, tsbpd_delay_ms: u16) -> Self {
        self.tsbpd_delay_ms = tsbpd_delay_ms;
        self
    }

    pub fn with_debug(mut self, debug: bool) -> Self {
        self.debug = debug;
        self
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SrtServiceState {
    #[default]
    Idle,
    Starting,
    Running,
    Stopped,
    Faulted,
}

#[derive(Clone, Debug, Default)]
pub struct SrtServiceStatus {
    pub worker_running: bool,
    pub state: SrtServiceState,
    pub connection_state: Option<ConnectionState>,
    pub peer_addr: Option<SocketAddr>,
    pub packets_sent: u64,
    pub packets_received: u64,
    pub bytes_sent: u64,
    pub bytes_received: u64,
    pub payloads_dropped: u64,
    pub bytes_dropped: u64,
    pub last_error: Option<String>,
}

#[derive(Debug)]
pub struct SrtService {
    config: SrtServiceConfig,
    state: SrtServiceState,
    status: Arc<Mutex<SrtServiceStatus>>,
    cmd_tx: Option<mpsc::UnboundedSender<ServiceCommand>>,
    worker: Option<thread::JoinHandle<()>>,
}

#[derive(Debug)]
enum ServiceCommand {
    Send(Vec<u8>),
    Stop,
}

struct ServiceRuntime {
    config: SrtServiceConfig,
    status: Arc<Mutex<SrtServiceStatus>>,
    cmd_rx: mpsc::UnboundedReceiver<ServiceCommand>,
    socket: UdpSocket,
    connection: SrtConnection,
    started_at: Instant,
    peer_addr: Option<SocketAddr>,
    timers: HashMap<TimerId, Instant>,
    pending_payloads: VecDeque<Vec<u8>>,
    pending_payload_bytes: usize,
}

impl SrtService {
    pub fn new(config: SrtServiceConfig) -> Self {
        Self {
            config,
            state: SrtServiceState::Idle,
            status: Arc::new(Mutex::new(SrtServiceStatus::default())),
            cmd_tx: None,
            worker: None,
        }
    }

    pub fn config(&self) -> &SrtServiceConfig {
        &self.config
    }

    pub fn config_mut(&mut self) -> &mut SrtServiceConfig {
        &mut self.config
    }

    pub fn role(&self) -> SrtRole {
        self.config.role
    }

    pub fn state(&self) -> SrtServiceState {
        self.state
    }

    pub fn status(&self) -> SrtServiceStatus {
        self.status.lock().unwrap().clone()
    }

    pub fn bind_addr(&self) -> SocketAddr {
        self.config.bind_addr
    }

    pub fn peer_addr(&self) -> Option<SocketAddr> {
        self.config.peer_addr
    }

    pub fn set_peer_addr(&mut self, peer_addr: Option<SocketAddr>) {
        self.config.peer_addr = peer_addr;
    }

    pub fn start(&mut self) -> Result<(), String> {
        if matches!(
            self.state,
            SrtServiceState::Starting | SrtServiceState::Running
        ) {
            return Ok(());
        }
        if self.config.role.is_caller() && self.config.peer_addr.is_none() {
            return Err("caller mode requires peer_addr".to_string());
        }

        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let config = self.config.clone();
        let status = Arc::clone(&self.status);

        self.state = SrtServiceState::Starting;
        Self::update_status(&status, |s| {
            s.state = SrtServiceState::Starting;
            s.worker_running = false;
            s.last_error = None;
        });

        let worker = thread::Builder::new()
            .name("method5-srt".to_string())
            .spawn(move || {
                let runtime = match Runtime::new() {
                    Ok(runtime) => runtime,
                    Err(err) => {
                        Self::update_status(&status, |s| {
                            s.state = SrtServiceState::Faulted;
                            s.last_error = Some(format!("failed to create tokio runtime: {err}"));
                        });
                        return;
                    }
                };

                let result =
                    runtime.block_on(ServiceRuntime::run(config, Arc::clone(&status), cmd_rx));
                if let Err(err) = result {
                    Self::update_status(&status, |s| {
                        s.state = SrtServiceState::Faulted;
                        s.worker_running = false;
                        s.last_error = Some(err);
                    });
                }
            })
            .map_err(|err| err.to_string())?;

        self.cmd_tx = Some(cmd_tx);
        self.worker = Some(worker);
        self.state = SrtServiceState::Running;
        Ok(())
    }

    pub fn send(&self, payload: Vec<u8>) -> Result<(), String> {
        let Some(cmd_tx) = &self.cmd_tx else {
            return Err("service is not running".to_string());
        };
        for chunk in split_payload_for_srt(&payload) {
            cmd_tx
                .send(ServiceCommand::Send(chunk))
                .map_err(|_| "failed to send payload to srt worker".to_string())?;
        }
        Ok(())
    }

    pub fn stop(&mut self) -> Result<(), String> {
        if let Some(cmd_tx) = self.cmd_tx.take() {
            let _ = cmd_tx.send(ServiceCommand::Stop);
        }
        if let Some(worker) = self.worker.take() {
            worker
                .join()
                .map_err(|_| "srt worker thread panicked".to_string())?;
        }
        self.state = SrtServiceState::Stopped;
        Self::update_status(&self.status, |s| {
            s.state = SrtServiceState::Stopped;
            s.worker_running = false;
        });
        Ok(())
    }

    pub fn reset(&mut self) -> Result<(), String> {
        self.stop()?;
        self.state = SrtServiceState::Idle;
        Self::update_status(&self.status, |s| {
            *s = SrtServiceStatus::default();
        });
        Ok(())
    }

    fn update_status(status: &Arc<Mutex<SrtServiceStatus>>, f: impl FnOnce(&mut SrtServiceStatus)) {
        if let Ok(mut status) = status.lock() {
            f(&mut status);
        }
    }
}

fn split_payload_for_srt(payload: &[u8]) -> Vec<Vec<u8>> {
    if payload.is_empty() {
        return Vec::new();
    }

    // Preserve TS packet boundaries when the input is MPEG-TS, which is what
    // ffmpeg/OBS examples in srt-rs expect on the sender side.
    if payload.len() >= TS_PACKET_SIZE && payload.len() % TS_PACKET_SIZE == 0 {
        return payload
            .chunks(SRT_PAYLOAD_SIZE)
            .map(|chunk| chunk.to_vec())
            .collect();
    }

    vec![payload.to_vec()]
}

impl Drop for SrtService {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

impl ServiceRuntime {
    fn debug_log(&self, message: impl AsRef<str>) {
        if self.config.debug {
            eprintln!("[SRT service] {}", message.as_ref());
        }
    }

    async fn run(
        config: SrtServiceConfig,
        status: Arc<Mutex<SrtServiceStatus>>,
        cmd_rx: mpsc::UnboundedReceiver<ServiceCommand>,
    ) -> Result<(), String> {
        let socket = UdpSocket::bind(config.bind_addr)
            .await
            .map_err(|err| format!("failed to bind UDP socket at {}: {err}", config.bind_addr))?;

        let connection = Self::build_connection(&config)?;
        let started_at = Instant::now();
        let peer_addr = config.peer_addr;

        let mut runtime = Self {
            config,
            status,
            cmd_rx,
            socket,
            connection,
            started_at,
            peer_addr,
            timers: HashMap::new(),
            pending_payloads: VecDeque::new(),
            pending_payload_bytes: 0,
        };

        eprintln!(
            "[SRT service] startup version={} role={} bind={} peer={:?}",
            PKG_VERSION,
            runtime.config.role.as_str(),
            runtime.config.bind_addr,
            runtime.peer_addr
        );
        runtime.mark_running();

        if runtime.config.role.is_caller() {
            let now = runtime.now_timestamp();
            runtime
                .connection
                .connect(now)
                .map_err(|err| format!("failed to start caller handshake: {err}"))?;
            runtime.process_outputs().await?;
        }

        runtime.event_loop().await
    }

    fn build_connection(config: &SrtServiceConfig) -> Result<SrtConnection, String> {
        let socket_id = rand_u32() & 0x7fff_ffff;
        let initial_seq = config
            .role
            .is_caller()
            .then(|| rand_u32() & 0x7fff_ffff);
        let options = ConnectionOptions {
            socket_id,
            initial_seq,
            passphrase: config.passphrase.clone(),
            stream_id: config.stream_id.clone(),
            tsbpd_delay: config.tsbpd_delay_ms,
            debug: config.debug,
            ..Default::default()
        };

        Ok(match config.role.to_connection_role() {
            ConnectionRole::Listener => SrtConnection::new_listener(options),
            ConnectionRole::Caller => SrtConnection::new_caller(options),
        })
    }

    async fn event_loop(&mut self) -> Result<(), String> {
        let mut recv_buf = vec![0u8; 2048];

        loop {
            self.fire_due_timers()?;
            self.process_connection_events();
            self.process_pending_payloads()?;
            self.process_outputs().await?;

            let sleep = tokio::time::sleep(self.next_wait_duration());
            tokio::pin!(sleep);

            tokio::select! {
                Some(cmd) = self.cmd_rx.recv() => {
                    if self.handle_command(cmd)? {
                        break;
                    }
                }
                recv = self.socket.recv_from(&mut recv_buf) => {
                    let (len, addr) = recv.map_err(|err| format!("udp recv_from failed: {err}"))?;
                    self.handle_recv_packet(&recv_buf[..len], addr)?;
                }
                _ = &mut sleep => {
                    self.fire_due_timers()?;
                }
            }
        }

        Ok(())
    }

    fn now_timestamp(&self) -> Timestamp {
        Timestamp::from_micros(self.started_at.elapsed().as_micros() as u64)
    }

    fn next_wait_duration(&self) -> std::time::Duration {
        let now = Instant::now();
        let timer_wait = self
            .timers
            .values()
            .map(|deadline| deadline.saturating_duration_since(now))
            .min()
            .unwrap_or_else(|| std::time::Duration::from_millis(250));

        let pacing_wait = if self.connection.state() == ConnectionState::Connected
            && !self.pending_payloads.is_empty()
        {
            let micros = self.connection.time_until_send(self.now_timestamp());
            std::time::Duration::from_micros(micros)
        } else {
            std::time::Duration::from_millis(250)
        };

        timer_wait.min(pacing_wait)
    }

    fn handle_command(&mut self, cmd: ServiceCommand) -> Result<bool, String> {
        match cmd {
            ServiceCommand::Send(payload) => {
                if self.connection.state() != ConnectionState::Connected {
                    self.debug_log(format!(
                        "dropping payload while not connected: len={} state={:?}",
                        payload.len(),
                        self.connection.state()
                    ));
                    self.drop_payload(payload.len());
                    return Ok(false);
                }

                let payload_len = payload.len();
                self.pending_payload_bytes += payload.len();
                self.pending_payloads.push_back(payload);
                self.trim_pending_payloads();
                self.debug_log(format!(
                    "queued payload: len={} pending={} pending_bytes={}",
                    payload_len,
                    self.pending_payloads.len(),
                    self.pending_payload_bytes
                ));
                Ok(false)
            }
            ServiceCommand::Stop => {
                let now = self.now_timestamp();
                self.debug_log("received stop command");
                self.connection.disconnect(now);
                Ok(true)
            }
        }
    }

    fn handle_recv_packet(&mut self, packet: &[u8], addr: SocketAddr) -> Result<(), String> {
        if self.peer_addr.is_none() && self.config.role.is_listener() {
            self.peer_addr = Some(addr);
            self.update_status(|status| {
                status.peer_addr = Some(addr);
            });
        }

        if self.peer_addr != Some(addr) {
            return Ok(());
        }

        let now = self.now_timestamp();
        self.connection
            .feed_recv_buf(packet, now)
            .map_err(|err| format!("srt feed_recv_buf failed: {err}"))?;
        self.debug_log(format!(
            "recv packet: len={} from={} connection_state={:?}",
            packet.len(),
            addr,
            self.connection.state()
        ));

        self.update_status(|status| {
            status.packets_received += 1;
            status.bytes_received += packet.len() as u64;
        });

        Ok(())
    }

    fn fire_due_timers(&mut self) -> Result<(), String> {
        let now_instant = Instant::now();
        let mut due = Vec::new();
        for (&timer_id, &deadline) in &self.timers {
            if deadline <= now_instant {
                due.push(timer_id);
            }
        }

        let now = self.now_timestamp();
        for timer_id in due {
            self.timers.remove(&timer_id);
            self.connection
                .handle_timer(timer_id, now)
                .map_err(|err| format!("srt timer {timer_id:?} failed: {err}"))?;
        }

        Ok(())
    }

    fn process_connection_events(&mut self) {
        while let Some(event) = self.connection.poll_event() {
            match event {
                ConnectionEvent::Connected => {
                    self.debug_log(format!(
                        "connection event: Connected peer={:?}",
                        self.peer_addr
                    ));
                    self.clear_pending_payloads();
                    self.update_status(|status| {
                        status.connection_state = Some(ConnectionState::Connected);
                    });
                }
                ConnectionEvent::StateChanged(state) => {
                    self.debug_log(format!(
                        "connection event: StateChanged({state:?}) peer={:?}",
                        self.peer_addr
                    ));
                    if state == ConnectionState::Connected {
                        self.clear_pending_payloads();
                    }
                    self.update_status(|status| {
                        status.connection_state = Some(state);
                    });
                }
                ConnectionEvent::Disconnected { reason } => {
                    self.debug_log(format!("connection event: Disconnected reason={reason}"));
                    self.clear_pending_payloads();
                    self.update_status(|status| {
                        status.connection_state = Some(ConnectionState::Disconnected);
                        status.last_error = Some(reason);
                    });
                }
                ConnectionEvent::Error(reason) => {
                    self.debug_log(format!("connection event: Error reason={reason}"));
                    self.update_status(|status| {
                        status.last_error = Some(reason);
                    });
                }
                ConnectionEvent::DataReceived { .. } => {}
                ConnectionEvent::KeyRefreshNeeded { .. } => {}
            }
        }
    }

    fn process_pending_payloads(&mut self) -> Result<(), String> {
        while let Some(payload) = self.pending_payloads.front() {
            if self.connection.state() != ConnectionState::Connected {
                self.debug_log(format!(
                    "send loop blocked: state={:?} pending={} pending_bytes={}",
                    self.connection.state(),
                    self.pending_payloads.len(),
                    self.pending_payload_bytes
                ));
                break;
            }
            let now = self.now_timestamp();
            if !self.connection.can_send_with_pacing(now) {
                self.debug_log(format!(
                    "send loop paced off: pending={} pending_bytes={} now_us={}",
                    self.pending_payloads.len(),
                    self.pending_payload_bytes,
                    now.as_micros()
                ));
                break;
            }
            self.debug_log(format!(
                "sending payload to connection: len={} pending={} pending_bytes={} now_us={}",
                payload.len(),
                self.pending_payloads.len(),
                self.pending_payload_bytes,
                now.as_micros()
            ));
            self.connection
                .send(payload, now)
                .map_err(|err| format!("srt send failed: {err}"))?;
            if let Some(sent) = self.pending_payloads.pop_front() {
                self.pending_payload_bytes = self.pending_payload_bytes.saturating_sub(sent.len());
                self.debug_log(format!(
                    "payload accepted by connection: len={} pending={} pending_bytes={}",
                    sent.len(),
                    self.pending_payloads.len(),
                    self.pending_payload_bytes
                ));
            }
        }
        Ok(())
    }

    async fn process_outputs(&mut self) -> Result<(), String> {
        while let Some(output) = self.connection.poll_output() {
            match output {
                ConnectionOutput::SendPacket(packet) => {
                    let Some(peer_addr) = self.peer_addr else {
                        continue;
                    };
                    let packet_kind = describe_srt_packet(&packet);
                    self.debug_log(format!(
                        "udp send: {} len={} peer={} pending={} pending_bytes={}",
                        packet_kind,
                        packet.len(),
                        peer_addr,
                        self.pending_payloads.len(),
                        self.pending_payload_bytes
                    ));
                    self.socket
                        .send_to(&packet, peer_addr)
                        .await
                        .map_err(|err| format!("udp send_to {peer_addr} failed: {err}"))?;
                    self.update_status(|status| {
                        status.packets_sent += 1;
                        status.bytes_sent += packet.len() as u64;
                    });
                }
                ConnectionOutput::SetTimer {
                    id,
                    duration_micros,
                } => {
                    self.timers.insert(
                        id,
                        Instant::now() + std::time::Duration::from_micros(duration_micros.max(1)),
                    );
                }
                ConnectionOutput::ClearTimer { id } => {
                    self.timers.remove(&id);
                }
            }
        }
        Ok(())
    }

    fn mark_running(&self) {
        self.update_status(|status| {
            status.worker_running = true;
            status.state = SrtServiceState::Running;
            status.connection_state = Some(self.connection.state());
            status.peer_addr = self.peer_addr;
            status.last_error = None;
        });
    }

    fn update_status(&self, f: impl FnOnce(&mut SrtServiceStatus)) {
        if let Ok(mut status) = self.status.lock() {
            f(&mut status);
        }
    }

    fn trim_pending_payloads(&mut self) {
        while self.pending_payloads.len() > MAX_PENDING_PAYLOADS
            || self.pending_payload_bytes > MAX_PENDING_BYTES
        {
            let Some(dropped) = self.pending_payloads.pop_front() else {
                self.pending_payload_bytes = 0;
                break;
            };
            self.pending_payload_bytes = self.pending_payload_bytes.saturating_sub(dropped.len());
            self.debug_log(format!(
                "trimming pending payload: len={} pending={} pending_bytes={}",
                dropped.len(),
                self.pending_payloads.len(),
                self.pending_payload_bytes
            ));
            self.drop_payload(dropped.len());
        }
    }

    fn clear_pending_payloads(&mut self) {
        while let Some(dropped) = self.pending_payloads.pop_front() {
            self.debug_log(format!(
                "clearing pending payload: len={} pending={} pending_bytes={}",
                dropped.len(),
                self.pending_payloads.len().saturating_sub(1),
                self.pending_payload_bytes.saturating_sub(dropped.len())
            ));
            self.drop_payload(dropped.len());
        }
        self.pending_payload_bytes = 0;
    }

    fn drop_payload(&self, len: usize) {
        self.update_status(|status| {
            status.payloads_dropped += 1;
            status.bytes_dropped += len as u64;
        });
    }
}

fn rand_u32() -> u32 {
    let mut bytes = [0u8; 4];
    getrandom_fill(&mut bytes).expect("failed to generate random bytes");
    u32::from_le_bytes(bytes)
}

fn describe_srt_packet(packet: &[u8]) -> String {
    if packet.len() < 4 {
        return "short-packet".to_string();
    }

    let word = u32::from_be_bytes([packet[0], packet[1], packet[2], packet[3]]);
    if word & 0x8000_0000 == 0 {
        return format!("data seq={}", word & 0x7fff_ffff);
    }

    let control_type = (word >> 16) & 0x7fff;
    format!("control type=0x{control_type:04x}")
}
