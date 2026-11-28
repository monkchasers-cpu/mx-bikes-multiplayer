//! Network protocol messages for MX Bikes Multiplayer

use serde::{Deserialize, Serialize};
use crate::types::*;

/// Protocol version - increment on breaking changes
pub const PROTOCOL_VERSION: u32 = 1;

/// Magic bytes for packet identification
pub const MAGIC_BYTES: [u8; 4] = *b"MXBM";

/// Maximum packet size (MTU safe)
pub const MAX_PACKET_SIZE: usize = 1400;

/// Client -> Server messages
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum ClientMessage {
    /// Initial handshake
    Hello {
        protocol_version: u32,
        player_name: String,
        password: Option<String>,
        bike_model: String,
        bike_skin: String,
        rider_model: String,
        rider_skin: String,
    },
    /// Request to join the session
    JoinRequest {
        track_checksum: String,
    },
    /// Player input state (sent every tick)
    Input {
        sequence: u32,
        throttle: f32,
        brake: f32,
        steering: f32,
        clutch: f32,
        gear_up: bool,
        gear_down: bool,
        lean_left: bool,
        lean_right: bool,
        timestamp: u64,
    },
    /// Full bike state (for reconciliation)
    BikeStateUpdate(BikeState),
    /// Full rider state
    RiderStateUpdate(RiderState),
    /// Chat message
    Chat(ChatMessage),
    /// Voice packet
    Voice(VoicePacket),
    /// Request track download
    RequestTrack {
        track_name: String,
    },
    /// Track chunk received
    TrackChunk {
        chunk_index: u32,
        total_chunks: u32,
        data: Vec<u8>,
    },
    /// Ping for latency measurement
    Ping {
        sequence: u32,
        timestamp: u64,
    },
    /// Player ready state
    Ready {
        ready: bool,
    },
    /// Request player list
    RequestPlayerList,
    /// Admin command
    AdminCommand {
        command: String,
        args: Vec<String>,
    },
    /// Disconnect gracefully
    Disconnect {
        reason: String,
    },
}

/// Server -> Client messages
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum ServerMessage {
    /// Handshake response
    Welcome {
        protocol_version: u32,
        player_id: PlayerId,
        server_config: ServerConfig,
        current_session_state: SessionState,
        players: Vec<PlayerInfo>,
    },
    /// Handshake rejected
    Rejected {
        reason: String,
    },
    /// Session state changed
    SessionStateChange {
        state: SessionState,
        countdown: Option<u32>, // seconds until race start
    },
    /// Player joined
    PlayerJoined {
        player: PlayerInfo,
    },
    /// Player left
    PlayerLeft {
        player_id: PlayerId,
        reason: String,
    },
    /// Player info updated
    PlayerUpdated {
        player: PlayerInfo,
    },
    /// Full player list
    PlayerList {
        players: Vec<PlayerInfo>,
    },
    /// Bike state update (broadcast)
    BikeStateUpdate {
        states: Vec<BikeState>,
    },
    /// Rider state update (broadcast)
    RiderStateUpdate {
        states: Vec<RiderState>,
    },
    /// Chat message broadcast
    Chat(ChatMessage),
    /// Voice packet broadcast
    Voice(VoicePacket),
    /// Track data chunk
    TrackChunk {
        chunk_index: u32,
        total_chunks: u32,
        data: Vec<u8>,
        checksum: String,
    },
    /// Track download complete
    TrackComplete {
        checksum: String,
    },
    /// Ping response
    Pong {
        sequence: u32,
        server_timestamp: u64,
    },
    /// Lap time recorded
    LapTime(LapTime),
    /// Race results
    RaceResults {
        results: Vec<RaceResult>,
    },
    /// Admin command response
    AdminResponse {
        success: bool,
        message: String,
    },
    /// Server shutdown warning
    ShutdownWarning {
        seconds: u32,
        reason: String,
    },
    /// Error message
    Error {
        code: u32,
        message: String,
    },
}

/// Race result for final standings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RaceResult {
    pub player_id: PlayerId,
    pub player_name: String,
    pub position: u32,
    pub total_time: u32,
    pub best_lap: u32,
    pub laps_completed: u32,
    pub points: u32,
}

/// Combined message enum for bidirectional communication
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Message {
    Client(ClientMessage),
    Server(ServerMessage),
}

/// Packet header for raw UDP/TCP packets
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PacketHeader {
    pub magic: [u8; 4],
    pub protocol_version: u32,
    pub sequence: u32,
    pub timestamp: u64,
    pub payload_size: u32,
    pub flags: PacketFlags,
}

bitflags::bitflags! {
    #[derive(Debug, Clone, Copy, Serialize, Deserialize)]
    pub struct PacketFlags: u16 {
        const NONE = 0;
        const RELIABLE = 1 << 0;      // Requires ACK
        const ORDERED = 1 << 1;       // Must be delivered in order
        const FRAGMENTED = 1 << 2;    // Part of a fragmented message
        const COMPRESSED = 1 << 3;    // Payload is compressed
        const ENCRYPTED = 1 << 4;     // Payload is encrypted
        const HEARTBEAT = 1 << 5;     // Keep-alive packet
        const CONTROL = 1 << 6;       // Control packet (not game data)
    }
}

impl PacketHeader {
    pub fn new(sequence: u32, payload_size: u32, flags: PacketFlags) -> Self {
        Self {
            magic: MAGIC_BYTES,
            protocol_version: PROTOCOL_VERSION,
            sequence,
            timestamp: current_timestamp_ms(),
            payload_size,
            flags,
        }
    }

    pub fn validate(&self) -> bool {
        self.magic == MAGIC_BYTES && self.protocol_version == PROTOCOL_VERSION
    }
}

/// Reliable channel IDs for ordered delivery
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChannelId {
    Control = 0,      // Handshake, admin, chat
    State = 1,        // Bike/rider state (unreliable, latest only)
    Input = 2,        // Player input (unreliable, latest only)
    Track = 3,        // Track download (reliable, ordered)
    Voice = 4,        // Voice chat (unreliable)
    Events = 5,       // Lap times, race events (reliable, ordered)
}

impl ChannelId {
    pub fn is_reliable(self) -> bool {
        matches!(self, ChannelId::Control | ChannelId::Track | ChannelId::Events)
    }

    pub fn is_ordered(self) -> bool {
        matches!(self, ChannelId::Control | ChannelId::Track | ChannelId::Events)
    }
}

/// Get current timestamp in milliseconds
fn current_timestamp_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}