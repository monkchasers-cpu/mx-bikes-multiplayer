/**
 * IPC Client - Communicates with external launcher/server via named pipes
 */

#pragma once

#include <string>
#include <vector>
#include <queue>
#include <mutex>
#include <atomic>
#include <thread>
#include <memory>
#include <functional>
#include <cstdint>

#ifdef _WIN32
    #include <windows.h>
    #define PIPE_HANDLE HANDLE
    #define INVALID_PIPE_HANDLE INVALID_HANDLE_VALUE
#else
    #include <sys/socket.h>
    #include <sys/un.h>
    #include <unistd.h>
    #define PIPE_HANDLE int
    #define INVALID_PIPE_HANDLE -1
#endif

// Message types for IPC
enum class IPCMessageType : uint32_t {
    // Client -> Server
    Hello = 1,
    Input = 2,
    BikeState = 3,
    RiderState = 4,
    Chat = 5,
    RequestTrack = 6,
    TrackChunk = 7,
    Ping = 8,
    Ready = 9,
    Disconnect = 10,

    // Server -> Client
    Welcome = 100,
    Rejected = 101,
    SessionStateChange = 102,
    PlayerJoined = 103,
    PlayerLeft = 104,
    PlayerUpdated = 105,
    PlayerList = 106,
    BikeStateUpdate = 107,
    RiderStateUpdate = 108,
    ChatMessage = 109,
    TrackData = 110,
    TrackComplete = 111,
    Pong = 112,
    LapTime = 113,
    RaceResults = 114,
    Error = 115,
};

// IPC message header
struct IPCMessageHeader {
    uint32_t magic;           // 'MXBM'
    uint32_t type;            // IPCMessageType
    uint32_t sequence;
    uint32_t payload_size;
    uint64_t timestamp;
};

// Forward declarations
class BikeSync;
class RiderSync;

class IPCClient {
public:
    IPCClient();
    ~IPCClient();

    bool initialize(const char* config_path);
    void shutdown();

    bool connect(const char* address, const char* player_name);
    void disconnect();

    void update(float delta_time);
    void process_messages();

    void send_hello(const char* player_name);
    void send_input(const struct InputState* input);
    void send_bike_state(const struct BikeState* state);
    void send_rider_state(const struct RiderState* state);
    void send_chat(const char* message);
    void send_ping();
    void request_track(const char* track_name);

    int get_connection_status() const { return m_connection_status; }

    // Callbacks for received messages
    std::function<void(const struct BikeState*, uint32_t)> on_bike_states;
    std::function<void(const struct RiderState*, uint32_t)> on_rider_states;
    std::function<void(const struct PlayerInfo*)> on_player_joined;
    std::function<void(const uint64_t[2], const char*)> on_player_left;
    std::function<void(int, uint32_t)> on_session_state_change;
    std::function<void(const uint64_t[2], const char*, const char*)> on_chat_message;
    std::function<void(const uint64_t[2], uint32_t, uint32_t, const uint32_t*, uint32_t)> on_lap_time;
    std::function<void(const char*)> on_error;

private:
    // Platform-specific pipe/socket handling
    bool create_pipe(const char* pipe_name);
    void close_pipe();
    bool write_pipe(const void* data, size_t size);
    bool read_pipe(void* data, size_t size, size_t* bytes_read);

    // Message handling
    void send_message(IPCMessageType type, const void* payload, size_t payload_size);
    bool read_message(IPCMessageHeader* header, std::vector<uint8_t>* payload);
    void handle_message(const IPCMessageHeader& header, const std::vector<uint8_t>& payload);

    // Connection management
    void connection_thread_main();
    void reconnect();

    // State
    PIPE_HANDLE m_pipe_handle;
    std::string m_pipe_name;
    std::string m_server_address;
    std::string m_player_name;
    std::atomic<int> m_connection_status; // 0=disconnected, 1=connecting, 2=connected
    std::atomic<bool> m_running;
    std::thread m_connection_thread;
    std::mutex m_send_mutex;
    std::mutex m_receive_mutex;
    std::queue<std::pair<IPCMessageHeader, std::vector<uint8_t>>> m_receive_queue;
    uint32_t m_sequence;
    uint64_t m_last_ping_time;
    uint32_t m_ping;
};