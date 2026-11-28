//! Launcher settings and configuration

use mxbikes_shared::types::*;
use std::path::PathBuf;
use serde::{Deserialize, Serialize};
use anyhow::Result;
use dirs;
use tokio::fs;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LauncherSettings {
    pub player_name: String,
    pub mx_bikes_path: Option<PathBuf>,
    pub master_server_url: String,
    pub auto_update: bool,
    pub preferred_region: String,
    pub graphics_settings: GraphicsSettings,
    pub network_settings: NetworkSettings,
    pub audio_settings: AudioSettings,
    pub key_bindings: KeyBindings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphicsSettings {
    pub resolution_width: u32,
    pub resolution_height: u32,
    pub fullscreen: bool,
    pub vsync: bool,
    pub msaa: u32,
    pub texture_quality: u32,
    pub shadow_quality: u32,
    pub effect_quality: u32,
    pub view_distance: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkSettings {
    pub max_packet_size: u32,
    pub send_rate: u32,
    pub interpolation: f32,
    pub prediction: bool,
    pub lag_compensation: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioSettings {
    pub master_volume: f32,
    pub music_volume: f32,
    pub sfx_volume: f32,
    pub voice_volume: f32,
    pub voice_chat_enabled: bool,
    pub push_to_talk: bool,
    pub push_to_talk_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyBindings {
    pub forward: String,
    pub backward: String,
    pub left: String,
    pub right: String,
    pub brake: String,
    pub clutch: String,
    pub gear_up: String,
    pub gear_down: String,
    pub lean_left: String,
    pub lean_right: String,
    pub chat: String,
    pub voice_push_to_talk: String,
    pub screenshot: String,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            player_name: format!("Rider_{}", uuid::Uuid::new_v4().simple()),
            mx_bikes_path: None,
            master_server_url: "https://master.mxbikes-mp.com".to_string(),
            auto_update: true,
            preferred_region: "auto".to_string(),
            graphics_settings: GraphicsSettings::default(),
            network_settings: NetworkSettings::default(),
            audio_settings: AudioSettings::default(),
            key_bindings: KeyBindings::default(),
        }
    }
}

impl Default for GraphicsSettings {
    fn default() -> Self {
        Self {
            resolution_width: 1920,
            resolution_height: 1080,
            fullscreen: true,
            vsync: true,
            msaa: 4,
            texture_quality: 2,
            shadow_quality: 2,
            effect_quality: 2,
            view_distance: 1000.0,
        }
    }
}

impl Default for NetworkSettings {
    fn default() -> Self {
        Self {
            max_packet_size: 1400,
            send_rate: 60,
            interpolation: 0.1,
            prediction: true,
            lag_compensation: true,
        }
    }
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            master_volume: 0.8,
            music_volume: 0.5,
            sfx_volume: 0.8,
            voice_volume: 1.0,
            voice_chat_enabled: false,
            push_to_talk: true,
            push_to_talk_key: "V".to_string(),
        }
    }
}

impl Default for KeyBindings {
    fn default() -> Self {
        Self {
            forward: "W".to_string(),
            backward: "S".to_string(),
            left: "A".to_string(),
            right: "D".to_string(),
            brake: "Space".to_string(),
            clutch: "LShift".to_string(),
            gear_up: "E".to_string(),
            gear_down: "Q".to_string(),
            lean_left: "Z".to_string(),
            lean_right: "C".to_string(),
            chat: "Enter".to_string(),
            voice_push_to_talk: "V".to_string(),
            screenshot: "F11".to_string(),
        }
    }
}

impl LauncherSettings {
    pub async fn load() -> Result<Self> {
        let config_dir = Self::config_dir()?;
        let config_path = config_dir.join("settings.toml");

        if config_path.exists() {
            let content = fs::read_to_string(&config_path).await?;
            let settings: LauncherSettings = toml::from_str(&content)?;
            Ok(settings)
        } else {
            let settings = Self::default();
            settings.save().await?;
            Ok(settings)
        }
    }

    pub async fn save(&self) -> Result<()> {
        let config_dir = Self::config_dir()?;
        fs::create_dir_all(&config_dir).await?;
        let config_path = config_dir.join("settings.toml");
        let content = toml::to_string_pretty(self)?;
        fs::write(config_path, content).await?;
        Ok(())
    }

    fn config_dir() -> Result<PathBuf> {
        Ok(dirs::config_dir()
            .ok_or_else(|| anyhow::anyhow!("Could not find config directory"))?
            .join("mxbikes-multiplayer"))
    }

    pub fn get_mx_bikes_executable(&self) -> Option<PathBuf> {
        self.mx_bikes_path.as_ref().map(|p| p.join("mxbikes.exe"))
    }

    pub fn get_mx_bikes_plugins_dir(&self) -> Option<PathBuf> {
        self.mx_bikes_path.as_ref().map(|p| p.join("plugins"))
    }
}