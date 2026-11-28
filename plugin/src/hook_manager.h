/**
 * Hook Manager - Installs hooks into game functions for event detection
 */

#pragma once

#include "memory_scanner.h"

#include <vector>
#include <functional>
#include <mutex>

class HookManager {
public:
    HookManager(MemoryScanner* memory);
    ~HookManager();

    bool install_hooks();
    void remove_hooks();

    // Hook callbacks
    std::function<void()> on_race_start;
    std::function<void()> on_race_end;
    std::function<void(const char*)> on_track_change;
    std::function<void()> on_player_spawn;
    std::function<void(float)> on_frame_update;

private:
    struct Hook {
        uintptr_t address = 0;
        std::vector<uint8_t> original_bytes;
        std::vector<uint8_t> hook_bytes;
        size_t size = 0;
        bool enabled = false;
    };

    MemoryScanner* m_memory;
    std::vector<Hook> m_hooks;
    std::mutex m_hooks_mutex;

    // Trampoline allocation
    uintptr_t allocate_trampoline(size_t size);
    void free_trampoline(uintptr_t addr, size_t size);

    // Hook installation
    bool install_hook(const char* pattern, size_t offset, void* detour, size_t hook_size, Hook& out_hook);
    void remove_hook(Hook& hook);

    // Specific hooks
    bool hook_race_start();
    bool hook_race_end();
    bool hook_track_load();
    bool hook_player_spawn();
    bool hook_frame_update();

    // Assembly helpers
    static void* create_jmp_instruction(uintptr_t from, uintptr_t to, std::vector<uint8_t>& out_bytes);
};

extern "C" void hook_race_start_trampoline();
extern "C" void hook_race_end_trampoline();
extern "C" void hook_track_load_trampoline(const char* track_name);
extern "C" void hook_player_spawn_trampoline();
extern "C" void hook_frame_update_trampoline(float delta_time);