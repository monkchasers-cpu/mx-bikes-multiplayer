/**
 * MX Bikes Multiplayer Plugin API
 *
 * This header defines the interface between the MX Bikes game and the multiplayer plugin.
 * The game calls these exported functions to initialize, update, and shutdown the plugin.
 */

#pragma once

#include <cstdint>
#include <cstddef>

#ifdef _WIN32
    #define PLUGIN_EXPORT __declspec(dllexport)
    #define PLUGIN_CALL __cdecl
#else
    #define PLUGIN_EXPORT __attribute__((visibility("default")))
    #define PLUGIN_CALL
#endif

// Plugin version
#define PLUGIN_VERSION_MAJOR 0
#define PLUGIN_VERSION_MINOR 1
#define PLUGIN_VERSION_PATCH 0
#define PLUGIN_VERSION_STRING "0.1.0"

// Plugin info structure returned by GetPluginInfo
struct PluginInfo {
    const char* name;
    const char* version;
    const char* author;
    const char* description;
    uint32_t api_version;
    uint32_t game_version_min;
    uint32_t game_version_max;
};

// Bike state structure (matches shared protocol)
struct BikeState {
    // Identification
    uint64_t bike_id[2];      // UUID as two 64-bit ints
    uint64_t player_id[2];    // UUID as two 64-bit ints

    // Transform
    float position[3];        // x, y, z
    float rotation[4];        // x, y, z, w (quaternion)

    // Physics
    float linear_velocity[3];
    float angular_velocity[3];

    // Controls
    float steering_angle;
    float throttle;
    float brake;
    float clutch;
    int32_t gear;
    float rpm;

    // Suspension
    float suspension_compression[2];  // front, rear

    // Wheels
    float wheel_speeds[2];    // front, rear

    // Rider lean
    float lean_angle;

    // Network
    uint64_t timestamp;       // milliseconds
    uint32_t sequence;
};

// Rider state structure
struct RiderState {
    uint64_t player_id[2];
    float position[3];
    float rotation[4];
    float head_rotation[4];
    float body_lean;
    float left_foot[3];
    float right_foot[3];
    float left_hand[3];
    float right_hand[3];
    uint64_t timestamp;
    uint32_t sequence;
};

// Player info
struct PlayerInfo {
    uint64_t player_id[2];
    const char* name;
    const char* bike_model;
    const char* bike_skin;
    const char* rider_model;
    const char* rider_skin;
    const char* team;
    uint32_t ping;
    bool is_admin;
    bool is_spectator;
};

// Session state
enum SessionState {
    SESSION_LOBBY = 0,
    SESSION_LOADING = 1,
    SESSION_RACING = 2,
    SESSION_PAUSED = 3,
    SESSION_FINISHED = 4,
};

// Input state
struct InputState {
    float throttle;
    float brake;
    float steering;
    float clutch;
    bool gear_up;
    bool gear_down;
    bool lean_left;
    bool lean_right;
};

// Callback function pointers (called by plugin to notify game)
struct PluginCallbacks {
    // Called when a remote player's bike state is updated
    void (*on_bike_state_update)(const BikeState* states, uint32_t count);

    // Called when a remote player's rider state is updated
    void (*on_rider_state_update)(const RiderState* states, uint32_t count);

    // Called when a player joins
    void (*on_player_joined)(const PlayerInfo* player);

    // Called when a player leaves
    void (*on_player_left)(const uint64_t player_id[2], const char* reason);

    // Called when session state changes
    void (*on_session_state_change)(SessionState state, uint32_t countdown);

    // Called when chat message received
    void (*on_chat_message)(const uint64_t player_id[2], const char* player_name, const char* message);

    // Called when lap time recorded
    void (*on_lap_time)(const uint64_t player_id[2], uint32_t lap_number, uint32_t total_time, uint32_t* sector_times, uint32_t sector_count);

    // Called for log/debug messages
    void (*on_log)(int level, const char* message);

    // Called to request game to send local bike state
    void (*request_local_bike_state)(BikeState* out_state);

    // Called to request game to send local rider state
    void (*request_local_rider_state)(RiderState* out_state);

    // Called to apply input to local bike
    void (*apply_input)(const InputState* input);
};

// Exported plugin functions

/**
 * Get plugin information
 * Called by game on plugin load
 */
extern "C" PLUGIN_EXPORT const PluginInfo* PLUGIN_CALL GetPluginInfo();

/**
 * Initialize plugin
 * Called by game after loading plugin
 * @param callbacks Function pointers for plugin to call back into game
 * @param config_path Path to plugin configuration directory
 * @return true on success, false on failure
 */
extern "C" PLUGIN_EXPORT bool PLUGIN_CALL PluginInit(const PluginCallbacks* callbacks, const char* config_path);

/**
 * Shutdown plugin
 * Called by game before unloading plugin
 */
extern "C" PLUGIN_EXPORT void PLUGIN_CALL PluginShutdown();

/**
 * Update plugin
 * Called by game every frame
 * @param delta_time Time since last frame in seconds
 */
extern "C" PLUGIN_EXPORT void PLUGIN_CALL PluginUpdate(float delta_time);

/**
 * Handle game event
 * Called by game for specific events
 * @param event_type Type of event
 * @param data Event-specific data
 */
extern "C" PLUGIN_EXPORT void PLUGIN_CALL PluginOnEvent(int event_type, void* data);

/**
 * Set server connection info
 * Called by launcher to tell plugin which server to connect to
 * @param address Server address (host:port)
 * @param player_name Local player name
 * @return true on success
 */
extern "C" PLUGIN_EXPORT bool PLUGIN_CALL PluginSetServerInfo(const char* address, const char* player_name);

/**
 * Get current connection status
 * @return 0 = disconnected, 1 = connecting, 2 = connected
 */
extern "C" PLUGIN_EXPORT int PLUGIN_CALL PluginGetConnectionStatus();

/**
 * Send chat message
 * @param message Message to send
 */
extern "C" PLUGIN_EXPORT void PLUGIN_CALL PluginSendChat(const char* message);

/**
 * Request track download
 * @param track_name Name of track to download
 */
extern "C" PLUGIN_EXPORT void PLUGIN_CALL PluginRequestTrack(const char* track_name);