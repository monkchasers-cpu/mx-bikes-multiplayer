//! Server-side physics simulation and reconciliation

use mxbikes_shared::types::*;
use std::{
    collections::HashMap,
    sync::Arc,
};
use tokio::sync::RwLock;
use tracing::{debug, trace};
use parking_lot::Mutex;

/// Physics synchronization for server-authoritative simulation
pub struct PhysicsSync {
    tick_rate: u32,
    player_states: RwLock<HashMap<PlayerId, PlayerPhysicsState>>,
    input_buffers: RwLock<HashMap<PlayerId, Vec<PlayerInput>>>,
    reconciliation_enabled: bool,
}

#[derive(Debug, Clone)]
struct PlayerPhysicsState {
    bike_state: BikeState,
    last_server_state: BikeState,
    last_client_state: BikeState,
    pending_inputs: Vec<PlayerInput>,
    sequence: u32,
}

#[derive(Debug, Clone)]
struct PlayerInput {
    sequence: u32,
    throttle: f32,
    brake: f32,
    steering: f32,
    clutch: f32,
    gear_up: bool,
    gear_down: bool,
    lean_left: bool,
    lean_right: bool,
    timestamp: u64,
}

impl PhysicsSync {
    pub fn new(tick_rate: u32) -> Self {
        Self {
            tick_rate,
            player_states: RwLock::new(HashMap::new()),
            input_buffers: RwLock::new(HashMap::new()),
            reconciliation_enabled: true,
        }
    }

    pub async fn process_input(&self, player_id: PlayerId, sequence: u32, throttle: f32, brake: f32, steering: f32, clutch: f32, gear_up: bool, gear_down: bool, lean_left: bool, lean_right: bool, timestamp: u64) {
        let input = PlayerInput {
            sequence,
            throttle: throttle.clamp(0.0, 1.0),
            brake: brake.clamp(0.0, 1.0),
            steering: steering.clamp(-1.0, 1.0),
            clutch: clutch.clamp(0.0, 1.0),
            gear_up,
            gear_down,
            lean_left,
            lean_right,
            timestamp,
        };

        // Store input for physics step
        let mut buffers = self.input_buffers.write().await;
        buffers.entry(player_id).or_default().push(input);

        // Keep only recent inputs (last 2 seconds worth)
        let max_inputs = (self.tick_rate * 2) as usize;
        if let Some(buf) = buffers.get_mut(&player_id) {
            if buf.len() > max_inputs {
                buf.drain(0..buf.len() - max_inputs);
            }
        }
    }

    pub async fn update_client_state(&self, player_id: PlayerId, state: BikeState) {
        let mut states = self.player_states.write().await;
        if let Some(ps) = states.get_mut(&player_id) {
            ps.last_client_state = state;
        }
    }

    pub async fn step(&self, delta_time: f32) -> Vec<BikeState> {
        let mut states = self.player_states.write().await;
        let mut buffers = self.input_buffers.write().await;
        let mut output_states = Vec::new();

        for (player_id, physics_state) in states.iter_mut() {
            // Get pending inputs
            let inputs = buffers.entry(*player_id).or_default();
            let current_inputs: Vec<_> = inputs.drain(..).collect();

            // Apply inputs to physics simulation
            let new_state = self.simulate_bike_physics(physics_state, &current_inputs, delta_time).await;

            // Update state
            physics_state.bike_state = new_state.clone();
            physics_state.sequence += 1;
            new_state.sequence = physics_state.sequence;
            new_state.timestamp = current_timestamp_ms();

            // Store as last server state for reconciliation
            physics_state.last_server_state = new_state.clone();

            output_states.push(new_state);
        }

        output_states
    }

    async fn simulate_bike_physics(&self, state: &mut PlayerPhysicsState, inputs: &[PlayerInput], delta_time: f32) -> BikeState {
        let mut bike_state = state.bike_state.clone();

        // If no inputs, apply physics with zero input (coasting)
        if inputs.is_empty() {
            return self.integrate_physics(bike_state, 0.0, 0.0, 0.0, 0.0, false, false, false, false, delta_time);
        }

        // Use latest input for simulation
        let latest_input = inputs.last().unwrap();

        // Simulate bike physics (simplified - real implementation would use actual bike physics)
        let new_state = self.integrate_physics(
            bike_state,
            latest_input.throttle,
            latest_input.brake,
            latest_input.steering,
            latest_input.clutch,
            latest_input.gear_up,
            latest_input.gear_down,
            latest_input.lean_left,
            latest_input.lean_right,
            delta_time,
        );

        new_state
    }

    fn integrate_physics(&self, mut state: BikeState, throttle: f32, brake: f32, steering: f32, clutch: f32, gear_up: bool, gear_down: bool, lean_left: bool, lean_right: bool, delta_time: f32) -> BikeState {
        // Simple physics integration for bike
        // This is a placeholder - real implementation would integrate with MX Bikes physics

        // Engine RPM
        let target_rpm = throttle * 12000.0 + (1.0 - throttle) * 1500.0;
        state.rpm += (target_rpm - state.rpm) * delta_time * 10.0;

        // Gear changes
        if gear_up && state.gear < 6 {
            state.gear += 1;
        }
        if gear_down && state.gear > 1 {
            state.gear -= 1;
        }

        // Steering
        state.steering_angle = steering * 0.8; // Max steering angle ~0.8 rad

        // Lean
        let lean_input = if lean_left { -1.0 } else if lean_right { 1.0 } else { 0.0 };
        state.lean_angle += (lean_input * 0.5 - state.lean_angle) * delta_time * 5.0;

        // Simple forward velocity based on throttle/gear/rpm
        let gear_ratio = [0.0, 3.0, 2.2, 1.7, 1.3, 1.0, 0.8];
        let engine_force = throttle * state.rpm / 12000.0 * 1000.0 * gear_ratio[state.gear as usize];
        let brake_force = brake * 2000.0;
        let drag = state.linear_velocity.x * state.linear_velocity.x * 0.3;

        let net_force = engine_force - brake_force - drag;
        let acceleration = net_force / 250.0; // Assume 250kg bike+rider

        // Apply acceleration in local forward direction
        let forward = self.quat_forward(state.transform.rotation);
        state.linear_velocity += forward * acceleration * delta_time;

        // Apply steering rotation
        let angular_vel = state.steering_angle * state.linear_velocity.x * 0.5;
        let yaw_rotation = Quat::from_euler(angular_vel * delta_time, 0.0, 0.0);
        state.transform.rotation = quat_mul(state.transform.rotation, yaw_rotation);

        // Update position
        state.transform.position += state.linear_velocity * delta_time;

        // Update suspension (simplified)
        state.suspension_compression[0] = (state.linear_velocity.y.abs() * 0.1).min(0.3);
        state.suspension_compression[1] = (state.linear_velocity.y.abs() * 0.1).min(0.3);

        // Wheel speeds
        state.wheel_speeds[0] = state.linear_velocity.x * 0.95; // Front
        state.wheel_speeds[1] = state.linear_velocity.x * 1.0;  // Rear

        state
    }

    fn quat_forward(&self, q: Quat) -> Vec3 {
        Vec3 {
            x: 2.0 * (q.x * q.z + q.w * q.y),
            y: 2.0 * (q.y * q.z - q.w * q.x),
            z: 1.0 - 2.0 * (q.x * q.x + q.y * q.y),
        }
    }

    pub async fn remove_player(&self, player_id: PlayerId) {
        self.player_states.write().await.remove(&player_id);
        self.input_buffers.write().await.remove(&player_id);
    }

    pub async fn add_player(&self, player_id: PlayerId, bike_id: BikeId) {
        let mut states = self.player_states.write().await;
        states.insert(player_id, PlayerPhysicsState {
            bike_state: BikeState::new(bike_id, player_id),
            last_server_state: BikeState::new(bike_id, player_id),
            last_client_state: BikeState::new(bike_id, player_id),
            pending_inputs: Vec::new(),
            sequence: 0,
        });
    }
}

fn quat_mul(a: Quat, b: Quat) -> Quat {
    Quat {
        x: a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
        y: a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
        z: a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
        w: a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z,
    }
}

fn current_timestamp_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}