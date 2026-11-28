//! Game client for connecting to multiplayer servers

use mxbikes_shared::{
    protocol::*,
    types::*,
    serialization::*,
};
use std::{
    net::SocketAddr,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    net::UdpSocket,
    sync::{mpsc, RwLock},
    time::interval,
};
use tracing::{info, warn, error, debug};
use anyhow::Result;
use parking_lot::Mutex;
use dashmap::DashMap;
use uuid::Uuid;

use crate::settings::LauncherSettings;

/// Game client for connecting to MX Bikes multiplayer servers
pub struct GameClient {
    settings: LauncherSettings,
    player_name: String,
    player_id: PlayerId,
    bike_id: BikeId,
    socket: Arc<UdpSocket>,
    server_addr: Option<SocketAddr>,
    connected: Arc<Mutex<bool>>,
    sequence: Mutex<u32>,
    last_ping: Mutex<Instant>,
    ping: Mutex<u32>,

    // State
    local_bike_state: Mutex<BikeState>,
    remote_states: DashMap<PlayerId, BikeState>,
    remote_riders: DashMap<PlayerId, RiderState>,
    players: DashMap<PlayerId, PlayerInfo>,

    // Channels
    event_tx: mpsc::Sender<ClientEvent>,
    event_rx: Mutex<Option<mpsc::Receiver<ClientEvent>>>,

    // Track
    current_track: Mutex<Option<TrackInfo>>,
    track_download: Mutex<Option<TrackDownload>>,
}

#[derive(Debug, Clone)]
pub enum ClientEvent {
    Connected,
    Disconnected(String),
    PlayerJoined(PlayerInfo),
    PlayerLeft(PlayerId),
    PlayerUpdated(PlayerInfo),
    BikeStateUpdate(Vec<BikeState>),
    RiderStateUpdate(Vec<RiderState>),
    ChatMessage(ChatMessage),
    SessionStateChange(SessionState, Option<u32>),
    LapTime(LapTime),
    RaceResults(Vec<RaceResult>),
    TrackDownloadProgress(f32),
    TrackDownloadComplete(TrackInfo),
    Error(String),
}

#[derive(Debug)]
struct TrackDownload {
    track_name: String,
    total_chunks: u32,
    received_chunks: u32,
    chunks: Vec<Option<Vec<u8>>>,
    checksum: String,
}

impl GameClient {
    pub async fn new(player_name: String, settings: LauncherSettings) -> Result<Self> {
        let socket = Arc::new(UdpSocket::bind("0.0.0.0:0").await?);
        socket.set_recv_buffer_size(1024 * 1024)?;
        socket.set_send_buffer_size(1024 * 1024)?;

        let (event_tx, event_rx) = mpsc::channel(1000);

        Ok(Self {
            settings,
            player_name,
            player_id: PlayerId::new(),
            bike_id: BikeId::new(),
            socket,
            server_addr: None,
            connected: Arc::new(Mutex::new(false)),
            sequence: Mutex::new(0),
            last_ping: Mutex::new(Instant::now()),
            ping: Mutex::new(0),
            local_bike_state: Mutex::new(BikeState::new(BikeId::new(), PlayerId::new())),
            remote_states: DashMap::new(),
            remote_riders: DashMap::new(),
            players: DashMap::new(),
            event_tx,
            event_rx: Mutex::new(Some(event_rx)),
            current_track: Mutex::new(None),
            track_download: Mutex::new(None),
        })
    }

    pub async fn connect(&mut self, addr: SocketAddr) -> Result<()> {
        info!("Connecting to {}...", addr);
        self.server_addr = Some(addr);

        // Send hello packet
        self.send_hello().await?;

        // Start receive loop
        self.start_receive_loop().await;

        // Start ping loop
        self.start_ping_loop().await;

        // Start state send loop
        self.start_state_send_loop().await;

        // Wait for welcome response
        self.wait_for_welcome().await?;

        *self.connected.lock() = true;
        info!("Connected to server!");
        Ok(())
    }

    async fn send_hello(&self) -> Result<()> {
        let msg = ClientMessage::Hello {
            protocol_version: PROTOCOL_VERSION,
            player_name: self.player_name.clone(),
            password: None,
            bike_model: "default".to_string(),
            bike_skin: "default".to_string(),
            rider_model: "default".to_string(),
            rider_skin: "default".to_string(),
        };

        self.send_message(&Message::Client(msg)).await
    }

    async fn wait_for_welcome(&self) -> Result<()> {
        let mut rx = self.event_rx.lock().take().unwrap();

        while let Some(event) = rx.recv().await {
            match event {
                ClientEvent::Connected => {
                    self.event_rx.lock().replace(rx);
                    return Ok(());
                }
                ClientEvent::Disconnected(reason) => {
                    self.event_rx.lock().replace(rx);
                    return Err(anyhow::anyhow!("Connection rejected: {}", reason));
                }
                ClientEvent::Error(e) => {
                    self.event_rx.lock().replace(rx);
                    return Err(anyhow::anyhow!("Connection error: {}", e));
                }
                _ => {
                    // Re-queue other events
                    self.event_tx.send(event).await.ok();
                }
            }
        }

        Err(anyhow::anyhow!("Connection closed unexpectedly"))
    }

    pub async fn run(&mut self) -> Result<()> {
        let mut rx = self.event_rx.lock().take().unwrap();

        while *self.connected.lock() {
            tokio::select! {
                event = rx.recv() => {
                    match event {
                        Some(event) => self.handle_event(event).await,
                        None => break, // Channel closed
                    }
                }
                _ = tokio::time::sleep(Duration::from_millis(16)) => {
                    // Game loop tick (60 FPS)
                    self.tick().await;
                }
            }
        }

        Ok(())
    }

    async fn handle_event(&self, event: ClientEvent) {
        match event {
            ClientEvent::Connected => {
                info!("Client connected event");
            }
            ClientEvent::Disconnected(reason) => {
                warn!("Disconnected: {}", reason);
                *self.connected.lock() = false;
            }
            ClientEvent::PlayerJoined(player) => {
                info!("Player joined: {}", player.name);
                self.players.insert(player.id, player);
            }
            ClientEvent::PlayerLeft(player_id) => {
                info!("Player left: {}", player_id);
                self.players.remove(&player_id);
                self.remote_states.remove(&player_id);
                self.remote_riders.remove(&player_id);
            }
            ClientEvent::PlayerUpdated(player) => {
                self.players.insert(player.id, player);
            }
            ClientEvent::BikeStateUpdate(states) => {
                for state in states {
                    if state.player_id != self.player_id {
                        self.remote_states.insert(state.player_id, state);
                    }
                }
            }
            ClientEvent::RiderStateUpdate(states) => {
                for state in states {
                    if state.player_id != self.player_id {
                        self.remote_riders.insert(state.player_id, state);
                    }
                }
            }
            ClientEvent::ChatMessage(chat) => {
                info!("[CHAT] {}: {}", chat.player_name, chat.message);
            }
            ClientEvent::SessionStateChange(state, countdown) => {
                info!("Session state changed: {:?}", state);
            }
            ClientEvent::LapTime(lap) => {
                info!("Lap time: {} - {:?}", lap.player_id, lap.total_time);
            }
            ClientEvent::RaceResults(results) => {
                info!("Race finished with {} results", results.len());
            }
            ClientEvent::TrackDownloadProgress(progress) => {
                debug!("Track download: {:.1}%", progress * 100.0);
            }
            ClientEvent::TrackDownloadComplete(track) => {
                info!("Track download complete: {}", track.name);
                *self.current_track.lock() = Some(track);
            }
            ClientEvent::Error(e) => {
                error!("Client error: {}", e);
            }
        }
    }

    async fn tick(&self) {
        // Update local bike state from game plugin (via IPC)
        // This would read from shared memory or named pipe

        // Send input to server
        self.send_input().await;
    }

    async fn send_input(&self) {
        // Get input from game plugin
        let input = self.get_local_input().await;

        let msg = ClientMessage::Input {
            sequence: self.next_sequence(),
            throttle: input.throttle,
            brake: input.brake,
            steering: input.steering,
            clutch: input.clutch,
            gear_up: input.gear_up,
            gear_down: input.gear_down,
            lean_left: input.lean_left,
            lean_right: input.lean_right,
            timestamp: current_timestamp_ms(),
        };

        let _ = self.send_message(&Message::Client(msg)).await;
    }

    async fn get_local_input(&self) -> LocalInput {
        // Read from shared memory / named pipe that the game plugin writes to
        // For now, return zero input
        LocalInput::default()
    }

    async fn send_bike_state(&self) {
        let state = self.local_bike_state.lock().clone();
        let msg = ClientMessage::BikeStateUpdate(state);
        let _ = self.send_message(&Message::Client(msg)).await;
    }

    async fn send_rider_state(&self) {
        // Similar to bike state
    }

    async fn send_message(&self, msg: &Message) -> Result<()> {
        let addr = match self.server_addr {
            Some(addr) => addr,
            None => return Ok(()),
        };

        let payload = serialize_protocol_message(msg)?;
        let header = PacketHeader::new(self.next_sequence(), payload.len() as u32, PacketFlags::NONE);
        let mut packet = Vec::with_capacity(32 + payload.len());
        packet.extend_from_slice(&serialize_message(&header)?);
        packet.extend_from_slice(&payload);

        self.socket.send_to(&packet, addr).await?;
        Ok(())
    }

    fn next_sequence(&self) -> u32 {
        let mut seq = self.sequence.lock();
        *seq = seq.wrapping_add(1);
        *seq
    }

    async fn start_receive_loop(&self) {
        let socket = self.socket.clone();
        let event_tx = self.event_tx.clone();
        let connected = self.connected.clone();

        tokio::spawn(async move {
            let mut buf = vec![0u8; MAX_PACKET_SIZE];
            let mut reader = PacketReader::new();

            loop {
                if !*connected.lock() {
                    break;
                }

                match socket.recv_from(&mut buf).await {
                    Ok((len, addr)) => {
                        reader.feed(&buf[..len]);
                        if let Ok(packets) = reader.read_packets() {
                            for (header, payload) in packets {
                                if let Ok(msg) = deserialize_protocol_message(&payload) {
                                    if let Err(e) = Self::handle_server_message(msg, &event_tx).await {
                                        warn!("Error handling server message: {}", e);
                                    }
                                }
                            }
                        }
                    }
                    Err(e) => {
                        error!("Receive error: {}", e);
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                }
            }
        });
    }

    async fn handle_server_message(msg: Message, event_tx: &mpsc::Sender<ClientEvent>) -> Result<()> {
        match msg {
            Message::Server(server_msg) => {
                match server_msg {
                    ServerMessage::Welcome { protocol_version, player_id, server_config, current_session_state, players } => {
                        let _ = event_tx.send(ClientEvent::Connected).await;
                        // Store player_id, server_config, etc.
                        for player in players {
                            let _ = event_tx.send(ClientEvent::PlayerJoined(player)).await;
                        }
                        let _ = event_tx.send(ClientEvent::SessionStateChange(current_session_state, None)).await;
                    }
                    ServerMessage::Rejected { reason } => {
                        let _ = event_tx.send(ClientEvent::Disconnected(reason)).await;
                    }
                    ServerMessage::SessionStateChange { state, countdown } => {
                        let _ = event_tx.send(ClientEvent::SessionStateChange(state, countdown)).await;
                    }
                    ServerMessage::PlayerJoined { player } => {
                        let _ = event_tx.send(ClientEvent::PlayerJoined(player)).await;
                    }
                    ServerMessage::PlayerLeft { player_id, reason: _ } => {
                        let _ = event_tx.send(ClientEvent::PlayerLeft(player_id)).await;
                    }
                    ServerMessage::PlayerUpdated { player } => {
                        let _ = event_tx.send(ClientEvent::PlayerUpdated(player)).await;
                    }
                    ServerMessage::PlayerList { players } => {
                        for player in players {
                            let _ = event_tx.send(ClientEvent::PlayerJoined(player)).await;
                        }
                    }
                    ServerMessage::BikeStateUpdate { states } => {
                        let _ = event_tx.send(ClientEvent::BikeStateUpdate(states)).await;
                    }
                    ServerMessage::RiderStateUpdate { states } => {
                        let _ = event_tx.send(ClientEvent::RiderStateUpdate(states)).await;
                    }
                    ServerMessage::Chat(chat) => {
                        let _ = event_tx.send(ClientEvent::ChatMessage(chat)).await;
                    }
                    ServerMessage::Voice(_voice) => {
                        // Handle voice
                    }
                    ServerMessage::TrackChunk { chunk_index, total_chunks, data, checksum } => {
                        // Handle track download
                    }
                    ServerMessage::TrackComplete { checksum } => {
                        // Track download complete
                    }
                    ServerMessage::Pong { sequence: _, server_timestamp } => {
                        // Calculate ping
                    }
                    ServerMessage::LapTime(lap) => {
                        let _ = event_tx.send(ClientEvent::LapTime(lap)).await;
                    }
                    ServerMessage::RaceResults { results } => {
                        let _ = event_tx.send(ClientEvent::RaceResults(results)).await;
                    }
                    ServerMessage::AdminResponse { success: _, message: _ } => {
                        // Handle admin response
                    }
                    ServerMessage::ShutdownWarning { seconds, reason } => {
                        let _ = event_tx.send(ClientEvent::Disconnected(format!("Server shutting down in {}s: {}", seconds, reason))).await;
                    }
                    ServerMessage::Error { code: _, message } => {
                        let _ = event_tx.send(ClientEvent::Error(message)).await;
                    }
                }
            }
            Message::Client(_) => {
                // Ignore client messages from server
            }
        }
        Ok(())
    }

    async fn start_ping_loop(&self) {
        let socket = self.socket.clone();
        let connected = self.connected.clone();
        let server_addr = self.server_addr;
        let sequence = self.sequence.clone();
        let last_ping = self.last_ping.clone();
        let ping = self.ping.clone();

        tokio::spawn(async move {
            let mut interval = interval(Duration::from_secs(1));
            loop {
                interval.tick().await;
                if !*connected.lock() {
                    break;
                }

                if let Some(addr) = server_addr {
                    let seq = {
                        let mut s = sequence.lock();
                        *s = s.wrapping_add(1);
                        *s
                    };

                    let msg = ClientMessage::Ping {
                        sequence: seq,
                        timestamp: current_timestamp_ms(),
                    };

                    let payload = serialize_protocol_message(&Message::Client(msg)).unwrap();
                    let header = PacketHeader::new(seq, payload.len() as u32, PacketFlags::NONE);
                    let mut packet = Vec::with_capacity(32 + payload.len());
                    packet.extend_from_slice(&serialize_message(&header).unwrap());
                    packet.extend_from_slice(&payload);

                    if socket.send_to(&packet, addr).await.is_err() {
                        break;
                    }

                    *last_ping.lock() = Instant::now();
                }
            }
        });
    }

    async fn start_state_send_loop(&self) {
        let socket = self.socket.clone();
        let connected = self.connected.clone();
        let server_addr = self.server_addr;
        let sequence = self.sequence.clone();
        let local_state = self.local_bike_state.clone();

        tokio::spawn(async move {
            let mut interval = interval(Duration::from_millis(50)); // 20 Hz
            loop {
                interval.tick().await;
                if !*connected.lock() {
                    break;
                }

                if let Some(addr) = server_addr {
                    let state = local_state.lock().clone();
                    let msg = ClientMessage::BikeStateUpdate(state);

                    let payload = serialize_protocol_message(&Message::Client(msg)).unwrap();
                    let seq = {
                        let mut s = sequence.lock();
                        *s = s.wrapping_add(1);
                        *s
                    };
                    let header = PacketHeader::new(seq, payload.len() as u32, PacketFlags::NONE);
                    let mut packet = Vec::with_capacity(32 + payload.len());
                    packet.extend_from_slice(&serialize_message(&header).unwrap());
                    packet.extend_from_slice(&payload);

                    let _ = socket.send_to(&packet, addr).await;
                }
            }
        });
    }

    pub fn get_remote_bike_states(&self) -> Vec<BikeState> {
        self.remote_states.iter().map(|e| e.value().clone()).collect()
    }

    pub fn get_remote_rider_states(&self) -> Vec<RiderState> {
        self.remote_riders.iter().map(|e| e.value().clone()).collect()
    }

    pub fn get_players(&self) -> Vec<PlayerInfo> {
        self.players.iter().map(|e| e.value().clone()).collect()
    }

    pub fn is_connected(&self) -> bool {
        *self.connected.lock()
    }

    pub fn get_ping(&self) -> u32 {
        *self.ping.lock()
    }
}

#[derive(Debug, Clone, Default)]
struct LocalInput {
    throttle: f32,
    brake: f32,
    steering: f32,
    clutch: f32,
    gear_up: bool,
    gear_down: bool,
    lean_left: bool,
    lean_right: bool,
}

fn current_timestamp_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}