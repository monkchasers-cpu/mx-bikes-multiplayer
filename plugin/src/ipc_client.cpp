/**
 * IPC Client Implementation - Named pipe communication with external launcher
 */

#include "ipc_client.h"
#include "plugin_api.h"

#include <cstring>
#include <chrono>
#include <iostream>
#include <sstream>

#ifdef _WIN32
    #include <windows.h>
    #include <namedpipeapi.h>
#else
    #include <sys/socket.h>
    #include <sys/un.h>
    #include <unistd.h>
    #include <fcntl.h>
    #include <errno.h>
#endif

// Magic number for message validation
static const uint32_t IPC_MAGIC = 0x4D58424D; // 'MXBM' in little endian

IPCClient::IPCClient()
    : m_pipe_handle(INVALID_PIPE_HANDLE)
    , m_connection_status(0)
    , m_running(false)
    , m_sequence(0)
    , m_last_ping_time(0)
    , m_ping(0) {
}

IPCClient::~IPCClient() {
    shutdown();
}

bool IPCClient::initialize(const char* config_path) {
    // Create pipe name based on config path or default
    std::string base_name = "mxbikes_mp";
    if (config_path && strlen(config_path) > 0) {
        // Hash config path to create unique pipe name
        std::hash<std::string> hasher;
        size_t hash = hasher(config_path);
        base_name += "_" + std::to_string(hash & 0xFFFF);
    }

#ifdef _WIN32
    m_pipe_name = "\\\\.\\pipe\\" + base_name;
#else
    m_pipe_name = "/tmp/" + base_name + ".sock";
#endif

    m_running = true;
    m_connection_thread = std::thread(&IPCClient::connection_thread_main, this);

    return true;
}

void IPCClient::shutdown() {
    m_running = false;

    if (m_connection_thread.joinable()) {
        m_connection_thread.join();
    }

    close_pipe();
}

bool IPCClient::connect(const char* address, const char* player_name) {
    m_server_address = address;
    m_player_name = player_name;
    m_connection_status = 1; // connecting

    // Parse address to get host:port for actual UDP connection
    // The named pipe is for communication with the local launcher process
    // which then forwards to the actual server

    return true; // Actual connection happens in connection thread
}

void IPCClient::disconnect() {
    send_message(IPCMessageType::Disconnect, nullptr, 0);
    close_pipe();
    m_connection_status = 0;
}

void IPCClient::update(float delta_time) {
    // Process any pending sends
    // The connection thread handles receives
}

void IPCClient::process_messages() {
    std::lock_guard<std::mutex> lock(m_receive_mutex);
    while (!m_receive_queue.empty()) {
        auto [header, payload] = m_receive_queue.front();
        handle_message(header, payload);
        m_receive_queue.pop();
    }
}

void IPCClient::send_hello(const char* player_name) {
    struct HelloPayload {
        uint32_t protocol_version;
        char player_name[64];
        char bike_model[64];
        char bike_skin[64];
        char rider_model[64];
        char rider_skin[64];
    } payload = {};

    payload.protocol_version = 1;
    strncpy(payload.player_name, player_name, sizeof(payload.player_name) - 1);
    strncpy(payload.bike_model, "default", sizeof(payload.bike_model) - 1);
    strncpy(payload.bike_skin, "default", sizeof(payload.bike_skin) - 1);
    strncpy(payload.rider_model, "default", sizeof(payload.rider_model) - 1);
    strncpy(payload.rider_skin, "default", sizeof(payload.rider_skin) - 1);

    send_message(IPCMessageType::Hello, &payload, sizeof(payload));
}

void IPCClient::send_input(const struct InputState* input) {
    if (!input) return;

    struct InputPayload {
        uint32_t sequence;
        float throttle;
        float brake;
        float steering;
        float clutch;
        uint8_t gear_up;
        uint8_t gear_down;
        uint8_t lean_left;
        uint8_t lean_right;
        uint64_t timestamp;
    } payload = {};

    payload.sequence = m_sequence++;
    payload.throttle = input->throttle;
    payload.brake = input->brake;
    payload.steering = input->steering;
    payload.clutch = input->clutch;
    payload.gear_up = input->gear_up ? 1 : 0;
    payload.gear_down = input->gear_down ? 1 : 0;
    payload.lean_left = input->lean_left ? 1 : 0;
    payload.lean_right = input->lean_right ? 1 : 0;
    payload.timestamp = get_timestamp_ms();

    send_message(IPCMessageType::Input, &payload, sizeof(payload));
}

void IPCClient::send_bike_state(const struct BikeState* state) {
    if (!state) return;
    send_message(IPCMessageType::BikeState, state, sizeof(struct BikeState));
}

void IPCClient::send_rider_state(const struct RiderState* state) {
    if (!state) return;
    send_message(IPCMessageType::RiderState, state, sizeof(struct RiderState));
}

void IPCClient::send_chat(const char* message) {
    if (!message) return;

    struct ChatPayload {
        char message[256];
    } payload = {};

    strncpy(payload.message, message, sizeof(payload.message) - 1);
    send_message(IPCMessageType::Chat, &payload, sizeof(payload));
}

void IPCClient::send_ping() {
    struct PingPayload {
        uint32_t sequence;
        uint64_t timestamp;
    } payload = {};

    payload.sequence = m_sequence++;
    payload.timestamp = get_timestamp_ms();
    m_last_ping_time = payload.timestamp;

    send_message(IPCMessageType::Ping, &payload, sizeof(payload));
}

void IPCClient::request_track(const char* track_name) {
    if (!track_name) return;

    struct TrackRequestPayload {
        char track_name[128];
    } payload = {};

    strncpy(payload.track_name, track_name, sizeof(payload.track_name) - 1);
    send_message(IPCMessageType::RequestTrack, &payload, sizeof(payload));
}

bool IPCClient::create_pipe(const char* pipe_name) {
#ifdef _WIN32
    m_pipe_handle = CreateFileA(
        pipe_name,
        GENERIC_READ | GENERIC_WRITE,
        0,
        NULL,
        OPEN_EXISTING,
        FILE_FLAG_OVERLAPPED,
        NULL
    );

    if (m_pipe_handle == INVALID_HANDLE_VALUE) {
        DWORD error = GetLastError();
        if (error == ERROR_PIPE_BUSY) {
            // Wait for pipe to become available
            if (!WaitNamedPipeA(pipe_name, 5000)) {
                return false;
            }
            // Try again
            m_pipe_handle = CreateFileA(
                pipe_name,
                GENERIC_READ | GENERIC_WRITE,
                0,
                NULL,
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                NULL
            );
        }
        return m_pipe_handle != INVALID_HANDLE_VALUE;
    }

    // Set pipe to non-blocking mode
    DWORD mode = PIPE_READMODE_MESSAGE | PIPE_WAIT;
    SetNamedPipeHandleState(m_pipe_handle, &mode, NULL, NULL);

    return true;
#else
    m_pipe_handle = socket(AF_UNIX, SOCK_STREAM, 0);
    if (m_pipe_handle == -1) {
        return false;
    }

    struct sockaddr_un addr = {};
    addr.sun_family = AF_UNIX;
    strncpy(addr.sun_path, pipe_name, sizeof(addr.sun_path) - 1);

    // Set non-blocking
    int flags = fcntl(m_pipe_handle, F_GETFL, 0);
    fcntl(m_pipe_handle, F_SETFL, flags | O_NONBLOCK);

    if (connect(m_pipe_handle, (struct sockaddr*)&addr, sizeof(addr)) == -1) {
        if (errno != EINPROGRESS) {
            close(m_pipe_handle);
            m_pipe_handle = -1;
            return false;
        }
    }

    return true;
#endif
}

void IPCClient::close_pipe() {
#ifdef _WIN32
    if (m_pipe_handle != INVALID_HANDLE_VALUE) {
        CloseHandle(m_pipe_handle);
        m_pipe_handle = INVALID_HANDLE_VALUE;
    }
#else
    if (m_pipe_handle != -1) {
        close(m_pipe_handle);
        m_pipe_handle = -1;
    }
#endif
}

bool IPCClient::write_pipe(const void* data, size_t size) {
#ifdef _WIN32
    DWORD written = 0;
    BOOL result = WriteFile(m_pipe_handle, data, (DWORD)size, &written, NULL);
    return result && written == size;
#else
    ssize_t written = write(m_pipe_handle, data, size);
    return written == (ssize_t)size;
#endif
}

bool IPCClient::read_pipe(void* data, size_t size, size_t* bytes_read) {
#ifdef _WIN32
    DWORD read = 0;
    BOOL result = ReadFile(m_pipe_handle, data, (DWORD)size, &read, NULL);
    *bytes_read = read;
    return result;
#else
    ssize_t read = read(m_pipe_handle, data, size);
    if (read > 0) {
        *bytes_read = read;
        return true;
    }
    *bytes_read = 0;
    return false;
#endif
}

void IPCClient::send_message(IPCMessageType type, const void* payload, size_t payload_size) {
    if (m_connection_status != 2) return; // Not connected

    std::lock_guard<std::mutex> lock(m_send_mutex);

    IPCMessageHeader header = {};
    header.magic = IPC_MAGIC;
    header.type = static_cast<uint32_t>(type);
    header.sequence = m_sequence++;
    header.payload_size = static_cast<uint32_t>(payload_size);
    header.timestamp = get_timestamp_ms();

    // Write header
    if (!write_pipe(&header, sizeof(header))) {
        return;
    }

    // Write payload
    if (payload_size > 0 && payload) {
        write_pipe(payload, payload_size);
    }
}

bool IPCClient::read_message(IPCMessageHeader* header, std::vector<uint8_t>* payload) {
    size_t bytes_read = 0;

    // Read header
    if (!read_pipe(header, sizeof(IPCMessageHeader), &bytes_read)) {
        return false;
    }

    if (bytes_read != sizeof(IPCMessageHeader)) {
        return false;
    }

    // Validate magic
    if (header->magic != IPC_MAGIC) {
        return false;
    }

    // Read payload
    if (header->payload_size > 0) {
        payload->resize(header->payload_size);
        if (!read_pipe(payload->data(), header->payload_size, &bytes_read)) {
            return false;
        }
        if (bytes_read != header->payload_size) {
            return false;
        }
    } else {
        payload->clear();
    }

    return true;
}

void IPCClient::handle_message(const IPCMessageHeader& header, const std::vector<uint8_t>& payload) {
    IPCMessageType type = static_cast<IPCMessageType>(header.type);

    switch (type) {
        case IPCMessageType::Welcome: {
            // Connection established
            m_connection_status = 2;
            // Parse welcome payload...
            break;
        }
        case IPCMessageType::Rejected: {
            // Connection rejected
            m_connection_status = 0;
            if (on_error) {
                // Parse rejection reason from payload
                on_error("Connection rejected by server");
            }
            break;
        }
        case IPCMessageType::BikeStateUpdate: {
            if (on_bike_states && payload.size() % sizeof(BikeState) == 0) {
                uint32_t count = static_cast<uint32_t>(payload.size() / sizeof(BikeState));
                on_bike_states(reinterpret_cast<const BikeState*>(payload.data()), count);
            }
            break;
        }
        case IPCMessageType::RiderStateUpdate: {
            if (on_rider_states && payload.size() % sizeof(RiderState) == 0) {
                uint32_t count = static_cast<uint32_t>(payload.size() / sizeof(RiderState));
                on_rider_states(reinterpret_cast<const RiderState*>(payload.data()), count);
            }
            break;
        }
        case IPCMessageType::PlayerJoined: {
            if (on_player_joined && payload.size() >= sizeof(PlayerInfo)) {
                on_player_joined(reinterpret_cast<const PlayerInfo*>(payload.data()));
            }
            break;
        }
        case IPCMessageType::PlayerLeft: {
            if (on_player_left && payload.size() >= 16 + 256) { // player_id + reason
                const uint64_t* player_id = reinterpret_cast<const uint64_t*>(payload.data());
                const char* reason = reinterpret_cast<const char*>(payload.data() + 16);
                on_player_left(*player_id, reason);
            }
            break;
        }
        case IPCMessageType::SessionStateChange: {
            if (on_session_state_change && payload.size() >= 8) {
                int state = *reinterpret_cast<const int*>(payload.data());
                uint32_t countdown = *reinterpret_cast<const uint32_t*>(payload.data() + 4);
                on_session_state_change(state, countdown);
            }
            break;
        }
        case IPCMessageType::ChatMessage: {
            if (on_chat_message && payload.size() >= 16 + 64 + 256) {
                const uint64_t* player_id = reinterpret_cast<const uint64_t*>(payload.data());
                const char* player_name = reinterpret_cast<const char*>(payload.data() + 16);
                const char* message = reinterpret_cast<const char*>(payload.data() + 16 + 64);
                on_chat_message(*player_id, player_name, message);
            }
            break;
        }
        case IPCMessageType::Pong: {
            if (payload.size() >= 12) {
                uint64_t server_timestamp = *reinterpret_cast<const uint64_t*>(payload.data() + 4);
                uint64_t now = get_timestamp_ms();
                m_ping = static_cast<uint32_t>(now - m_last_ping_time);
            }
            break;
        }
        case IPCMessageType::Error: {
            if (on_error && !payload.empty()) {
                on_error(reinterpret_cast<const char*>(payload.data()));
            }
            break;
        }
        default:
            break;
    }
}

void IPCClient::connection_thread_main() {
    using namespace std::chrono_literals;

    while (m_running) {
        if (m_connection_status == 1) { // Connecting
            if (create_pipe(m_pipe_name.c_str())) {
                // Connected to launcher, send hello
                send_hello(m_player_name.c_str());
                m_connection_status = 2; // Connected
            } else {
                // Retry after delay
                std::this_thread::sleep_for(1000ms);
                continue;
            }
        } else if (m_connection_status == 2) { // Connected
            // Read messages
            IPCMessageHeader header;
            std::vector<uint8_t> payload;

            if (read_message(&header, &payload)) {
                std::lock_guard<std::mutex> lock(m_receive_mutex);
                m_receive_queue.emplace(header, std::move(payload));
            } else {
                // Connection lost
                close_pipe();
                m_connection_status = 0;
            }

            // Send periodic ping
            uint64_t now = get_timestamp_ms();
            if (now - m_last_ping_time > 5000) {
                send_ping();
            }
        } else { // Disconnected
            std::this_thread::sleep_for(1000ms);
        }
    }
}

void IPCClient::reconnect() {
    close_pipe();
    m_connection_status = 1; // Will trigger reconnect in thread
}

uint64_t IPCClient::get_timestamp_ms() {
    using namespace std::chrono;
    return duration_cast<milliseconds>(system_clock::now().time_since_epoch()).count();
}