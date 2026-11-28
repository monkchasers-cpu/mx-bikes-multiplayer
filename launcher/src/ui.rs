//! Launcher UI using egui

use mxbikes_shared::types::*;
use std::sync::Arc;
use tokio::sync::RwLock;
use eframe::egui;
use egui::{Color32, RichText, Vec2, Window, CentralPanel, SidePanel, TopBottomPanel, ScrollArea, ComboBox, TextEdit, Button, Label, Hyperlink, Separator, ProgressBar, Sense, Align2, Id, LayerId, Order};

use crate::client::GameClient;
use crate::master_server::{MasterServerClient, ServerInfo};
use crate::settings::LauncherSettings;
use crate::game_launcher::GameLauncher;

pub struct LauncherApp {
    settings: LauncherSettings,
    master_client: MasterServerClient,
    servers: Vec<ServerInfo>,
    selected_server: Option<usize>,
    refresh_state: RefreshState,
    player_name: String,
    status_message: String,
    show_settings: bool,
    show_connect_dialog: bool,
    connect_address: String,
    tabs: Tab,
    client: Option<Arc<RwLock<GameClient>>>,
    launcher: Option<GameLauncher>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RefreshState {
    Idle,
    Refreshing,
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Servers,
    DirectConnect,
    Settings,
    Profile,
}

impl LauncherApp {
    pub fn new(cc: &eframe::CreationContext<'_>, settings: LauncherSettings) -> Self {
        // Set up custom style
        let mut style = (*cc.egui_ctx.style()).clone();
        style.visuals.dark_mode = true;
        style.visuals.panel_fill = Color32::from_rgb(0x1a, 0x1a, 0x2e);
        style.visuals.window_fill = Color32::from_rgb(0x16, 0x16, 0x25);
        style.visuals.widgets.noninteractive.bg_fill = Color32::from_rgb(0x1f, 0x1f, 0x3a);
        style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(0x2a, 0x2a, 0x4a);
        style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x3a, 0x3a, 0x5a);
        style.visuals.widgets.active.bg_fill = Color32::from_rgb(0x4a, 0x4a, 0x6a);
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        style.spacing.button_padding = Vec2::new(12.0, 8.0);
        cc.egui_ctx.set_style(style);

        let master_client = MasterServerClient::new(settings.master_server_url.clone());

        Self {
            settings: settings.clone(),
            master_client,
            servers: Vec::new(),
            selected_server: None,
            refresh_state: RefreshState::Idle,
            player_name: settings.player_name.clone(),
            status_message: "Ready".to_string(),
            show_settings: false,
            show_connect_dialog: false,
            connect_address: String::new(),
            tabs: Tab::Servers,
            client: None,
            launcher: None,
        }
    }

    fn refresh_servers(&mut self) {
        self.refresh_state = RefreshState::Refreshing;
        let master_client = self.master_client.clone();

        // Spawn async task
        let ctx = eframe::Frame::new().unwrap().info().clone(); // This won't work directly, need different approach
        // For now, we'll do a blocking request in a thread
        std::thread::spawn(move || {
            let rt = tokio::runtime::Runtime::new().unwrap();
            let result = rt.block_on(master_client.fetch_server_list());
            // In real app, send result back via channel
        });
    }
}

impl eframe::App for LauncherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Top bar
        TopBottomPanel::top("top_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(RichText::new("MX Bikes Multiplayer").size(24.0).color(Color32::from_rgb(0xE0, 0x40, 0x20)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Settings").clicked() {
                        self.tabs = Tab::Settings;
                    }
                    if ui.button("Profile").clicked() {
                        self.tabs = Tab::Profile;
                    }
                    ui.label(format!("Player: {}", self.player_name));
                });
            });
        });

        // Tab bar
        TopBottomPanel::top("tab_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tabs, Tab::Servers, "🌐 Servers");
                ui.selectable_value(&mut self.tabs, Tab::DirectConnect, "🔗 Direct Connect");
                ui.selectable_value(&mut self.tabs, Tab::Settings, "⚙️ Settings");
                ui.selectable_value(&mut self.tabs, Tab::Profile, "👤 Profile");
            });
        });

        // Main content
        CentralPanel::default().show(ctx, |ui| {
            match self.tabs {
                Tab::Servers => self.show_servers_tab(ui),
                Tab::DirectConnect => self.show_direct_connect_tab(ui),
                Tab::Settings => self.show_settings_tab(ui),
                Tab::Profile => self.show_profile_tab(ui),
            }
        });

        // Status bar
        TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status_message);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!("v{}", env!("CARGO_PKG_VERSION")));
                });
            });
        });

        // Connect dialog
        if self.show_connect_dialog {
            Window::new("Connect to Server")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(10.0);
                        ui.label("Enter server address (host:port):");
                        ui.add_space(5.0);
                        let response = ui.add(TextEdit::singleline(&mut self.connect_address)
                            .hint_text("example.com:30000")
                            .desired_width(300.0));
                        if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            self.connect_direct();
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Connect").clicked() {
                                self.connect_direct();
                            }
                            if ui.button("Cancel").clicked() {
                                self.show_connect_dialog = false;
                            }
                        });
                        ui.add_space(10.0);
                    });
                });
        }
    }
}

impl LauncherApp {
    fn show_servers_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Server Browser");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(if matches!(self.refresh_state, RefreshState::Refreshing) { "⟳ Refreshing..." } else { "⟳ Refresh" }).clicked() {
                    self.refresh_servers();
                }
                if ui.button("➕ Direct Connect").clicked() {
                    self.show_connect_dialog = true;
                }
            });
        });

        ui.add_space(10.0);

        // Server list
        ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("server_list")
                .striped(true)
                .num_columns(6)
                .spacing([10.0, 4.0])
                .show(ui, |ui| {
                    // Header
                    ui.strong("Name");
                    ui.strong("Map");
                    ui.strong("Players");
                    ui.strong("Ping");
                    ui.strong("Region");
                    ui.strong("Mode");
                    ui.end_row();

                    for (index, server) in self.servers.iter().enumerate() {
                        let selected = self.selected_server == Some(index);
                        let response = ui.selectable_label(selected, &server.name);
                        if response.clicked() {
                            self.selected_server = Some(index);
                        }

                        ui.label(&server.map);
                        ui.label(format!("{}/{}", server.players, server.max_players));
                        ui.label(format!("{}ms", server.ping));
                        ui.label(&server.region);
                        ui.label(&server.game_mode);
                        ui.end_row();
                    }
                });
        });

        // Connect button
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(self.selected_server.is_some(), Button::new("🚀 Join Server").fill(Color32::from_rgb(0xE0, 0x40, 0x20))).clicked() {
                if let Some(idx) = self.selected_server {
                    self.connect_to_server(idx);
                }
            }
            if ui.button("👁 Spectate").clicked() {
                // Spectate mode
            }
        });
    }

    fn show_direct_connect_tab(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(50.0);
            ui.heading("Direct Connect");
            ui.add_space(20.0);
            ui.label("Enter server address to connect directly:");
            ui.add_space(10.0);
            ui.add(TextEdit::singleline(&mut self.connect_address)
                .hint_text("example.com:30000 or 192.168.1.100:30000")
                .desired_width(400.0));
            ui.add_space(20.0);
            if ui.button("Connect").clicked() {
                self.connect_direct();
            }
        });
    }

    fn show_settings_tab(&mut self, ui: &mut egui::Ui) {
        ScrollArea::vertical().show(ui, |ui| {
            ui.heading("Settings");
            ui.add_space(10.0);

            // MX Bikes path
            ui.group(|ui| {
                ui.strong("Game Installation");
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    ui.label("MX Bikes Path:");
                    let path_str = self.settings.mx_bikes_path.as_ref()
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_else(|| "Not set".to_string());
                    ui.label(path_str);
                    if ui.button("Browse").clicked() {
                        // Open folder picker
                        if let Some(path) = rfd::FileDialog::new().pick_folder() {
                            self.settings.mx_bikes_path = Some(path);
                            let _ = self.settings.save();
                        }
                    }
                });
            });

            ui.add_space(10.0);

            // Network settings
            ui.group(|ui| {
                ui.strong("Network");
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    ui.label("Master Server URL:");
                    ui.add(TextEdit::singleline(&mut self.settings.master_server_url).desired_width(400.0));
                });
                ui.add_space(5.0);
                ui.checkbox(&mut self.settings.auto_update, "Auto-update launcher");
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    ui.label("Preferred Region:");
                    ComboBox::from_id_salt("region")
                        .selected_text(&self.settings.preferred_region)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.settings.preferred_region, "auto".to_string(), "Auto");
                            ui.selectable_value(&mut self.settings.preferred_region, "us".to_string(), "US");
                            ui.selectable_value(&mut self.settings.preferred_region, "eu".to_string(), "EU");
                            ui.selectable_value(&mut self.settings.preferred_region, "asia".to_string(), "Asia");
                        });
                });
            });

            ui.add_space(10.0);

            // Graphics settings
            ui.group(|ui| {
                ui.strong("Graphics");
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    ui.label("Resolution:");
                    ui.add(egui::DragValue::new(&mut self.settings.graphics_settings.resolution_width).range(800..=7680).suffix("w"));
                    ui.label("×");
                    ui.add(egui::DragValue::new(&mut self.settings.graphics_settings.resolution_height).range(600..=4320).suffix("h"));
                });
                ui.checkbox(&mut self.settings.graphics_settings.fullscreen, "Fullscreen");
                ui.checkbox(&mut self.settings.graphics_settings.vsync, "VSync");
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    ui.label("MSAA:");
                    ui.add(egui::DragValue::new(&mut self.settings.graphics_settings.msaa).range(0..=16));
                });
            });

            ui.add_space(10.0);

            // Audio settings
            ui.group(|ui| {
                ui.strong("Audio");
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    ui.label("Master Volume:");
                    ui.add(egui::Slider::new(&mut self.settings.audio_settings.master_volume, 0.0..=1.0));
                });
                ui.horizontal(|ui| {
                    ui.label("Music Volume:");
                    ui.add(egui::Slider::new(&mut self.settings.audio_settings.music_volume, 0.0..=1.0));
                });
                ui.horizontal(|ui| {
                    ui.label("SFX Volume:");
                    ui.add(egui::Slider::new(&mut self.settings.audio_settings.sfx_volume, 0.0..=1.0));
                });
                ui.checkbox(&mut self.settings.audio_settings.voice_chat_enabled, "Enable Voice Chat");
                if self.settings.audio_settings.voice_chat_enabled {
                    ui.checkbox(&mut self.settings.audio_settings.push_to_talk, "Push to Talk");
                    ui.horizontal(|ui| {
                        ui.label("Push to Talk Key:");
                        ui.add(TextEdit::singleline(&mut self.settings.audio_settings.push_to_talk_key).desired_width(100.0));
                    });
                }
            });

            ui.add_space(10.0);

            // Save button
            if ui.button("Save Settings").clicked() {
                let _ = self.settings.save();
                self.status_message = "Settings saved".to_string();
            }
        });
    }

    fn show_profile_tab(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(50.0);
            ui.heading("Player Profile");
            ui.add_space(20.0);

            ui.horizontal(|ui| {
                ui.label("Player Name:");
                ui.add(TextEdit::singleline(&mut self.player_name).desired_width(300.0));
            });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label("Bike Model:");
                ComboBox::from_id_salt("bike_model")
                    .selected_text("Default Bike")
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut String::new(), "default".to_string(), "Default");
                        ui.selectable_value(&mut String::new(), "mx1".to_string(), "MX1");
                        ui.selectable_value(&mut String::new(), "mx2".to_string(), "MX2");
                        ui.selectable_value(&mut String::new(), "supermoto".to_string(), "Supermoto");
                    });
            });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label("Rider Model:");
                ComboBox::from_id_salt("rider_model")
                    .selected_text("Default Rider")
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut String::new(), "default".to_string(), "Default");
                        ui.selectable_value(&mut String::new(), "pro".to_string(), "Pro");
                        ui.selectable_value(&mut String::new(), "amateur".to_string(), "Amateur");
                    });
            });

            ui.add_space(20.0);
            if ui.button("Save Profile").clicked() {
                self.settings.player_name = self.player_name.clone();
                let _ = self.settings.save();
                self.status_message = "Profile saved".to_string();
            }
        });
    }

    fn connect_to_server(&mut self, index: usize) {
        if let Some(server) = self.servers.get(index) {
            self.status_message = format!("Connecting to {}...", server.name);
            // Launch game with server address
            let addr = server.address.clone();
            let player_name = self.player_name.clone();

            // In real implementation, launch game here
            // self.launcher.as_ref().unwrap().launch(Some(addr), player_name).await;
        }
    }

    fn connect_direct(&mut self) {
        if !self.connect_address.is_empty() {
            self.status_message = format!("Connecting to {}...", self.connect_address);
            let addr = self.connect_address.clone();
            let player_name = self.player_name.clone();
            self.show_connect_dialog = false;
            // Launch game
        }
    }
}