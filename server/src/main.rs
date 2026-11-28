//! MX Bikes Multiplayer Dedicated Server
//!
//! High-performance async server handling bike physics synchronization,
//! player management, track distribution, and race coordination.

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
use clap::Parser;
use parking_lot::Mutex;
use dashmap::DashMap;

mod server;
mod session;
mod player;
mod track;
mod physics;
mod admin;

use server::GameServer;
use session::SessionManager;

#[derive(Parser, Debug)]
#[command(name = "mxbikes-server", version, about = "MX Bikes Multiplayer Server")]
struct Args {
    /// Server configuration file
    #[arg(short, long, default_value = "server.toml")]
    config: String,

    /// Server port
    #[arg(short, long)]
    port: Option<u16>,

    /// Server name
    #[arg(long)]
    name: Option<String>,

    /// Max players
    #[arg(long)]
    max_players: Option<u32>,

    /// Track name
    #[arg(long)]
    track: Option<String>,

    /// Dedicated server mode
    #[arg(long)]
    dedicated: bool,

    /// Verbose logging
    #[arg(short, long)]
    verbose: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();

    // Initialize logging
    let filter = if args.verbose { "debug" } else { "info" };
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .init();

    info!("Starting MX Bikes Multiplayer Server v{}", env!("CARGO_PKG_VERSION"));

    // Load configuration
    let mut config = ServerConfig::default();
    if let Ok(file) = std::fs::read_to_string(&args.config) {
        config = toml::from_str(&file)?;
    }

    // Override with CLI args
    if let Some(port) = args.port { config.port = port; }
    if let Some(name) = args.name { config.name = name; }
    if let Some(max) = args.max_players { config.max_players = max; }
    if let Some(track) = args.track { config.track.name = track; }
    config.is_dedicated = args.dedicated;

    // Create and run server
    let server = GameServer::new(config).await?;
    server.run().await?;

    Ok(())
}