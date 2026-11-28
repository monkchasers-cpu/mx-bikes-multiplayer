//! Session management for races and lobbies

use mxbikes_shared::{
    protocol::*,
    types::*,
};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    sync::{RwLock, mpsc},
    time::interval,
};
use tracing::{info, debug, warn};
use anyhow::Result;
use parking_lot::Mutex;

/// Session manager handles race lifecycle
pub struct SessionManager {
    config: ServerConfig,
    state: RwLock<SessionState>,
    players: RwLock<HashMap<PlayerId, SessionPlayer>>,
    countdown: Mutex<Option<u32>>,
    race_start_time: Mutex<Option<Instant>>,
    lap_times: RwLock<HashMap<PlayerId, Vec<LapTime>>>,
    race_results: RwLock<Vec<RaceResult>>,
    tick_tx: mpsc::Sender<()>,
}

#[derive(Debug, Clone)]
struct SessionPlayer {
    player_id: PlayerId,
    ready: bool,
    joined_at: Instant,
    laps_completed: u32,
    last_lap_time: Option<u32>,
    best_lap_time: Option<u32>,
    total_race_time: u32,
    position: u32,
    finished: bool,
}

impl SessionManager {
    pub fn new(config: ServerConfig) -> Self {
        let (tick_tx, _tick_rx) = mpsc::channel(100);
        Self {
            config,
            state: RwLock::new(SessionState::Lobby),
            players: RwLock::new(HashMap::new()),
            countdown: Mutex::new(None),
            race_start_time: Mutex::new(None),
            lap_times: RwLock::new(HashMap::new()),
            race_results: RwLock::new(Vec::new()),
            tick_tx,
        }
    }

    pub async fn current_state(&self) -> SessionState {
        *self.state.read().await
    }

    pub async fn add_player(&self, player_id: PlayerId) {
        let mut players = self.players.write().await;
        players.insert(player_id, SessionPlayer {
            player_id,
            ready: false,
            joined_at: Instant::now(),
            laps_completed: 0,
            last_lap_time: None,
            best_lap_time: None,
            total_race_time: 0,
            position: 0,
            finished: false,
        });
        debug!("Player {} added to session", player_id);
    }

    pub async fn remove_player(&self, player_id: PlayerId) {
        self.players.write().await.remove(&player_id);
        self.lap_times.write().await.remove(&player_id);
    }

    pub async fn set_player_ready(&self, player_id: PlayerId, ready: bool) {
        let mut players = self.players.write().await;
        if let Some(player) = players.get_mut(&player_id) {
            player.ready = ready;
            debug!("Player {} ready: {}", player_id, ready);
        }
        self.check_all_ready().await;
    }

    async fn check_all_ready(&self) {
        let state = *self.state.read().await;
        if state != SessionState::Lobby {
            return;
        }

        let players = self.players.read().await;
        if players.is_empty() {
            return;
        }

        let all_ready = players.values().all(|p| p.ready);
        if all_ready {
            self.start_countdown(10).await; // 10 second countdown
        }
    }

    async fn start_countdown(&self, seconds: u32) {
        *self.countdown.lock() = Some(seconds);
        *self.state.write().await = SessionState::Loading;

        // Notify all players of countdown
        // In real implementation, broadcast SessionStateChange with countdown
        info!("Race starting in {} seconds", seconds);

        // Start countdown task
        let countdown = self.countdown.clone();
        let state = self.state.clone();
        let tick_tx = self.tick_tx.clone();

        tokio::spawn(async move {
            for remaining in (1..=seconds).rev() {
                *countdown.lock() = Some(remaining);
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            *countdown.lock() = None;
            *state.write().await = SessionState::Racing;
            let _ = tick_tx.send(()).await;
        });
    }

    pub async fn start_race(&self) {
        *self.state.write().await = SessionState::Racing;
        *self.race_start_time.lock() = Some(Instant::now());
        info!("Race started!");
    }

    pub async fn record_lap_time(&self, player_id: PlayerId, lap_time: LapTime) {
        let mut lap_times = self.lap_times.write().await;
        lap_times.entry(player_id).or_default().push(lap_time.clone());

        let mut players = self.players.write().await;
        if let Some(player) = players.get_mut(&player_id) {
            player.laps_completed += 1;
            player.last_lap_time = Some(lap_time.total_time);
            player.best_lap_time = Some(player.best_lap_time.map_or(lap_time.total_time, |b| b.min(lap_time.total_time)));
        }
    }

    pub async fn finish_race(&self) -> Vec<RaceResult> {
        *self.state.write().await = SessionState::Finished;

        let players = self.players.read().await;
        let mut results: Vec<RaceResult> = players.values()
            .filter(|p| p.finished)
            .map(|p| RaceResult {
                player_id: p.player_id,
                player_name: String::new(), // Will be filled by caller
                position: p.position,
                total_time: p.total_race_time,
                best_lap: p.best_lap_time.unwrap_or(0),
                laps_completed: p.laps_completed,
                points: calculate_points(p.position),
            })
            .collect();

        // Sort by position
        results.sort_by_key(|r| r.position);

        *self.race_results.write().await = results.clone();
        results
    }

    pub async fn get_race_results(&self) -> Vec<RaceResult> {
        self.race_results.read().await.clone()
    }

    pub async fn reset_session(&self) {
        *self.state.write().await = SessionState::Lobby;
        self.players.write().await.values_mut().for_each(|p| {
            p.ready = false;
            p.laps_completed = 0;
            p.last_lap_time = None;
            p.best_lap_time = None;
            p.total_race_time = 0;
            p.position = 0;
            p.finished = false;
        });
        self.lap_times.write().await.clear();
        self.race_results.write().await.clear();
        *self.countdown.lock() = None;
        *self.race_start_time.lock() = None;
    }

    pub async fn run_session_loop(&self) {
        let mut interval = interval(Duration::from_millis(100));
        loop {
            interval.tick().await;

            let state = *self.state.read().await;
            match state {
                SessionState::Loading => {
                    if let Some(remaining) = *self.countdown.lock() {
                        if remaining == 0 {
                            self.start_race().await;
                        }
                    }
                }
                SessionState::Racing => {
                    // Update race times
                    if let Some(start_time) = *self.race_start_time.lock() {
                        let elapsed = start_time.elapsed().as_millis() as u32;
                        let mut players = self.players.write().await;
                        for player in players.values_mut() {
                            if !player.finished {
                                player.total_race_time = elapsed;
                            }
                        }
                    }
                }
                SessionState::Finished => {
                    // Auto-reset after 30 seconds
                    tokio::time::sleep(Duration::from_secs(30)).await;
                    self.reset_session().await;
                }
                _ => {}
            }
        }
    }
}

fn calculate_points(position: u32) -> u32 {
    match position {
        1 => 25,
        2 => 20,
        3 => 16,
        4 => 13,
        5 => 11,
        6 => 10,
        7 => 9,
        8 => 8,
        9 => 7,
        10 => 6,
        11 => 5,
        12 => 4,
        13 => 3,
        14 => 2,
        15 => 1,
        _ => 0,
    }
}