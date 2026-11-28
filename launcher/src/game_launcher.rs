//! Game launcher - launches MX Bikes with the multiplayer plugin injected

use std::{
    path::PathBuf,
    process::{Command, Stdio},
    sync::Arc,
};
use anyhow::Result;
use tokio::process::Command as AsyncCommand;
use tracing::{info, warn, error};

use crate::settings::LauncherSettings;

/// Launches MX Bikes with the multiplayer plugin
pub struct GameLauncher {
    settings: LauncherSettings,
    plugin_path: PathBuf,
    ipc_path: PathBuf,
}

impl GameLauncher {
    pub fn new(settings: LauncherSettings, plugin_path: PathBuf) -> Self {
        let ipc_path = dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("mxbikes-multiplayer")
            .join("ipc");

        Self {
            settings,
            plugin_path,
            ipc_path,
        }
    }

    pub async fn launch(&self, server_addr: Option<String>, player_name: String) -> Result<()> {
        let mx_bikes_exe = self.settings.get_mx_bikes_executable()
            .ok_or_else(|| anyhow::anyhow!("MX Bikes path not configured"))?;

        if !mx_bikes_exe.exists() {
            return Err(anyhow::anyhow!("MX Bikes executable not found at {:?}", mx_bikes_exe));
        }

        // Ensure plugin exists
        if !self.plugin_path.exists() {
            return Err(anyhow::anyhow!("Plugin not found at {:?}", self.plugin_path));
        }

        // Create IPC directory
        tokio::fs::create_dir_all(&self.ipc_path).await?;

        // Build command line arguments
        let mut args = vec![];

        // Add plugin loading argument (MX Bikes specific)
        // This depends on how MX Bikes loads plugins
        args.push(format!("-plugin={}", self.plugin_path.display()));

        // Add server connection argument if provided
        if let Some(addr) = server_addr {
            args.push(format!("-connect={}", addr));
        }

        // Add player name
        args.push(format!("-player={}", player_name));

        // Add IPC path
        args.push(format!("-ipc={}", self.ipc_path.display()));

        info!("Launching MX Bikes: {:?} {:?}", mx_bikes_exe, args);

        // Launch the game
        let mut cmd = AsyncCommand::new(&mx_bikes_exe);
        cmd.args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .current_dir(mx_bikes_exe.parent().unwrap());

        let mut child = cmd.spawn()?;

        // Wait for game to start and establish IPC connection
        tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;

        // Monitor game process
        let _ = child.wait().await?;

        info!("MX Bikes process exited");
        Ok(())
    }

    pub async fn launch_with_launcher(&self, server_addr: Option<String>, player_name: String) -> Result<()> {
        // Alternative: launch through a small injector that loads the plugin
        // This is more like how BeamMP works - external launcher injects into running game

        let mx_bikes_exe = self.settings.get_mx_bikes_executable()
            .ok_or_else(|| anyhow::anyhow!("MX Bikes path not configured"))?;

        // Start MX Bikes normally first
        let mut cmd = AsyncCommand::new(&mx_bikes_exe);
        cmd.stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .current_dir(mx_bikes_exe.parent().unwrap());

        let mut child = cmd.spawn()?;

        info!("MX Bikes started, waiting for plugin injection...");

        // Wait a bit for game to initialize
        tokio::time::sleep(tokio::time::Duration::from_secs(3)).await;

        // Inject plugin (platform-specific)
        #[cfg(windows)]
        {
            self.inject_plugin_windows(child.id().unwrap()).await?;
        }
        #[cfg(not(windows))]
        {
            self.inject_plugin_linux(child.id().unwrap()).await?;
        }

        // Set up IPC connection
        self.setup_ipc(&player_name, &server_addr).await?;

        let _ = child.wait().await?;
        Ok(())
    }

    #[cfg(windows)]
    async fn inject_plugin_windows(&self, pid: u32) -> Result<()> {
        // Windows DLL injection
        // This would use CreateRemoteThread + LoadLibrary
        // For now, we'll use a simpler approach: modify the game's plugin loading

        // Option 1: Copy plugin to MX Bikes plugins directory
        let plugins_dir = self.settings.get_mx_bikes_plugins_dir()
            .ok_or_else(|| anyhow::anyhow!("Could not find MX Bikes plugins directory"))?;

        let target_plugin = plugins_dir.join("mxbikes_mp.dlo");
        tokio::fs::copy(&self.plugin_path, &target_plugin).await?;

        info!("Plugin copied to {:?}", target_plugin);

        // Option 2: Use a loader that injects at startup
        // This requires a separate injector executable

        Ok(())
    }

    #[cfg(not(windows))]
    async fn inject_plugin_linux(&self, pid: u32) -> Result<()> {
        // Linux shared library injection using LD_PRELOAD or ptrace
        // Similar to Windows but with different APIs
        Ok(())
    }

    async fn setup_ipc(&self, player_name: &str, server_addr: &Option<String>) -> Result<()> {
        // Create named pipe / Unix socket for communication with game plugin
        let pipe_name = format!("mxbikes_mp_{}", player_name);
        let pipe_path = self.ipc_path.join(&pipe_name);

        info!("Setting up IPC at {:?}", pipe_path);

        // Write connection info for plugin to read
        let connection_info = serde_json::json!({
            "player_name": player_name,
            "server_addr": server_addr,
            "pipe_path": pipe_path.to_string_lossy(),
        });

        tokio::fs::write(pipe_path.with_extension("json"), serde_json::to_string_pretty(&connection_info)?).await?;

        Ok(())
    }

    pub fn get_plugin_path(&self) -> &PathBuf {
        &self.plugin_path
    }

    pub fn get_ipc_path(&self) -> &PathBuf {
        &self.ipc_path
    }
}