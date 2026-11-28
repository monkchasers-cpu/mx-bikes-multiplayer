//! Player management

use mxbikes_shared::types::*;
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::RwLock;
use tracing::{debug, warn};
use parking_lot::Mutex;
use dashmap::DashMap;

/// Player manager handles player connections and state
pub struct PlayerManager {
    max_players: u32,
    players: DashMap<PlayerId, PlayerEntry>,
    addr_to_player: DashMap<SocketAddr, PlayerId>,
    admin_ids: Mutex<Vec<PlayerId>>,
}

#[derive(Debug, Clone)]
struct PlayerEntry {
    info: PlayerInfo,
    addr: SocketAddr,
    connected_at: Instant,
    last_packet: Mutex<Instant>,
    ping: Mutex<u32>,
    packets_received: Mutex<u64>,
    packets_sent: Mutex<u64>,
    bytes_received: Mutex<u64>,
    bytes_sent: Mutex<u64>,
}

impl PlayerManager {
    pub fn new(max_players: u32) -> Self {
        Self {
            max_players,
            players: DashMap::new(),
            addr_to_player: DashMap::new(),
            admin_ids: Mutex::new(Vec::new()),
        }
    }

    pub async fn add_player(&self, player_id: PlayerId, info: PlayerInfo, addr: SocketAddr) {
        let entry = PlayerEntry {
            info,
            addr,
            connected_at: Instant::now(),
            last_packet: Mutex::new(Instant::now()),
            ping: Mutex::new(0),
            packets_received: Mutex::new(0),
            packets_sent: Mutex::new(0),
            bytes_received: Mutex::new(0),
            bytes_sent: Mutex::new(0),
        };
        self.players.insert(player_id, entry);
        self.addr_to_player.insert(addr, player_id);
        debug!("Player {} added at {}", player_id, addr);
    }

    pub async fn remove_player(&self, player_id: PlayerId) {
        if let Some((_, entry)) = self.players.remove(&player_id) {
            self.addr_to_player.remove(&entry.addr);
            self.admin_ids.lock().retain(|&id| id != player_id);
            debug!("Player {} removed", player_id);
        }
    }

    pub fn count(&self) -> usize {
        self.players.len()
    }

    pub async fn get_player_id_by_addr(&self, addr: SocketAddr) -> Option<PlayerId> {
        self.addr_to_player.get(&addr).map(|v| *v)
    }

    pub async fn get_player_info(&self, player_id: PlayerId) -> Option<PlayerInfo> {
        self.players.get(&player_id).map(|e| e.info.clone())
    }

    pub async fn get_player_name(&self, player_id: PlayerId) -> Option<String> {
        self.players.get(&player_id).map(|e| e.info.name.clone())
    }

    pub async fn get_all_players(&self) -> Vec<PlayerInfo> {
        self.players.iter().map(|e| e.info.clone()).collect()
    }

    pub async fn get_all_addresses(&self) -> Vec<SocketAddr> {
        self.players.iter().map(|e| e.addr).collect()
    }

    pub async fn get_all_addresses_except(&self, except: PlayerId) -> Vec<SocketAddr> {
        self.players.iter()
            .filter(|e| e.key() != &except)
            .map(|e| e.addr)
            .collect()
    }

    pub async fn update_ping(&self, player_id: PlayerId, timestamp: u64) {
        if let Some(mut entry) = self.players.get_mut(&player_id) {
            let now = Instant::now();
            *entry.last_packet.lock() = now;

            // Calculate ping (simplified - in reality you'd use the ping/pong exchange)
            let ping_ms = now.duration_since(entry.connected_at).as_millis() as u32;
            *entry.ping.lock() = ping_ms.min(999);
            entry.info.ping = *entry.ping.lock();
        }
    }

    pub async fn record_packet_received(&self, player_id: PlayerId, bytes: usize) {
        if let Some(mut entry) = self.players.get_mut(&player_id) {
            *entry.last_packet.lock() = Instant::now();
            *entry.packets_received.lock() += 1;
            *entry.bytes_received.lock() += bytes as u64;
        }
    }

    pub async fn record_packet_sent(&self, player_id: PlayerId, bytes: usize) {
        if let Some(mut entry) = self.players.get_mut(&player_id) {
            *entry.packets_sent.lock() += 1;
            *entry.bytes_sent.lock() += bytes as u64;
        }
    }

    pub async fn is_admin(&self, player_id: PlayerId) -> bool {
        self.admin_ids.lock().contains(&player_id)
    }

    pub async fn set_admin(&self, player_id: PlayerId, admin: bool) {
        let mut admins = self.admin_ids.lock();
        if admin && !admins.contains(&player_id) {
            admins.push(player_id);
            if let Some(mut entry) = self.players.get_mut(&player_id) {
                entry.info.is_admin = true;
            }
        } else if !admin {
            admins.retain(|&id| id != player_id);
            if let Some(mut entry) = self.players.get_mut(&player_id) {
                entry.info.is_admin = false;
            }
        }
    }

    pub async fn update_player_info(&self, player_id: PlayerId, info: PlayerInfo) {
        if let Some(mut entry) = self.players.get_mut(&player_id) {
            entry.info = info;
        }
    }

    pub async fn get_player_stats(&self, player_id: PlayerId) -> Option<PlayerStats> {
        self.players.get(&player_id).map(|e| PlayerStats {
            player_id,
            name: e.info.name.clone(),
            connected_duration: e.connected_at.elapsed(),
            last_packet_ago: e.last_packet.lock().elapsed(),
            ping: *e.ping.lock(),
            packets_received: *e.packets_received.lock(),
            packets_sent: *entry.packets_sent.lock(),
            bytes_received: *e.bytes_received.lock(),
            bytes_sent: *e.bytes_sent.lock(),
        })
    }

    pub async fn run_cleanup_loop(&self) {
        let mut interval = tokio::time::interval(Duration::from_secs(10));
        loop {
            interval.tick().await;
            self.cleanup_stale_players().await;
        }
    }

    async fn cleanup_stale_players(&self) {
        let now = Instant::now();
        let timeout = Duration::from_secs(30);

        let stale: Vec<PlayerId> = self.players.iter()
            .filter(|e| now.duration_since(*e.last_packet.lock()) > timeout)
            .map(|e| *e.key())
            .collect();

        for player_id in stale {
            warn!("Removing stale player {}", player_id);
            self.remove_player(player_id).await;
        }
    }
}

#[derive(Debug, Clone)]
pub struct PlayerStats {
    pub player_id: PlayerId,
    pub name: String,
    pub connected_duration: Duration,
    pub last_packet_ago: Duration,
    pub ping: u32,
    pub packets_received: u64,
    pub packets_sent: u64,
    pub bytes_received: u64,
    pub bytes_sent: u64,
}