/**
 * MX Bikes Multiplayer Plugin - Main Entry Point
 *
 * This is the main plugin file that implements the exported API functions.
 * It coordinates all plugin subsystems: IPC, bike sync, rider sync, input handling, etc.
 */

#include "plugin_api.h"
#include "ipc_client.h"
#include "bike_sync.h"
#include "rider_sync.h"
#include "input_handler.h"
#include "hook_manager.h"
#include "telemetry.h"
#include "memory_scanner.h"

#include <string>
#include <vector>
#include <mutex>
#include <atomic>
#include <thread>
#include <chrono>
#include <cstring>
#include <cstdio>

// Global plugin state
namespace Plugin {
    static PluginCallbacks g_callbacks = {};
    static std::string g_config_path;
    static std::atomic<bool> g_initialized{false};
    static std::atomic<bool> g_shutdown_requested{false};
    static std::atomic<int> g_connection_status{0}; // 0=disconnected, 1=connecting, 2=connected
    static std::string g_server_address;
    static std::string g_player_name;
    static std::thread g_network_thread;
    static std::mutex g_state_mutex;

    // Subsystem instances
    static IPCClient* g_ipc_client = nullptr;
    static BikeSync* g_bike_sync = nullptr;
    static RiderSync* g_rider_sync = nullptr;
    static InputHandler* g_input_handler = nullptr;
    static HookManager* g_hook_manager = nullptr;
    static Telemetry* g_telemetry = nullptr;
    static MemoryScanner* g_memory_scanner = nullptr;
}

// Plugin info (static storage for GetPluginInfo)
static PluginInfo g_plugin_info = {
    "MX Bikes Multiplayer",
    PLUGIN_VERSION_STRING,
    "MX Bikes MP Team",
    "External multiplayer mod for MX Bikes",
    1,  // api_version
    21, // game_version_min (beta21)
    99, // game_version_max
};

extern "C" PLUGIN_EXPORT const PluginInfo* PLUGIN_CALL GetPluginInfo() {
    return &g_plugin_info;
}

extern "C" PLUGIN_EXPORT bool PLUGIN_CALL PluginInit(const PluginCallbacks* callbacks, const char* config_path) {
    if (Plugin::g_initialized.load()) {
        return true; // Already initialized
    }

    if (!callbacks) {
        return false;
    }

    // Store callbacks
    Plugin::g_callbacks = *callbacks;
    Plugin::g_config_path = config_path ? config_path : "";

    // Log startup
    log_message(0, "MX Bikes Multiplayer Plugin v%s initializing...", PLUGIN_VERSION_STRING);

    try {
        // Initialize memory scanner first (finds game structures)
        Plugin::g_memory_scanner = new MemoryScanner();
        if (!Plugin::g_memory_scanner->initialize()) {
            log_message(2, "Failed to initialize memory scanner");
            // Continue anyway - some features may work
        }

        // Initialize hook manager
        Plugin::g_hook_manager = new HookManager(Plugin::g_memory_scanner);
        if (!Plugin::g_hook_manager->install_hooks()) {
            log_message(2, "Failed to install hooks");
        }

        // Initialize IPC client (communicates with external launcher/server)
        Plugin::g_ipc_client = new IPCClient();
        if (!Plugin::g_ipc_client->initialize(Plugin::g_config_path.c_str())) {
            log_message(2, "Failed to initialize IPC client");
        }

        // Initialize bike sync
        Plugin::g_bike_sync = new BikeSync(Plugin::g_callbacks, Plugin::g_ipc_client, Plugin::g_memory_scanner);

        // Initialize rider sync
        Plugin::g_rider_sync = new RiderSync(Plugin::g_callbacks, Plugin::g_ipc_client, Plugin::g_memory_scanner);

        // Initialize input handler
        Plugin::g_input_handler = new InputHandler(Plugin::g_callbacks, Plugin::g_memory_scanner);

        // Initialize telemetry
        Plugin::g_telemetry = new Telemetry(Plugin::g_ipc_client, Plugin::g_memory_scanner);

        // Start network thread
        Plugin::g_network_thread = std::thread([]() {
            network_thread_main();
        });

        Plugin::g_initialized.store(true);
        log_message(0, "Plugin initialized successfully");
        return true;

    } catch (const std::exception& e) {
        log_message(2, "Plugin initialization failed: %s", e.what());
        PluginShutdown();
        return false;
    }
}

extern "C" PLUGIN_EXPORT void PLUGIN_CALL PluginShutdown() {
    if (!Plugin::g_initialized.load()) {
        return;
    }

    log_message(0, "Shutting down plugin...");

    Plugin::g_shutdown_requested.store(true);

    // Stop network thread
    if (Plugin::g_network_thread.joinable()) {
        Plugin::g_network_thread.join();
    }

    // Cleanup subsystems (reverse order of init)
    delete Plugin::g_telemetry;
    Plugin::g_telemetry = nullptr;

    delete Plugin::g_input_handler;
    Plugin::g_input_handler = nullptr;

    delete Plugin::g_rider_sync;
    Plugin::g_rider_sync = nullptr;

    delete Plugin::g_bike_sync;
    Plugin::g_bike_sync = nullptr;

    delete Plugin::g_ipc_client;
    Plugin::g_ipc_client = nullptr;

    delete Plugin::g_hook_manager;
    Plugin::g_hook_manager = nullptr;

    delete Plugin::g_memory_scanner;
    Plugin::g_memory_scanner = nullptr;

    Plugin::g_initialized.store(false);
    Plugin::g_connection_status.store(0);

    log_message(0, "Plugin shutdown complete");
}

extern "C" PLUGIN_EXPORT void PLUGIN_CALL PluginUpdate(float delta_time) {
    if (!Plugin::g_initialized.load() || Plugin::g_shutdown_requested.load()) {
        return;
    }

    try {
        // Update subsystems
        if (Plugin::g_bike_sync) {
            Plugin::g_bike_sync->update(delta_time);
        }

        if (Plugin::g_rider_sync) {
            Plugin::g_rider_sync->update(delta_time);
        }

        if (Plugin::g_input_handler) {
            Plugin::g_input_handler->update(delta_time);
        }

        if (Plugin::g_telemetry) {
            Plugin::g_telemetry->update(delta_time);
        }

        if (Plugin::g_ipc_client) {
            Plugin::g_ipc_client->update(delta_time);
        }

    } catch (const std::exception& e) {
        log_message(2, "Plugin update error: %s", e.what());
    }
}

extern "C" PLUGIN_EXPORT void PLUGIN_CALL PluginOnEvent(int event_type, void* data) {
    if (!Plugin::g_initialized.load()) {
        return;
    }

    switch (event_type) {
        case 1: // Race start
            log_message(0, "Race started");
            if (Plugin::g_bike_sync) Plugin::g_bike_sync->on_race_start();
            if (Plugin::g_rider_sync) Plugin::g_rider_sync->on_race_start();
            break;

        case 2: // Race end
            log_message(0, "Race ended");
            if (Plugin::g_bike_sync) Plugin::g_bike_sync->on_race_end();
            if (Plugin::g_rider_sync) Plugin::g_rider_sync->on_race_end();
            break;

        case 3: // Track change
            if (data) {
                const char* track_name = static_cast<const char*>(data);
                log_message(0, "Track changed: %s", track_name);
                if (Plugin::g_bike_sync) Plugin::g_bike_sync->on_track_change(track_name);
            }
            break;

        case 4: // Player spawn
            if (Plugin::g_bike_sync) Plugin::g_bike_sync->on_local_player_spawn();
            if (Plugin::g_rider_sync) Plugin::g_rider_sync->on_local_player_spawn();
            break;

        default:
            break;
    }
}

extern "C" PLUGIN_EXPORT bool PLUGIN_CALL PluginSetServerInfo(const char* address, const char* player_name) {
    if (!address || !player_name) {
        return false;
    }

    Plugin::g_server_address = address;
    Plugin::g_player_name = player_name;
    Plugin::g_connection_status.store(1); // connecting

    log_message(0, "Connecting to server: %s as %s", address, player_name);

    // Initiate connection via IPC client
    if (Plugin::g_ipc_client) {
        return Plugin::g_ipc_client->connect(address, player_name.c_str());
    }

    return false;
}

extern "C" PLUGIN_EXPORT int PLUGIN_CALL PluginGetConnectionStatus() {
    return Plugin::g_connection_status.load();
}

extern "C" PLUGIN_EXPORT void PLUGIN_CALL PluginSendChat(const char* message) {
    if (!message || !Plugin::g_initialized.load()) {
        return;
    }

    if (Plugin::g_ipc_client) {
        Plugin::g_ipc_client->send_chat(message);
    }
}

extern "C" PLUGIN_EXPORT void PLUGIN_CALL PluginRequestTrack(const char* track_name) {
    if (!track_name || !Plugin::g_initialized.load()) {
        return;
    }

    if (Plugin::g_ipc_client) {
        Plugin::g_ipc_client->request_track(track_name);
    }
}

// Internal logging function
void log_message(int level, const char* format, ...) {
    if (!Plugin::g_callbacks.on_log) {
        return;
    }

    char buffer[1024];
    va_list args;
    va_start(args, format);
    vsnprintf(buffer, sizeof(buffer), format, args);
    va_end(args);

    Plugin::g_callbacks.on_log(level, buffer);
}

// Network thread main loop
void network_thread_main() {
    using namespace std::chrono_literals;

    while (!Plugin::g_shutdown_requested.load()) {
        try {
            // Process incoming network messages
            if (Plugin::g_ipc_client) {
                Plugin::g_ipc_client->process_messages();
            }

            // Update connection status
            if (Plugin::g_ipc_client) {
                int status = Plugin::g_ipc_client->get_connection_status();
                Plugin::g_connection_status.store(status);
            }

            // Sleep to avoid busy loop
            std::this_thread::sleep_for(1ms);

        } catch (const std::exception& e) {
            log_message(2, "Network thread error: %s", e.what());
            std::this_thread::sleep_for(100ms);
        }
    }
}