//! Core game types for MX Bikes multiplayer

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use std::time::{Duration, SystemTime};

/// Unique identifier for a player session
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlayerId(pub Uuid);

impl PlayerId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for PlayerId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for PlayerId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Unique identifier for a bike instance
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BikeId(pub Uuid);

impl BikeId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

/// 3D vector for positions, velocities, etc.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0, z: 0.0 };
    pub const UP: Self = Self { x: 0.0, y: 1.0, z: 0.0 };

    pub fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn distance_to(self, other: Self) -> f32 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2) + (self.z - other.z).powi(2)).sqrt()
    }
}

impl std::ops::Add for Vec3 {
    type Output = Self;
    fn add(self, rhs: Self) -> Self::Output {
        Self { x: self.x + rhs.x, y: self.y + rhs.y, z: self.z + rhs.z }
    }
}

impl std::ops::Sub for Vec3 {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self::Output {
        Self { x: self.x - rhs.x, y: self.y - rhs.y, z: self.z - rhs.z }
    }
}

impl std::ops::Mul<f32> for Vec3 {
    type Output = Self;
    fn mul(self, rhs: f32) -> Self::Output {
        Self { x: self.x * rhs, y: self.y * rhs, z: self.z * rhs }
    }
}

/// Quaternion for rotations
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Quat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Quat {
    pub const IDENTITY: Self = Self { x: 0.0, y: 0.0, z: 0.0, w: 1.0 };

    pub fn from_euler(yaw: f32, pitch: f32, roll: f32) -> Self {
        let cy = (yaw * 0.5).cos();
        let sy = (yaw * 0.5).sin();
        let cp = (pitch * 0.5).cos();
        let sp = (pitch * 0.5).sin();
        let cr = (roll * 0.5).cos();
        let sr = (roll * 0.5).sin();

        Self {
            x: sr * cp * cy - cr * sp * sy,
            y: cr * sp * cy + sr * cp * sy,
            z: cr * cp * sy - sr * sp * cy,
            w: cr * cp * cy + sr * sp * sy,
        }
    }

    pub fn to_euler(self) -> (f32, f32, f32) {
        let sinr_cosp = 2.0 * (self.w * self.x + self.y * self.z);
        let cosr_cosp = 1.0 - 2.0 * (self.x * self.x + self.y * self.y);
        let roll = sinr_cosp.atan2(cosr_cosp);

        let sinp = 2.0 * (self.w * self.y - self.z * self.x);
        let pitch = if sinp.abs() >= 1.0 {
            std::f32::consts::FRAC_PI_2 * sinp.signum()
        } else {
            sinp.asin()
        };

        let siny_cosp = 2.0 * (self.w * self.z + self.x * self.y);
        let cosy_cosp = 1.0 - 2.0 * (self.y * self.y + self.z * self.z);
        let yaw = siny_cosp.atan2(cosy_cosp);

        (yaw, pitch, roll)
    }
}

/// Transform combining position and rotation
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    pub position: Vec3,
    pub rotation: Quat,
}

impl Transform {
    pub fn identity() -> Self {
        Self { position: Vec3::ZERO, rotation: Quat::IDENTITY }
    }
}

/// Bike physics state for network synchronization
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BikeState {
    pub bike_id: BikeId,
    pub player_id: PlayerId,
    pub transform: Transform,
    pub linear_velocity: Vec3,
    pub angular_velocity: Vec3,
    pub steering_angle: f32,
    pub throttle: f32,
    pub brake: f32,
    pub clutch: f32,
    pub gear: i32,
    pub rpm: f32,
    pub suspension_compression: [f32; 2], // front, rear
    pub wheel_speeds: [f32; 2], // front, rear
    pub lean_angle: f32,
    pub timestamp: u64, // milliseconds since session start
    pub sequence: u32,  // for packet ordering
}

impl BikeState {
    pub fn new(bike_id: BikeId, player_id: PlayerId) -> Self {
        Self {
            bike_id,
            player_id,
            transform: Transform::identity(),
            linear_velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            steering_angle: 0.0,
            throttle: 0.0,
            brake: 0.0,
            clutch: 0.0,
            gear: 1,
            rpm: 0.0,
            suspension_compression: [0.0, 0.0],
            wheel_speeds: [0.0, 0.0],
            lean_angle: 0.0,
            timestamp: 0,
            sequence: 0,
        }
    }
}

/// Rider state for network synchronization
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiderState {
    pub player_id: PlayerId,
    pub transform: Transform,
    pub head_rotation: Quat,
    pub body_lean: f32,
    pub left_foot_position: Vec3,
    pub right_foot_position: Vec3,
    pub left_hand_position: Vec3,
    pub right_hand_position: Vec3,
    pub timestamp: u64,
    pub sequence: u32,
}

impl RiderState {
    pub fn new(player_id: PlayerId) -> Self {
        Self {
            player_id,
            transform: Transform::identity(),
            head_rotation: Quat::IDENTITY,
            body_lean: 0.0,
            left_foot_position: Vec3::ZERO,
            right_foot_position: Vec3::ZERO,
            left_hand_position: Vec3::ZERO,
            right_hand_position: Vec3::ZERO,
            timestamp: 0,
            sequence: 0,
        }
    }
}

/// Track information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackInfo {
    pub name: String,
    pub author: String,
    pub version: String,
    pub checksum: String, // SHA256 of track files
    pub max_players: u32,
}

/// Server configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfig {
    pub name: String,
    pub max_players: u32,
    pub port: u16,
    pub track: TrackInfo,
    pub password: Option<String>,
    pub is_dedicated: bool,
    pub tick_rate: u32,
    pub max_ping: u32,
}

/// Player info for lobby
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerInfo {
    pub id: PlayerId,
    pub name: String,
    pub bike_model: String,
    pub bike_skin: String,
    pub rider_model: String,
    pub rider_skin: String,
    pub team: Option<String>,
    pub ping: u32,
    pub is_admin: bool,
    pub is_spectator: bool,
}

/// Session state
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionState {
    Lobby,
    Loading,
    Racing,
    Paused,
    Finished,
}

/// Lap timing data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LapTime {
    pub player_id: PlayerId,
    pub lap_number: u32,
    pub sector_times: Vec<u32>, // milliseconds
    pub total_time: u32,
    pub is_valid: bool,
    pub timestamp: SystemTime,
}

/// Chat message
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub player_id: PlayerId,
    pub player_name: String,
    pub message: String,
    pub timestamp: SystemTime,
    pub is_server: bool,
}

/// Voice chat data (for future VoIP integration)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoicePacket {
    pub player_id: PlayerId,
    pub sequence: u32,
    pub data: Vec<u8>,
    pub timestamp: u64,
}