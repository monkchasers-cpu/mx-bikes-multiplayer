//! Track management and distribution

use mxbikes_shared::types::*;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::Arc,
};
use tokio::{
    fs,
    sync::RwLock,
};
use tracing::{info, warn, error};
use anyhow::Result;
use sha2::{Sha256, Digest};

/// Track manager handles track loading and distribution
pub struct TrackManager {
    track_cache: RwLock<HashMap<String, TrackData>>,
    track_dir: PathBuf,
    pending_uploads: RwLock<HashMap<PlayerId, TrackUpload>>,
}

#[derive(Debug, Clone)]
struct TrackData {
    info: TrackInfo,
    chunks: Vec<Vec<u8>>,
    total_size: u64,
}

#[derive(Debug)]
struct TrackUpload {
    track_name: String,
    chunks: Vec<Option<Vec<u8>>>,
    total_chunks: u32,
    received_chunks: u32,
    start_time: std::time::Instant,
}

impl TrackManager {
    pub fn new() -> Self {
        // Track directory relative to executable or config
        let track_dir = dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("mxbikes-multiplayer")
            .join("tracks");

        Self {
            track_cache: RwLock::new(HashMap::new()),
            track_dir,
            pending_uploads: RwLock::new(HashMap::new()),
        }
    }

    pub async fn load_track(&self, track_name: &str) -> Result<TrackInfo> {
        let cache = self.track_cache.read().await;
        if let Some(track) = cache.get(track_name) {
            return Ok(track.info.clone());
        }
        drop(cache);

        // Try to load from disk
        let track_path = self.track_dir.join(track_name);
        if track_path.exists() {
            let info = self.scan_track_directory(&track_path).await?;
            self.cache_track(info.clone()).await?;
            return Ok(info);
        }

        // Return default track info
        Ok(TrackInfo {
            name: track_name.to_string(),
            author: "Unknown".to_string(),
            version: "1.0".to_string(),
            checksum: String::new(),
            max_players: 32,
        })
    }

    async fn scan_track_directory(&self, path: &PathBuf) -> Result<TrackInfo> {
        let mut hasher = Sha256::new();
        let mut total_size = 0u64;

        // Hash all files in track directory
        let mut entries = fs::read_dir(path).await?;
        while let Some(entry) = entries.next_entry().await? {
            let file_path = entry.path();
            if file_path.is_file() {
                let data = fs::read(&file_path).await?;
                hasher.update(&data);
                total_size += data.len() as u64;
            }
        }

        let checksum = format!("{:x}", hasher.finalize());

        Ok(TrackInfo {
            name: path.file_name().unwrap().to_string_lossy().to_string(),
            author: "Local".to_string(),
            version: "1.0".to_string(),
            checksum,
            max_players: 32,
        })
    }

    async fn cache_track(&self, info: TrackInfo) -> Result<()> {
        // Read all track files and chunk them
        let track_path = self.track_dir.join(&info.name);
        let mut chunks = Vec::new();
        let mut total_size = 0u64;

        let mut entries = fs::read_dir(&track_path).await?;
        while let Some(entry) = entries.next_entry().await? {
            let file_path = entry.path();
            if file_path.is_file() {
                let data = fs::read(&file_path).await?;
                total_size += data.len() as u64;

                // Chunk into 1MB pieces
                const CHUNK_SIZE: usize = 1024 * 1024;
                for chunk in data.chunks(CHUNK_SIZE) {
                    chunks.push(chunk.to_vec());
                }
            }
        }

        let track_data = TrackData { info, chunks, total_size };
        self.track_cache.write().await.insert(track_data.info.name.clone(), track_data);
        Ok(())
    }

    pub async fn send_track_to_player(&self, player_id: PlayerId, track_info: &TrackInfo, server: &crate::server::GameServer) -> Result<()> {
        let cache = self.track_cache.read().await;
        let track_data = cache.get(&track_info.name);

        if let Some(track_data) = track_data {
            let total_chunks = track_data.chunks.len() as u32;

            for (index, chunk) in track_data.chunks.iter().enumerate() {
                let msg = ServerMessage::TrackChunk {
                    chunk_index: index as u32,
                    total_chunks,
                    data: chunk.clone(),
                    checksum: track_data.info.checksum.clone(),
                };
                // Send via server's send_to_addr (need player addr)
                // This would be called from server with player address
            }

            // Send completion
            let complete_msg = ServerMessage::TrackComplete {
                checksum: track_data.info.checksum.clone(),
            };
            // server.send_to_addr(addr, &complete_msg).await?;
        }

        Ok(())
    }

    pub async fn receive_track_chunk(&self, player_id: PlayerId, chunk_index: u32, total_chunks: u32, data: Vec<u8>) -> Result<()> {
        let mut uploads = self.pending_uploads.write().await;

        let upload = uploads.entry(player_id).or_insert_with(|| TrackUpload {
            track_name: String::new(),
            chunks: vec![None; total_chunks as usize],
            total_chunks,
            received_chunks: 0,
            start_time: std::time::Instant::now(),
        });

        if (chunk_index as usize) < upload.chunks.len() {
            upload.chunks[chunk_index as usize] = Some(data);
            upload.received_chunks += 1;

            if upload.received_chunks == total_chunks {
                // All chunks received, assemble track
                self.assemble_track(player_id, upload).await?;
                uploads.remove(&player_id);
            }
        }

        Ok(())
    }

    async fn assemble_track(&self, player_id: PlayerId, upload: &TrackUpload) -> Result<()> {
        let track_dir = self.track_dir.join(&upload.track_name);
        fs::create_dir_all(&track_dir).await?;

        for (index, chunk_opt) in upload.chunks.iter().enumerate() {
            if let Some(chunk) = chunk_opt {
                let chunk_path = track_dir.join(format!("chunk_{:04}.dat", index));
                fs::write(chunk_path, chunk).await?;
            }
        }

        info!("Track {} uploaded by player {}", upload.track_name, player_id);
        Ok(())
    }

    pub async fn get_available_tracks(&self) -> Vec<TrackInfo> {
        let cache = self.track_cache.read().await;
        cache.values().map(|t| t.info.clone()).collect()
    }
}

impl Default for TrackManager {
    fn default() -> Self {
        Self::new()
    }
}