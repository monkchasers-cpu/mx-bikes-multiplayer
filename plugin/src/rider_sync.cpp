/**
 * Rider Sync Implementation
 */

#include "rider_sync.h"
#include "plugin_api.h"

#include <algorithm>
#include <cmath>

RiderSync::RiderSync(const PluginCallbacks& callbacks, IPCClient* ipc, MemoryScanner* memory)
    : m_callbacks(callbacks)
    , m_ipc(ipc)
    , m_memory(memory) {

    if (m_ipc) {
        m_ipc->on_rider_states = [this](const RiderState* states, uint32_t count) {
            on_remote_rider_states(states, count);
        };
    }

    find_local_rider_pointers();
}

RiderSync::~RiderSync() {
    for (auto& [id, rider] : m_remote_riders) {
        if (rider.game_object) {
            remove_remote_rider_visual(rider.game_object);
        }
    }
    m_remote_riders.clear();
}

bool RiderSync::find_local_rider_pointers() {
    if (!m_memory) return false;

    // Find rider object attached to bike
    // This would be at a known offset from bike object
    if (m_memory) {
        // Pattern scan for rider
        uintptr_t rider_ptr = m_memory->find_pattern("48 8B 81 ? ? ? ? 48 85 C0 74 ? 48 8B 08");
        if (rider_ptr) {
            m_local_rider.rider_object = m_memory->read_pointer(rider_ptr + 3);
            m_local_rider.bones = m_local_rider.rider_object + 0x20;
            m_local_rider.animations = m_local_rider.rider_object + 0x60;
            return true;
        }
    }

    return false;
}

void RiderSync::update(float delta_time) {
    if (!m_race_active) return;

    // Read and send local rider state
    RiderState local_state;
    read_local_rider_state(local_state);

    if (m_ipc) {
        m_ipc->send_rider_state(&local_state);
    }

    // Update remote riders
    std::lock_guard<std::mutex> lock(m_remote_mutex);
    for (auto& [id, rider] : m_remote_riders) {
        if (rider.valid && rider.game_object) {
            write_remote_rider_state(rider, rider.state, delta_time);
        }
    }

    // Cleanup stale
    uint64_t now = get_timestamp_ms();
    auto it = m_remote_riders.begin();
    while (it != m_remote_riders.end()) {
        if (now - it->second.last_update > 5000) {
            if (it->second.game_object) {
                remove_remote_rider_visual(it->second.game_object);
            }
            it = m_remote_riders.erase(it);
        } else {
            ++it;
        }
    }
}

void RiderSync::on_remote_rider_states(const RiderState* states, uint32_t count) {
    std::lock_guard<std::mutex> lock(m_remote_mutex);

    for (uint32_t i = 0; i < count; ++i) {
        const RiderState& state = states[i];

        uint64_t rider_id = *reinterpret_cast<const uint64_t*>(state.player_id);
        auto& remote = m_remote_riders[rider_id];

        remote.previous_state = remote.state;
        remote.state = state;
        remote.last_update = get_timestamp_ms();
        remote.valid = true;

        if (!remote.game_object) {
            remote.game_object = create_remote_rider_visual(state);
        }
    }
}

void RiderSync::get_local_rider_state(RiderState* out_state) {
    read_local_rider_state(*out_state);
    out_state->timestamp = get_timestamp_ms();
}

void RiderSync::read_local_rider_state(RiderState& state) {
    if (!m_local_rider.rider_object || !m_memory) {
        memset(&state, 0, sizeof(state));
        return;
    }

    // Read rider transform
    m_memory->read_vector(m_local_rider.rider_object + 0x10, state.position);
    m_memory->read_quaternion(m_local_rider.rider_object + 0x20, state.rotation);

    // Read head rotation (camera bone)
    m_memory->read_quaternion(m_local_rider.bones + 0x100, state.head_rotation); // Hypothetical head bone offset

    // Read body lean
    state.body_lean = m_memory->read_float(m_local_rider.rider_object + 0x150);

    // Read limb positions (inverse kinematics targets)
    m_memory->read_vector(m_local_rider.bones + 0x200, state.left_foot);   // Left foot IK
    m_memory->read_vector(m_local_rider.bones + 0x210, state.right_foot);  // Right foot IK
    m_memory->read_vector(m_local_rider.bones + 0x220, state.left_hand);   // Left hand IK
    m_memory->read_vector(m_local_rider.bones + 0x230, state.right_hand);  // Right hand IK
}

void RiderSync::write_remote_rider_state(RemoteRider& remote, const RiderState& target, float delta_time) {
    if (!remote.game_object || !m_memory) return;

    float alpha = std::min(delta_time / m_interpolation_time, 1.0f);

    // Interpolate position
    float current_pos[3];
    m_memory->read_vector(remote.game_object + 0x10, current_pos);
    for (int i = 0; i < 3; ++i) {
        current_pos[i] += (target.position[i] - current_pos[i]) * alpha;
    }
    m_memory->write_vector(remote.game_object + 0x10, current_pos);

    // Interpolate rotation (slerp)
    float current_rot[4], target_rot[4];
    m_memory->read_quaternion(remote.game_object + 0x20, current_rot);
    memcpy(target_rot, target.rotation, 16);

    float dot = current_rot[0]*target_rot[0] + current_rot[1]*target_rot[1] +
                current_rot[2]*target_rot[2] + current_rot[3]*target_rot[3];

    if (dot < 0.0f) {
        for (int i = 0; i < 4; ++i) target_rot[i] = -target_rot[i];
        dot = -dot;
    }

    if (dot > 0.9995f) {
        for (int i = 0; i < 4; ++i) {
            current_rot[i] += (target_rot[i] - current_rot[i]) * alpha;
        }
    } else {
        float theta_0 = acosf(std::max(-1.0f, std::min(1.0f, dot)));
        float theta = theta_0 * alpha;
        float sin_theta = sinf(theta);
        float sin_theta_0 = sinf(theta_0);
        float s0 = cosf(theta) - dot * sin_theta / sin_theta_0;
        float s1 = sin_theta / sin_theta_0;
        for (int i = 0; i < 4; ++i) {
            current_rot[i] = current_rot[i] * s0 + target_rot[i] * s1;
        }
    }

    float len = sqrtf(current_rot[0]*current_rot[0] + current_rot[1]*current_rot[1] +
                      current_rot[2]*current_rot[2] + current_rot[3]*current_rot[3]);
    if (len > 0.0f) {
        for (int i = 0; i < 4; ++i) current_rot[i] /= len;
    }

    m_memory->write_quaternion(remote.game_object + 0x20, current_rot);

    // Update bone positions for IK
    m_memory->write_vector(remote.game_object + 0x200, target.left_foot);
    m_memory->write_vector(remote.game_object + 0x210, target.right_foot);
    m_memory->write_vector(remote.game_object + 0x220, target.left_hand);
    m_memory->write_vector(remote.game_object + 0x230, target.right_hand);
}

uintptr_t RiderSync::create_remote_rider_visual(const RiderState& state) {
    // Create visual representation for remote rider
    // This would create a game entity with rider model
    return 0; // Placeholder
}

void RiderSync::remove_remote_rider_visual(uintptr_t object) {
    // Remove rider visual
}

void RiderSync::on_race_start() {
    m_race_active = true;
}

void RiderSync::on_race_end() {
    m_race_active = false;
}

void RiderSync::on_local_player_spawn() {
    find_local_rider_pointers();
}

uint64_t RiderSync::get_timestamp_ms() {
    using namespace std::chrono;
    return duration_cast<milliseconds>(system_clock::now().time_since_epoch()).count();
}