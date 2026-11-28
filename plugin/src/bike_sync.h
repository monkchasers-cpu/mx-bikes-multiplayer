/**
 * Bike Sync - Handles synchronization of bike physics state between local and remote players
 */

#pragma once

#include "plugin_api.h"
#include "ipc_client.h"
#include "memory_scanner.h"

#include <vector>
#include <unordered_map>
#include <mutex>
#include <array>

class BikeSync {
public:
    BikeSync(const PluginCallbacks& callbacks, IPCClient* ipc, MemoryScanner* memory);
    ~BikeSync();

    void update(float delta_time);
    void on_race_start();
    void on_race_end();
    void on_track_change(const char* track_name);
    void on_local_player_spawn();

    // Called by IPC client when remote bike states received
    void on_remote_bike_states(const BikeState* states, uint32_t count);

    // Get local bike state for sending to server
    void get_local_bike_state(BikeState* out_state);

    // Apply reconciled state to local bike
    void apply_reconciled_state(const BikeState& server_state);

private:
    // Memory addresses for local bike
    struct BikePointers {
        uintptr_t bike_object = 0;
        uintptr_t transform = 0;
        uintptr_t physics = 0;
        uintptr_t controls = 0;
        uintptr_t suspension = 0;
        uintptr_t wheels = 0;
    };

    // Remote bike tracking
    struct RemoteBike {
        BikeState state;
        BikeState previous_state;
        uint64_t last_update = 0;
        bool valid = false;
        // Visual representation (game object handle)
        uintptr_t game_object = 0;
    };

    const PluginCallbacks& m_callbacks;
    IPCClient* m_ipc;
    MemoryScanner* m_memory;
    BikePointers m_local_bike;
    std::unordered_map<uint64_t, RemoteBike> m_remote_bikes;
    std::mutex m_remote_mutex;
    uint64_t m_local_bike_id[2] = {0, 0};
    uint64_t m_local_player_id[2] = {0, 0};
    bool m_race_active = false;
    float m_interpolation_time = 0.1f; // 100ms interpolation

    // Initialize memory pointers
    bool find_local_bike_pointers();

    // Read local bike state from game memory
    void read_local_bike_state(BikeState& state);

    // Write bike state to game memory (for remote bikes)
    void write_remote_bike_state(RemoteBike& remote, const BikeState& target_state, float delta_time);

    // Interpolate between states
    void interpolate_bike_state(BikeState& current, const BikeState& target, float alpha);

    // Create visual representation for remote bike
    uintptr_t create_remote_bike_visual(const BikeState& state);

    // Update visual representation
    void update_remote_bike_visual(uintptr_t object, const BikeState& state);

    // Remove remote bike visual
    void remove_remote_bike_visual(uintptr_t object);

    // Convert game quaternion to our format
    void read_game_quaternion(uintptr_t addr, float out[4]);

    // Convert game vector to our format
    void read_game_vector(uintptr_t addr, float out[3]);
};