//! Main game server implementation

use mxbikes_shared::{
    protocol::*,
    types::*,
    serialization::*,
};
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    net::UdpSocket,
    sync::{mpsc, RwLock, broadcast},
    time::interval,
};
use tracing::{info, warn, error, debug, instrument};
use anyhow::Result;
use parking_lot::Mutex;
use dashmap::DashMap;
use uuid::Uuid;

use crate::session::SessionManager;
use crate::player::PlayerManager;
use crate::track::TrackManager;
use crate::physics::PhysicsSync;
use crate::admin::AdminManager;

/// Main game server
pub struct GameServer {
    config: ServerConfig,
    socket: Arc<UdpSocket>,
    session_manager: Arc<SessionManager>,
    player_manager: Arc<PlayerManager>,
    track_manager: Arc<TrackManager>,
    physics_sync: Arc<PhysicsSync>,
    admin_manager: Arc<AdminManager>,
    shutdown_tx: broadcast::Sender<()>,
    sequence_counter: Mutex<u32>,
}

impl GameServer {
    pub async fn new(config: ServerConfig) -> Result<Self> {
        // Bind UDP socket
        let addr = format!("0.0.0.0:{}", config.port);
        let socket = Arc::new(UdpSocket::bind(&addr).await?);
        info!("Server listening on {}", addr);

        // Set socket buffer sizes for high throughput
        socket.set_recv_buffer_size(1024 * 1024)?;
        socket.set_send_buffer_size(1024 * 1024)?;

        let (shutdown_tx, _) = broadcast::channel(1);

        let sequence_counter = Mutex::new(0);

        let session_manager = Arc::new(SessionManager::new(config.clone()));
        let player_manager = Arc::new(PlayerManager::new(config.max_players));
        let track_manager = Arc::new(TrackManager::new());
        let physics_sync = Arc::new(PhysicsSync::new(config.tick_rate));
        let admin_manager = Arc::new(AdminManager::new());

        Ok(Self {
            config,
            socket,
            session_manager,
            player_manager,
            track_manager,
            physics_sync,
            admin_manager,
            shutdown_tx,
            sequence_counter,
        })
    }

    pub async fn run(&self) -> Result<()> {
        info!("Server started: {} ({} max players)", self.config.name, self.config.max_players);

        // Start background tasks
        let mut tasks = vec![];

        // Main packet receive loop
        tasks.push(self.run_receive_loop());

        // Physics tick loop
        tasks.push(self.run_physics_loop());

        // Session management loop
        tasks.push(self.session_manager.run_session_loop());

        // Player cleanup loop
        tasks.push(self.player_manager.run_cleanup_loop());

        // Admin command loop
        tasks.push(self.admin_manager.run_command_loop());

        // Wait for all tasks
        futures::future::join_all(tasks).await;

        Ok(())
    }

    async fn run_receive_loop(&self) {
        let mut buf = vec![0u8; MAX_PACKET_SIZE];
        let mut reader = PacketReader::new();

        loop {
            tokio::select! {
                _ = self.shutdown_tx.subscribe().recv() => break,
                result = self.socket.recv_from(&mut buf) => {
                    match result {
                        Ok((len, addr)) => {
                            reader.feed(&buf[..len]);
                            if let Ok(packets) = reader.read_packets() {
                                for (header, payload) in packets {
                                    if let Err(e) = self.handle_packet(addr, header, payload).await {
                                        warn!("Error handling packet from {}: {}", addr, e);
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            error!("Socket receive error: {}", e);
                            tokio::time::sleep(Duration::from_millis(100)).await;
                        }
                    }
                }
            }
        }
    }

    #[instrument(skip(self, payload))]
    async fn handle_packet(&self, addr: SocketAddr, header: PacketHeader, payload: Vec<u8>) -> Result<()> {
        // Deserialize message
        let message: Message = deserialize_protocol_message(&payload)?;

        match message {
            Message::Client(client_msg) => {
                self.handle_client_message(addr, client_msg).await?;
            }
            Message::Server(_) => {
                warn!("Received server message from client {}", addr);
            }
        }

        Ok(())
    }

    async fn handle_client_message(&self, addr: SocketAddr, msg: ClientMessage) -> Result<()> {
        match msg {
            ClientMessage::Hello { protocol_version, player_name, password, bike_model, bike_skin, rider_model, rider_skin } => {
                self.handle_hello(addr, protocol_version, player_name, password, bike_model, bike_skin, rider_model, rider_skin).await?;
            }
            ClientMessage::JoinRequest { track_checksum } => {
                self.handle_join_request(addr, track_checksum).await?;
            }
            ClientMessage::Input { sequence, throttle, brake, steering, clutch, gear_up, gear_down, lean_left, lean_right, timestamp } => {
                self.handle_input(addr, sequence, throttle, brake, steering, clutch, gear_up, gear_down, lean_left, lean_right, timestamp).await?;
            }
            ClientMessage::BikeStateUpdate(state) => {
                self.handle_bike_state_update(addr, state).await?;
            }
            ClientMessage::RiderStateUpdate(state) => {
                self.handle_rider_state_update(addr, state).await?;
            }
            ClientMessage::Chat(chat) => {
                self.handle_chat(addr, chat).await?;
            }
            ClientMessage::Voice(voice) => {
                self.handle_voice(addr, voice).await?;
            }
            ClientMessage::RequestTrack { track_name } => {
                self.handle_track_request(addr, track_name).await?;
            }
            ClientMessage::TrackChunk { chunk_index, total_chunks, data } => {
                self.handle_track_chunk(addr, chunk_index, total_chunks, data).await?;
            }
            ClientMessage::Ping { sequence, timestamp } => {
                self.handle_ping(addr, sequence, timestamp).await?;
            }
            ClientMessage::Ready { ready } => {
                self.handle_ready(addr, ready).await?;
            }
            ClientMessage::RequestPlayerList => {
                self.handle_player_list_request(addr).await?;
            }
            ClientMessage::AdminCommand { command, args } => {
                self.handle_admin_command(addr, command, args).await?;
            }
            ClientMessage::Disconnect { reason } => {
                self.handle_disconnect(addr, reason).await?;
            }
        }
        Ok(())
    }

    async fn handle_hello(&self, addr: SocketAddr, protocol_version: u32, player_name: String, password: Option<String>, bike_model: String, bike_skin: String, rider_model: String, rider_skin: String) -> Result<()> {
        // Check protocol version
        if protocol_version != PROTOCOL_VERSION {
            self.send_to_addr(addr, &ServerMessage::Rejected {
                reason: format!("Protocol version mismatch: server is {}, client is {}", PROTOCOL_VERSION, protocol_version),
            }).await?;
            return Ok(());
        }

        // Check password
        if let Some(ref server_password) = self.config.password {
            if password.as_ref() != Some(server_password) {
                self.send_to_addr(addr, &ServerMessage::Rejected {
                    reason: "Invalid password".to_string(),
                }).await?;
                return Ok(());
            }
        }

        // Check player limit
        if self.player_manager.count() >= self.config.max_players {
            self.send_to_addr(addr, &ServerMessage::Rejected {
                reason: "Server is full".to_string(),
            }).await?;
            return Ok(());
        }

        // Create player
        let player_id = PlayerId::new();
        let player_info = PlayerInfo {
            id: player_id,
            name: player_name.clone(),
            bike_model,
            bike_skin,
            rider_model,
            rider_skin,
            team: None,
            ping: 0,
            is_admin: false,
            is_spectator: false,
        };

        // Register player with address
        self.player_manager.add_player(player_id, player_info.clone(), addr).await;

        // Send welcome
        let welcome = ServerMessage::Welcome {
            protocol_version: PROTOCOL_VERSION,
            player_id,
            server_config: self.config.clone(),
            current_session_state: self.session_manager.current_state().await,
            players: self.player_manager.get_all_players().await,
        };

        self.send_to_addr(addr, &welcome).await?;

        // Notify other players
        self.broadcast_except(player_id, &ServerMessage::PlayerJoined { player: player_info }).await?;

        info!("Player {} ({}) connected from {}", player_name, player_id, addr);
        Ok(())
    }

    async fn handle_join_request(&self, addr: SocketAddr, track_checksum: String) -> Result<()> {
        let player_id = self.player_manager.get_player_id_by_addr(addr).await;
        if player_id.is_none() {
            return Ok(());
        }
        let player_id = player_id.unwrap();

        // Verify track checksum
        if track_checksum != self.config.track.checksum {
            // Send track data
            self.track_manager.send_track_to_player(player_id, &self.config.track, self).await?;
        }

        // Add to session
        self.session_manager.add_player(player_id).await;

        Ok(())
    }

    async fn handle_input(&self, addr: SocketAddr, sequence: u32, throttle: f32, brake: f32, steering: f32, clutch: f32, gear_up: bool, gear_down: bool, lean_left: bool, lean_right: bool, timestamp: u64) -> Result<()> {
        let player_id = self.player_manager.get_player_id_by_addr(addr).await;
        if player_id.is_none() {
            return Ok(());
        }
        let player_id = player_id.unwrap();

        // Forward to physics sync for server-side simulation
        self.physics_sync.process_input(player_id, sequence, throttle, brake, steering, clutch, gear_up, gear_down, lean_left, lean_right, timestamp).await;

        Ok(())
    }

    async fn handle_bike_state_update(&self, addr: SocketAddr, state: BikeState) -> Result<()> {
        let player_id = self.player_manager.get_player_id_by_addr(addr).await;
        if player_id.is_none() {
            return Ok(());
        }
        let player_id = player_id.unwrap();

        // Verify this is the player's bike
        if state.player_id != player_id {
            warn!("Player {} tried to update bike state for {}", player_id, state.player_id);
            return Ok(());
        }

        // Update physics sync with client state (for reconciliation)
        self.physics_sync.update_client_state(player_id, state).await;

        Ok(())
    }

    async fn handle_rider_state_update(&self, addr: SocketAddr, state: RiderState) -> Result<()> {
        let player_id = self.player_manager.get_player_id_by_addr(addr).await;
        if player_id.is_none() {
            return Ok(());
        }
        let player_id = player_id.unwrap();

        if state.player_id != player_id {
            return Ok(());
        }

        // Broadcast to other players
        self.broadcast_except(player_id, &ServerMessage::RiderStateUpdate { states: vec![state] }).await?;

        Ok(())
    }

    async fn handle_chat(&self, addr: SocketAddr, chat: ChatMessage) -> Result<()> {
        let player_id = self.player_manager.get_player_id_by_addr(addr).await;
        if player_id.is_none() {
            return Ok(());
        }
        let player_id = player_id.unwrap();

        // Verify player_id matches
        if chat.player_id != player_id {
            return Ok(());
        }

        // Get player name
        let player_name = self.player_manager.get_player_name(player_id).await.unwrap_or_default();

        let broadcast_chat = ChatMessage {
            player_id,
            player_name,
            message: chat.message,
            timestamp: chat.timestamp,
            is_server: false,
        };

        self.broadcast(&ServerMessage::Chat(broadcast_chat)).await?;
        Ok(())
    }

    async fn handle_voice(&self, addr: SocketAddr, voice: VoicePacket) -> Result<()> {
        let player_id = self.player_manager.get_player_id_by_addr(addr).await;
        if player_id.is_none() || player_id.unwrap() != voice.player_id {
            return Ok(());
        }

        // Broadcast voice to nearby players (with distance culling)
        self.broadcast_except(voice.player_id, &ServerMessage::Voice(voice)).await?;
        Ok(())
    }

    async fn handle_track_request(&self, addr: SocketAddr, track_name: String) -> Result<()> {
        let player_id = self.player_manager.get_player_id_by_addr(addr).await;
        if player_id.is_none() {
            return Ok(());
        }
        let player_id = player_id.unwrap();

        self.track_manager.send_track_to_player(player_id, &self.config.track, self).await?;
        Ok(())
    }

    async fn handle_track_chunk(&self, addr: SocketAddr, chunk_index: u32, total_chunks: u32, data: Vec<u8>) -> Result<()> {
        // Track upload from client (for custom tracks)
        let player_id = self.player_manager.get_player_id_by_addr(addr).await;
        if player_id.is_none() {
            return Ok(());
        }

        self.track_manager.receive_track_chunk(player_id.unwrap(), chunk_index, total_chunks, data).await?;
        Ok(())
    }

    async fn handle_ping(&self, addr: SocketAddr, sequence: u32, timestamp: u64) -> Result<()> {
        let player_id = self.player_manager.get_player_id_by_addr(addr).await;
        if let Some(player_id) = player_id {
            self.player_manager.update_ping(player_id, timestamp).await;
        }

        self.send_to_addr(addr, &ServerMessage::Pong {
            sequence,
            server_timestamp: current_timestamp_ms(),
        }).await?;

        Ok(())
    }

    async fn handle_ready(&self, addr: SocketAddr, ready: bool) -> Result<()> {
        let player_id = self.player_manager.get_player_id_by_addr(addr).await;
        if player_id.is_none() {
            return Ok(());
        }
        let player_id = player_id.unwrap();

        self.session_manager.set_player_ready(player_id, ready).await;
        Ok(())
    }

    async fn handle_player_list_request(&self, addr: SocketAddr) -> Result<()> {
        let players = self.player_manager.get_all_players().await;
        self.send_to_addr(addr, &ServerMessage::PlayerList { players }).await?;
        Ok(())
    }

    async fn handle_admin_command(&self, addr: SocketAddr, command: String, args: Vec<String>) -> Result<()> {
        let player_id = self.player_manager.get_player_id_by_addr(addr).await;
        if player_id.is_none() {
            return Ok(());
        }
        let player_id = player_id.unwrap();

        if !self.player_manager.is_admin(player_id).await {
            self.send_to_addr(addr, &ServerMessage::AdminResponse {
                success: false,
                message: "Permission denied".to_string(),
            }).await?;
            return Ok(());
        }

        let result = self.admin_manager.execute_command(&command, &args, player_id, self).await;
        self.send_to_addr(addr, &ServerMessage::AdminResponse {
            success: result.is_ok(),
            message: result.unwrap_or_else(|e| e.to_string()),
        }).await?;

        Ok(())
    }

    async fn handle_disconnect(&self, addr: SocketAddr, reason: String) -> Result<()> {
        let player_id = self.player_manager.get_player_id_by_addr(addr).await;
        if let Some(player_id) = player_id {
            self.remove_player(player_id, reason).await;
        }
        Ok(())
    }

    async fn remove_player(&self, player_id: PlayerId, reason: String) {
        let player_name = self.player_manager.get_player_name(player_id).await.unwrap_or_default();
        self.player_manager.remove_player(player_id).await;
        self.session_manager.remove_player(player_id).await;
        self.physics_sync.remove_player(player_id).await;

        self.broadcast(&ServerMessage::PlayerLeft { player_id, reason }).await;

        info!("Player {} ({}) disconnected: {}", player_name, player_id, reason);
    }

    async fn run_physics_loop(&self) {
        let tick_interval = Duration::from_millis(1000 / self.config.tick_rate as u64);
        let mut interval = interval(tick_interval);
        let mut last_tick = Instant::now();

        loop {
            interval.tick().await;

            let now = Instant::now();
            let delta = now.duration_since(last_tick).as_secs_f32();
            last_tick = now;

            // Step physics simulation
            let states = self.physics_sync.step(delta).await;

            // Broadcast bike states to all players
            if !states.is_empty() {
                self.broadcast(&ServerMessage::BikeStateUpdate { states }).await;
            }
        }
    }

    fn next_sequence(&self) -> u32 {
        let mut seq = self.sequence_counter.lock();
        *seq = seq.wrapping_add(1);
        *seq
    }

    async fn send_to_addr(&self, addr: SocketAddr, msg: &ServerMessage) -> Result<()> {
        let payload = serialize_protocol_message(&Message::Server(msg.clone()))?;
        let header = PacketHeader::new(self.next_sequence(), payload.len() as u32, PacketFlags::RELIABLE | PacketFlags::ORDERED);
        let mut packet = Vec::with_capacity(32 + payload.len());
        packet.extend_from_slice(&serialize_message(&header)?);
        packet.extend_from_slice(&payload);

        self.socket.send_to(&packet, addr).await?;
        Ok(())
    }

    async fn broadcast(&self, msg: &ServerMessage) -> Result<()> {
        let payload = serialize_protocol_message(&Message::Server(msg.clone()))?;
        let header = PacketHeader::new(self.next_sequence(), payload.len() as u32, PacketFlags::NONE);
        let mut packet = Vec::with_capacity(32 + payload.len());
        packet.extend_from_slice(&serialize_message(&header)?);
        packet.extend_from_slice(&payload);

        let players = self.player_manager.get_all_addresses().await;
        for addr in players {
            let _ = self.socket.send_to(&packet, addr).await;
        }
        Ok(())
    }

    async fn broadcast_except(&self, except: PlayerId, msg: &ServerMessage) -> Result<()> {
        let payload = serialize_protocol_message(&Message::Server(msg.clone()))?;
        let header = PacketHeader::new(self.next_sequence(), payload.len() as u32, PacketFlags::NONE);
        let mut packet = Vec::with_capacity(32 + payload.len());
        packet.extend_from_slice(&serialize_message(&header)?);
        packet.extend_from_slice(&payload);

        let players = self.player_manager.get_all_addresses_except(except).await;
        for addr in players {
            let _ = self.socket.send_to(&packet, addr).await;
        }
        Ok(())
    }
}

fn current_timestamp_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}