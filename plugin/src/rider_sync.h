/**
 * Rider Sync - Handles synchronization of rider animation state
 */

#pragma once

#include "plugin_api.h"
#include "ipc_client.h"
#include "memory_scanner.h"

#include <unordered_map>
#include <mutex>

class RiderSync {
public:
    RiderSync(const PluginCallbacks& callbacks, IPCClient* ipc, MemoryScanner* memory);
    ~RiderSync();

    void update(float delta_time);
    void on_race_start();
    void on_race_end();
    void on_local_player_spawn();

    void on_remote_rider_states(const RiderState* states, uint32_t count);
    void get_local_rider_state(RiderState* out_state);

private:
    struct RiderPointers {
        uintptr_t rider_object = 0;
        uintptr_t bones = 0;
        uintptr_t animations = 0;
    };

    struct RemoteRider {
        RiderState state;
        RiderState previous_state;
        uint64_t last_update = 0;
        bool valid = false;
        uintptr_t game_object = 0;
    };

    const PluginCallbacks& m_callbacks;
    IPCClient* m_ipc;
    MemoryScanner* m_memory;
    RiderPointers m_local_rider;
    std::unordered_map<uint64_t, RemoteRider> m_remote_riders;
    std::mutex m_remote_mutex;
    bool m_race_active = false;
    float m_interpolation_time = 0.1f;

    bool find_local_rider_pointers();
    void read_local_rider_state(RiderState& state);
    void write_remote_rider_state(RemoteRider& remote, const RiderState& target, float delta_time);
    uintptr_t create_remote_rider_visual(const RiderState& state);
    void remove_remote_rider_visual(uintptr_t object);
};