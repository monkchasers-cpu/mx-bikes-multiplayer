//! Admin command system

use mxbikes_shared::types::*;
use crate::server::GameServer;
use std::sync::Arc;
use tracing::{info, warn};
use anyhow::{Result, anyhow};

/// Admin command manager
pub struct AdminManager {
    // Command registry would go here
}

impl AdminManager {
    pub fn new() -> Self {
        Self {}
    }

    pub async fn execute_command(&self, command: &str, args: &[String], executor: PlayerId, server: &GameServer) -> Result<String> {
        match command.to_lowercase().as_str() {
            "kick" => self.cmd_kick(args, executor, server).await,
            "ban" => self.cmd_ban(args, executor, server).await,
            "mute" => self.cmd_mute(args, executor, server).await,
            "unmute" => self.cmd_unmute(args, executor, server).await,
            "teleport" | "tp" => self.cmd_teleport(args, executor, server).await,
            "settrack" => self.cmd_set_track(args, executor, server).await,
            "restart" => self.cmd_restart(args, executor, server).await,
            "shutdown" => self.cmd_shutdown(args, executor, server).await,
            "say" => self.cmd_say(args, executor, server).await,
            "players" | "list" => self.cmd_players(args, executor, server).await,
            "info" => self.cmd_info(args, executor, server).await,
            "help" => self.cmd_help(args, executor, server).await,
            _ => Err(anyhow!("Unknown command: {}. Type 'help' for list.", command)),
        }
    }

    async fn cmd_kick(&self, args: &[String], executor: PlayerId, server: &GameServer) -> Result<String> {
        if args.is_empty() {
            return Err(anyhow!("Usage: kick <player_name> [reason]"));
        }

        let target_name = &args[0];
        let reason = args.get(1).map(|s| s.as_str()).unwrap_or("Kicked by admin");

        let players = server.player_manager.get_all_players().await;
        let target = players.iter().find(|p| p.name.eq_ignore_ascii_case(target_name));

        if let Some(target) = target {
            if target.id == executor {
                return Err(anyhow!("You cannot kick yourself"));
            }

            server.remove_player(target.id, format!("Kicked: {}", reason)).await;
            Ok(format!("Kicked {}", target.name))
        } else {
            Err(anyhow!("Player '{}' not found", target_name))
        }
    }

    async fn cmd_ban(&self, args: &[String], executor: PlayerId, server: &GameServer) -> Result<String> {
        if args.is_empty() {
            return Err(anyhow!("Usage: ban <player_name> [duration_minutes] [reason]"));
        }

        // Ban implementation would store ban in persistent storage
        let target_name = &args[0];
        let duration = args.get(1).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
        let reason = args.get(2).map(|s| s.as_str()).unwrap_or("Banned by admin");

        let players = server.player_manager.get_all_players().await;
        let target = players.iter().find(|p| p.name.eq_ignore_ascii_case(target_name));

        if let Some(target) = target {
            if target.id == executor {
                return Err(anyhow!("You cannot ban yourself"));
            }

            server.remove_player(target.id, format!("Banned: {}", reason)).await;
            // TODO: Add to ban list with duration

            let duration_str = if duration > 0 { format!(" for {} minutes", duration) } else { " permanently".to_string() };
            Ok(format!("Banned {}{}", target.name, duration_str))
        } else {
            Err(anyhow!("Player '{}' not found", target_name))
        }
    }

    async fn cmd_mute(&self, args: &[String], executor: PlayerId, server: &GameServer) -> Result<String> {
        if args.is_empty() {
            return Err(anyhow!("Usage: mute <player_name> [duration_minutes]"));
        }

        let target_name = &args[0];
        let _duration = args.get(1).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);

        let players = server.player_manager.get_all_players().await;
        let target = players.iter().find(|p| p.name.eq_ignore_ascii_case(target_name));

        if let Some(target) = target {
            // TODO: Implement mute system
            Ok(format!("Muted {} (not fully implemented)", target.name))
        } else {
            Err(anyhow!("Player '{}' not found", target_name))
        }
    }

    async fn cmd_unmute(&self, args: &[String], executor: PlayerId, server: &GameServer) -> Result<String> {
        if args.is_empty() {
            return Err(anyhow!("Usage: unmute <player_name>"));
        }

        // TODO: Implement unmute
        Ok(format!("Unmuted {} (not fully implemented)", args[0]))
    }

    async fn cmd_teleport(&self, args: &[String], executor: PlayerId, server: &GameServer) -> Result<String> {
        if args.len() < 3 {
            return Err(anyhow!("Usage: tp <player_name> <x> <y> <z>"));
        }

        // Teleport would send a special packet to client
        Ok("Teleport command received (client-side implementation needed)".to_string())
    }

    async fn cmd_set_track(&self, args: &[String], executor: PlayerId, server: &GameServer) -> Result<String> {
        if args.is_empty() {
            return Err(anyhow!("Usage: settrack <track_name>"));
        }

        let track_name = &args[0];
        // TODO: Change track and restart session
        Ok(format!("Track change to '{}' requested (requires session restart)", track_name))
    }

    async fn cmd_restart(&self, args: &[String], executor: PlayerId, server: &GameServer) -> Result<String> {
        server.session_manager.reset_session().await;
        Ok("Session restarted".to_string())
    }

    async fn cmd_shutdown(&self, args: &[String], executor: PlayerId, server: &GameServer) -> Result<String> {
        let reason = args.join(" ").unwrap_or("Server shutdown by admin".to_string());

        // Broadcast shutdown warning
        let _ = server.broadcast(&ServerMessage::ShutdownWarning {
            seconds: 10,
            reason: reason.clone(),
        }).await;

        // TODO: Actually shutdown server
        Ok(format!("Shutdown initiated: {}", reason))
    }

    async fn cmd_say(&self, args: &[String], executor: PlayerId, server: &GameServer) -> Result<String> {
        if args.is_empty() {
            return Err(anyhow!("Usage: say <message>"));
        }

        let message = args.join(" ");
        let chat = ChatMessage {
            player_id: executor,
            player_name: "SERVER".to_string(),
            message,
            timestamp: std::time::SystemTime::now(),
            is_server: true,
        };

        server.broadcast(&ServerMessage::Chat(chat)).await?;
        Ok("Message sent".to_string())
    }

    async fn cmd_players(&self, args: &[String], executor: PlayerId, server: &GameServer) -> Result<String> {
        let players = server.player_manager.get_all_players().await;

        let mut output = String::from("Connected players:\n");
        for (i, p) in players.iter().enumerate() {
            output.push_str(&format!(
                "{}. {} (ID: {}, Ping: {}ms, Admin: {})\n",
                i + 1, p.name, p.id, p.ping, p.is_admin
            ));
        }

        Ok(output)
    }

    async fn cmd_info(&self, args: &[String], executor: PlayerId, server: &GameServer) -> Result<String> {
        let config = &server.config;
        let player_count = server.player_manager.count();
        let session_state = server.session_manager.current_state().await;

        Ok(format!(
            "Server: {}\nPlayers: {}/{}\nTrack: {}\nState: {:?}\nTick Rate: {}Hz\nPort: {}",
            config.name,
            player_count,
            config.max_players,
            config.track.name,
            session_state,
            config.tick_rate,
            config.port
        ))
    }

    async fn cmd_help(&self, args: &[String], executor: PlayerId, server: &GameServer) -> Result<String> {
        Ok(r#"Available admin commands:
  kick <player> [reason]     - Kick a player
  ban <player> [min] [reason] - Ban a player (0 = permanent)
  mute <player> [min]        - Mute a player
  unmute <player>            - Unmute a player
  tp <player> <x> <y> <z>    - Teleport player
  settrack <track>           - Change track (restarts session)
  restart                    - Restart current session
  shutdown [reason]          - Shutdown server
  say <message>              - Send server message
  players / list             - List connected players
  info                       - Show server info
  help                       - Show this help"#.to_string())
    }

    pub async fn run_command_loop(&self) {
        // Admin commands are handled via network packets
        // This could also read from stdin for local admin
        loop {
            tokio::time::sleep(tokio::time::Duration::from_secs(60)).await;
        }
    }
}

impl Default for AdminManager {
    fn default() -> Self {
        Self::new()
    }
}