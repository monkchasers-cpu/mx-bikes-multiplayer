/**
 * Hook Manager Implementation
 */

#include "hook_manager.h"
#include "plugin_api.h"

#include <cstring>
#include <cstdlib>

#ifdef _WIN32
    #include <windows.h>
    #include <memoryapi.h>
#else
    #include <sys/mman.h>
    #include <unistd.h>
#endif

// Static instance for trampoline callbacks
static HookManager* g_hook_manager_instance = nullptr;

HookManager::HookManager(MemoryScanner* memory)
    : m_memory(memory) {
    g_hook_manager_instance = this;
}

HookManager::~HookManager() {
    remove_hooks();
    g_hook_manager_instance = nullptr;
}

bool HookManager::install_hooks() {
    bool success = true;

    success &= hook_race_start();
    success &= hook_race_end();
    success &= hook_track_load();
    success &= hook_player_spawn();
    success &= hook_frame_update();

    return success;
}

void HookManager::remove_hooks() {
    std::lock_guard<std::mutex> lock(m_hooks_mutex);
    for (auto& hook : m_hooks) {
        remove_hook(hook);
    }
    m_hooks.clear();
}

uintptr_t HookManager::allocate_trampoline(size_t size) {
#ifdef _WIN32
    void* addr = VirtualAlloc(nullptr, size, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
    return reinterpret_cast<uintptr_t>(addr);
#else
    void* addr = mmap(nullptr, size, PROT_READ | PROT_WRITE | PROT_EXEC,
                      MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    return addr == MAP_FAILED ? 0 : reinterpret_cast<uintptr_t>(addr);
#endif
}

void HookManager::free_trampoline(uintptr_t addr, size_t size) {
#ifdef _WIN32
    VirtualFree(reinterpret_cast<void*>(addr), 0, MEM_RELEASE);
#else
    munmap(reinterpret_cast<void*>(addr), size);
#endif
}

bool HookManager::install_hook(const char* pattern, size_t offset, void* detour, size_t hook_size, Hook& out_hook) {
    uintptr_t target = m_memory->find_pattern(pattern);
    if (!target) {
        return false;
    }

    target += offset;

    // Read original bytes
    out_hook.original_bytes.resize(hook_size);
    m_memory->read_bytes(target, out_hook.original_bytes.data(), hook_size);

    // Create jump to detour
    std::vector<uint8_t> jmp_bytes;
    create_jmp_instruction(target, reinterpret_cast<uintptr_t>(detour), jmp_bytes);

    if (jmp_bytes.size() > hook_size) {
        // Need to use longer hook (overwrite more bytes)
        hook_size = jmp_bytes.size();
        out_hook.original_bytes.resize(hook_size);
        m_memory->read_bytes(target, out_hook.original_bytes.data(), hook_size);
    }

    out_hook.address = target;
    out_hook.hook_bytes = jmp_bytes;
    out_hook.size = hook_size;
    out_hook.enabled = false;

    // Write hook
    m_memory->write_bytes(target, out_hook.hook_bytes.data(), out_hook.hook_bytes.size());
    out_hook.enabled = true;

    {
        std::lock_guard<std::mutex> lock(m_hooks_mutex);
        m_hooks.push_back(std::move(out_hook));
    }

    return true;
}

void HookManager::remove_hook(Hook& hook) {
    if (hook.enabled && hook.address) {
        m_memory->write_bytes(hook.address, hook.original_bytes.data(), hook.original_bytes.size());
        hook.enabled = false;
    }
}

void* HookManager::create_jmp_instruction(uintptr_t from, uintptr_t to, std::vector<uint8_t>& out_bytes) {
#ifdef _WIN32
    // x64 relative jump: E9 <rel32>
    int64_t rel = static_cast<int64_t>(to) - static_cast<int64_t>(from) - 5;
    out_bytes = { 0xE9,
                  static_cast<uint8_t>(rel & 0xFF),
                  static_cast<uint8_t>((rel >> 8) & 0xFF),
                  static_cast<uint8_t>((rel >> 16) & 0xFF),
                  static_cast<uint8_t>((rel >> 24) & 0xFF) };
    return out_bytes.data();
#else
    // Linux x64 same
    int64_t rel = static_cast<int64_t>(to) - static_cast<int64_t>(from) - 5;
    out_bytes = { 0xE9,
                  static_cast<uint8_t>(rel & 0xFF),
                  static_cast<uint8_t>((rel >> 8) & 0xFF),
                  static_cast<uint8_t>((rel >> 16) & 0xFF),
                  static_cast<uint8_t>((rel >> 24) & 0xFF) };
    return out_bytes.data();
#endif
}

bool HookManager::hook_race_start() {
    // Pattern for race start function
    // This would need actual MX Bikes signatures
    Hook hook;
    return install_hook(
        "48 89 5C 24 ? 48 89 74 24 ? 57 48 83 EC 20 48 8B F9 48 8B 0D", // Example pattern
        0,
        reinterpret_cast<void*>(hook_race_start_trampoline),
        14, // Size of overwritten instructions
        hook
    );
}

bool HookManager::hook_race_end() {
    Hook hook;
    return install_hook(
        "48 89 5C 24 ? 48 89 74 24 ? 57 48 83 EC 20 48 8B F9 E8", // Example pattern
        0,
        reinterpret_cast<void*>(hook_race_end_trampoline),
        14,
        hook
    );
}

bool HookManager::hook_track_load() {
    Hook hook;
    return install_hook(
        "48 89 5C 24 ? 48 89 74 24 ? 57 48 83 EC 30 48 8B F9 48 8B 0D", // Example pattern
        0,
        reinterpret_cast<void*>(hook_track_load_trampoline),
        14,
        hook
    );
}

bool HookManager::hook_player_spawn() {
    Hook hook;
    return install_hook(
        "48 89 5C 24 ? 48 89 74 24 ? 57 48 83 EC 20 48 8B F9 48 8B 0D", // Example pattern
        0,
        reinterpret_cast<void*>(hook_player_spawn_trampoline),
        14,
        hook
    );
}

bool HookManager::hook_frame_update() {
    Hook hook;
    return install_hook(
        "48 89 5C 24 ? 48 89 74 24 ? 57 48 83 EC 20 48 8B F9 F3 0F 10 05", // Example pattern
        0,
        reinterpret_cast<void*>(hook_frame_update_trampoline),
        14,
        hook
    );
}

// Trampoline functions (called from assembly)
extern "C" void hook_race_start_trampoline() {
    if (g_hook_manager_instance && g_hook_manager_instance->on_race_start) {
        g_hook_manager_instance->on_race_start();
    }
    // Call original function (would need trampoline)
}

extern "C" void hook_race_end_trampoline() {
    if (g_hook_manager_instance && g_hook_manager_instance->on_race_end) {
        g_hook_manager_instance->on_race_end();
    }
}

extern "C" void hook_track_load_trampoline(const char* track_name) {
    if (g_hook_manager_instance && g_hook_manager_instance->on_track_change) {
        g_hook_manager_instance->on_track_change(track_name);
    }
}

extern "C" void hook_player_spawn_trampoline() {
    if (g_hook_manager_instance && g_hook_manager_instance->on_player_spawn) {
        g_hook_manager_instance->on_player_spawn();
    }
}

extern "C" void hook_frame_update_trampoline(float delta_time) {
    if (g_hook_manager_instance && g_hook_manager_instance->on_frame_update) {
        g_hook_manager_instance->on_frame_update(delta_time);
    }
}