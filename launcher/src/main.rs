//! MX Bikes Multiplayer Launcher
//!
//! GUI application for discovering servers, managing profiles, and launching the game.

use mxbikes_shared::{
    protocol::*,
    types::*,
    serialization::*,
};
use std::{
    collections::HashMap,
    net::SocketAddr,
    path::PathBuf,
    sync::Arc,
    time::Duration,
};
use tokio::{
    net::UdpSocket,
    sync::{mpsc, RwLock},
    time::interval,
};
use tracing::{info, warn, error, debug};
use anyhow::Result;
use clap::Parser;
use eframe::egui;
use egui::{Color32, RichText, Vec2, Window, CentralPanel, SidePanel, TopBottomPanel, ScrollArea, ComboBox, TextEdit, Button, Label, Hyperlink, Separator};

mod ui;
mod client;
mod master_server;
mod game_launcher;
mod settings;

use ui::LauncherApp;
use client::GameClient;
use master_server::MasterServerClient;
use settings::LauncherSettings;

#[derive(Parser, Debug)]
#[command(name = "mxbikes-launcher", version, about = "MX Bikes Multiplayer Launcher")]
struct Args {
    /// Launch game directly with server address
    #[arg(long)]
    connect: Option<String>,

    /// Player name
    #[arg(long)]
    name: Option<String>,

    /// Skip GUI and run headless
    #[arg(long)]
    headless: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();

    // Initialize logging
    tracing_subscriber::fmt()
        .with_env_filter("info")
        .with_target(false)
        .init();

    info!("Starting MX Bikes Multiplayer Launcher v{}", env!("CARGO_PKG_VERSION"));

    // Load settings
    let settings = LauncherSettings::load().await?;

    if args.headless || args.connect.is_some() {
        // Headless mode - connect directly
        run_headless(args, settings).await
    } else {
        // GUI mode
        run_gui(settings).await
    }
}

async fn run_headless(args: Args, settings: LauncherSettings) -> Result<()> {
    let connect_addr = args.connect.unwrap_or_else(|| {
        eprintln!("No server address provided. Use --connect <address:port>");
        std::process::exit(1);
    });

    let player_name = args.name.unwrap_or_else(|| {
        format!("Player_{}", uuid::Uuid::new_v4().simple())
    });

    let addr: SocketAddr = connect_addr.parse()?;
    let mut client = GameClient::new(player_name, settings.clone()).await?;
    client.connect(addr).await?;

    // Run until disconnected
    client.run().await?;

    Ok(())
}

async fn run_gui(settings: LauncherSettings) -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1024.0, 720.0])
            .with_min_inner_size([800.0, 600.0])
            .with_icon(load_icon()),
        ..Default::default()
    };

    eframe::run_native(
        "MX Bikes Multiplayer",
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            Box::new(LauncherApp::new(cc, settings))
        }),
    ).map_err(|e| anyhow::anyhow!("GUI error: {}", e))
}

fn load_icon() -> egui::IconData {
    // Create a simple icon programmatically
    let size = 32;
    let mut pixels = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let idx = (y * size + x) * 4;
            let dx = x as f32 - size as f32 / 2.0;
            let dy = y as f32 - size as f32 / 2.0;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < size as f32 / 2.0 - 2.0 {
                pixels[idx] = 0xE0;     // R
                pixels[idx + 1] = 0x40; // G
                pixels[idx + 2] = 0x20; // B
                pixels[idx + 3] = 0xFF; // A
            }
        }
    }
    egui::IconData { rgba: pixels, width: size as u32, height: size as u32 }
}