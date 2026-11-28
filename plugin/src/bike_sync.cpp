/**
 * Bike Sync Implementation
 */

#include "bike_sync.h"
#include "plugin_api.h"

#include <algorithm>
#include <cmath>
#include <cstring>

BikeSync::BikeSync(const PluginCallbacks& callbacks, IPCClient* ipc, MemoryScanner* memory)
    : m_callbacks(callbacks)
    , m_ipc(ipc)
    , m_memory(memory) {

    // Set up IPC callback
    if (m_ipc) {
        m_ipc->on_bike_states = [this](const BikeState* states, uint32_t count) {
            on_remote_bike_states(states, count);
        };
    }

    // Find local bike pointers
    find_local_bike_pointers();
}

BikeSync::~BikeSync() {
    // Clean up remote bike visuals
    for (auto& [id, bike] : m_remote_bikes) {
        if (bike.game_object) {
            remove_remote_bike_visual(bike.game_object);
        }
    }
    m_remote_bikes.clear();
}

bool BikeSync::find_local_bike_pointers() {
    if (!m_memory) return false;

    // Scan for local player bike object
    // This uses pattern scanning to find the bike structure in memory
    // Patterns are specific to MX Bikes beta21

    // Example pattern for bike object pointer (this would need actual signatures)
    static const char* bike_patterns[] = {
        "48 8B 05 ? ? ? ? 48 85 C0 74 ? 48 8B 48", // mov rax, [rel bike_ptr]; test rax, rax; jz; mov rcx, [rax]
        "48 8B 0D ? ? ? ? 48 85 C9 74 ? 48 8B 01", // mov rcx, [rel bike_ptr]
    };

    for (const char* pattern : bike_patterns) {
        uintptr_t addr = m_memory->find_pattern(pattern);
        if (addr) {
            // Follow pointer to get actual bike object
            m_local_bike.bike_object = m_memory->read_pointer(addr + 7); // Adjust offset based on pattern
            break;
        }
    }

    if (!m_local_bike.bike_object) {
        // Fallback: try to find via player controller
        uintptr_t player_controller = m_memory->find_pattern("48 8B 05 ? ? ? ? 48 85 C0 74 ? 48 8B 48 ? 48 8B 01");
        if (player_controller) {
            m_local_bike.bike_object = m_memory->read_pointer(player_controller + 0x30); // Hypothetical offset
        }
    }

    if (m_local_bike.bike_object) {
        // Find sub-components
        m_local_bike.transform = m_local_bike.bike_object + 0x10; // Hypothetical offset
        m_local_bike.physics = m_local_bike.bike_object + 0x50;
        m_local_bike.controls = m_local_bike.bike_object + 0x90;
        m_local_bike.suspension = m_local_bike.bike_object + 0xD0;
        m_local_bike.wheels = m_local_bike.bike_object + 0x110;

        // Generate local bike ID
        m_memory->generate_uuid(m_local_bike_id);
        m_memory->generate_uuid(m_local_player_id);

        return true;
    }

    return false;
}

void BikeSync::update(float delta_time) {
    if (!m_race_active) return;

    // Read local bike state and send to server
    BikeState local_state;
    read_local_bike_state(local_state);

    // Set IDs
    memcpy(local_state.bike_id, m_local_bike_id, 16);
    memcpy(local_state.player_id, m_local_player_id, 16);

    // Send via IPC
    if (m_ipc) {
        m_ipc->send_bike_state(&local_state);
    }

    // Update remote bikes (interpolation)
    std::lock_guard<std::mutex> lock(m_remote_mutex);
    for (auto& [id, bike] : m_remote_bikes) {
        if (bike.valid && bike.game_object) {
            write_remote_bike_state(bike, bike.state, delta_time);
        }
    }

    // Cleanup stale remote bikes (no update for 5 seconds)
    uint64_t now = get_timestamp_ms();
    auto it = m_remote_bikes.begin();
    while (it != m_remote_bikes.end()) {
        if (now - it->second.last_update > 5000) {
            if (it->second.game_object) {
                remove_remote_bike_visual(it->second.game_object);
            }
            it = m_remote_bikes.erase(it);
        } else {
            ++it;
        }
    }
}

void BikeSync::on_remote_bike_states(const BikeState* states, uint32_t count) {
    std::lock_guard<std::mutex> lock(m_remote_mutex);

    for (uint32_t i = 0; i < count; ++i) {
        const BikeState& state = states[i];

        // Skip our own bike
        if (memcmp(state.bike_id, m_local_bike_id, 16) == 0) {
            continue;
        }

        // Get or create remote bike
        uint64_t bike_id = *reinterpret_cast<const uint64_t*>(state.bike_id);
        auto& remote = m_remote_bikes[bike_id];

        // Store previous state for interpolation
        remote.previous_state = remote.state;
        remote.state = state;
        remote.last_update = get_timestamp_ms();
        remote.valid = true;

        // Create visual if needed
        if (!remote.game_object) {
            remote.game_object = create_remote_bike_visual(state);
        }
    }
}

void BikeSync::get_local_bike_state(BikeState* out_state) {
    read_local_bike_state(*out_state);
    memcpy(out_state->bike_id, m_local_bike_id, 16);
    memcpy(out_state->player_id, m_local_player_id, 16);
    out_state->timestamp = get_timestamp_ms();
}

void BikeSync::apply_reconciled_state(const BikeState& server_state) {
    // Apply server-authoritative state to local bike (for reconciliation)
    // This is called when server corrects our position
    if (m_callbacks.apply_input) {
        // Convert state difference to input correction
        // This is complex - simplified for now
    }
}

void BikeSync::read_local_bike_state(BikeState& state) {
    if (!m_local_bike.bike_object || !m_memory) {
        memset(&state, 0, sizeof(state));
        return;
    }

    // Read transform (position + rotation)
    read_game_vector(m_local_bike.transform, state.position);
    read_game_quaternion(m_local_bike.transform + 0x10, state.rotation);

    // Read physics
    read_game_vector(m_local_bike.physics, state.linear_velocity);
    read_game_vector(m_local_bike.physics + 0x10, state.angular_velocity);

    // Read controls
    state.steering_angle = m_memory->read_float(m_local_bike.controls);
    state.throttle = m_memory->read_float(m_local_bike.controls + 0x4);
    state.brake = m_memory->read_float(m_local_bike.controls + 0x8);
    state.clutch = m_memory->read_float(m_local_bike.controls + 0xC);
    state.gear = m_memory->read_int32(m_local_bike.controls + 0x10);
    state.rpm = m_memory->read_float(m_local_bike.controls + 0x14);

    // Read suspension
    state.suspension_compression[0] = m_memory->read_float(m_local_bike.suspension);
    state.suspension_compression[1] = m_memory->read_float(m_local_bike.suspension + 0x4);

    // Read wheel speeds
    state.wheel_speeds[0] = m_memory->read_float(m_local_bike.wheels);
    state.wheel_speeds[1] = m_memory->read_float(m_local_bike.wheels + 0x4);

    // Read lean angle
    state.lean_angle = m_memory->read_float(m_local_bike.bike_object + 0x150); // Hypothetical

    state.timestamp = get_timestamp_ms();
}

void BikeSync::write_remote_bike_state(RemoteBike& remote, const BikeState& target_state, float delta_time) {
    if (!remote.game_object || !m_memory) return;

    // Interpolate position and rotation
    float alpha = std::min(delta_time / m_interpolation_time, 1.0f);

    // Current state (from game)
    BikeState current;
    read_game_vector(remote.game_object + 0x10, current.position);
    read_game_quaternion(remote.game_object + 0x20, current.rotation);

    // Interpolate
    for (int i = 0; i < 3; ++i) {
        current.position[i] += (target_state.position[i] - current.position[i]) * alpha;
        current.linear_velocity[i] += (target_state.linear_velocity[i] - current.linear_velocity[i]) * alpha;
        current.angular_velocity[i] += (target_state.angular_velocity[i] - current.angular_velocity[i]) * alpha;
    }

    // Slerp quaternion
    float dot = current.rotation[0] * target_state.rotation[0] +
                current.rotation[1] * target_state.rotation[1] +
                current.rotation[2] * target_state.rotation[2] +
                current.rotation[3] * target_state.rotation[3];

    if (dot < 0.0f) {
        target_state.rotation[0] = -target_state.rotation[0];
        target_state.rotation[1] = -target_state.rotation[1];
        target_state.rotation[2] = -target_state.rotation[2];
        target_state.rotation[3] = -target_state.rotation[3];
        dot = -dot;
    }

    if (dot > 0.9995f) {
        // Linear interpolation for very close quaternions
        for (int i = 0; i < 4; ++i) {
            current.rotation[i] += (target_state.rotation[i] - current.rotation[i]) * alpha;
        }
    } else {
        // Spherical linear interpolation
        float theta_0 = acosf(std::max(-1.0f, std::min(1.0f, dot)));
        float theta = theta_0 * alpha;
        float sin_theta = sinf(theta);
        float sin_theta_0 = sinf(theta_0);

        float s0 = cosf(theta) - dot * sin_theta / sin_theta_0;
        float s1 = sin_theta / sin_theta_0;

        for (int i = 0; i < 4; ++i) {
            current.rotation[i] = current.rotation[i] * s0 + target_state.rotation[i] * s1;
        }
    }

    // Normalize quaternion
    float len = sqrtf(current.rotation[0]*current.rotation[0] +
                      current.rotation[1]*current.rotation[1] +
                      current.rotation[2]*current.rotation[2] +
                      current.rotation[3]*current.rotation[3]);
    if (len > 0.0f) {
        for (int i = 0; i < 4; ++i) {
            current.rotation[i] /= len;
        }
    }

    // Write back to game memory
    m_memory->write_vector(remote.game_object + 0x10, current.position);
    m_memory->write_quaternion(remote.game_object + 0x20, current.rotation);

    // Update other physics properties
    m_memory->write_vector(remote.game_object + 0x50, current.linear_velocity);
    m_memory->write_vector(remote.game_object + 0x60, current.angular_velocity);
}

uintptr_t BikeSync::create_remote_bike_visual(const BikeState& state) {
    // Create a visual representation of the remote bike
    // This could spawn a game object, load a model, etc.
    // For now, return a dummy handle
    // In reality, this would call game functions to create a bike entity

    // Example: call game's bike creation function
    // typedef uintptr_t (*CreateBikeFn)(const char* model, const float* pos, const float* rot);
    // static CreateBikeFn create_bike = (CreateBikeFn)m_memory->find_pattern("48 89 5C 24 ? 48 89 74 24 ? 57 48 83 EC 20 48 8B F9 48 8B 0D");
    // if (create_bike) {
    //     return create_bike("default", state.position, state.rotation);
    // }

    return 0; // Placeholder
}

void BikeSync::update_remote_bike_visual(uintptr_t object, const BikeState& state) {
    // Update visual representation
    // This would update the game object's transform
}

void BikeSync::remove_remote_bike_visual(uintptr_t object) {
    // Remove visual representation
    // Call game's destroy function
}

void BikeSync::read_game_quaternion(uintptr_t addr, float out[4]) {
    if (m_memory) {
        m_memory->read_quaternion(addr, out);
    } else {
        out[0] = out[1] = out[2] = 0.0f;
        out[3] = 1.0f;
    }
}

void BikeSync::read_game_vector(uintptr_t addr, float out[3]) {
    if (m_memory) {
        m_memory->read_vector(addr, out);
    } else {
        out[0] = out[1] = out[2] = 0.0f;
    }
}

void BikeSync::on_race_start() {
    m_race_active = true;
}

void BikeSync::on_race_end() {
    m_race_active = false;
}

void BikeSync::on_track_change(const char* track_name) {
    // Clear remote bikes on track change
    std::lock_guard<std::mutex> lock(m_remote_mutex);
    for (auto& [id, bike] : m_remote_bikes) {
        if (bike.game_object) {
            remove_remote_bike_visual(bike.game_object);
        }
    }
    m_remote_bikes.clear();
}

void BikeSync::on_local_player_spawn() {
    // Re-find bike pointers after spawn
    find_local_bike_pointers();
}

uint64_t BikeSync::get_timestamp_ms() {
    using namespace std::chrono;
    return duration_cast<milliseconds>(system_clock::now().time_since_epoch()).count();
}