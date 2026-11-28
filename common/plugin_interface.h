/**
 * Common Plugin Interface Header
 *
 * This header is shared between the C++ plugin and the Rust launcher/server.
 * It defines the exact memory layout for IPC communication.
 */

#pragma once

#include <cstdint>

// Version
#define MXBIKES_MP_VERSION_MAJOR 0
#define MXBIKES_MP_VERSION_MINOR 1
#define MXBIKES_MP_VERSION_PATCH 0

// Magic numbers
#define MXBIKES_MP_MAGIC 0x4D58424D  // 'MXBM' in little endian
#define MXBIKES_MP_PROTOCOL_VERSION 1

// IPC pipe names
#ifdef _WIN32
    #define MXBIKES_MP_PIPE_PREFIX "\\\\.\\pipe\\mxbikes_mp_"
#else
    #define MXBIKES_MP_PIPE_PREFIX "/tmp/mxbikes_mp_"
#endif

// Maximum sizes
#define MXBIKES_MP_MAX_PLAYERS 64
#define MXBIKES_MP_MAX_PACKET_SIZE 1400
#define MXBIKES_MP_MAX_CHAT_LENGTH 256
#define MXBIKES_MP_MAX_NAME_LENGTH 64
#define MXBIKES_MP_MAX_MODEL_LENGTH 64
#define MXBIKES_MP_MAX_TRACK_NAME_LENGTH 128

// Message types (must match plugin and server)
typedef enum {
    // Client -> Server
    MXBIKES_MP_MSG_HELLO = 1,
    MXBIKES_MP_MSG_INPUT = 2,
    MXBIKES_MP_MSG_BIKE_STATE = 3,
    MXBIKES_MP_MSG_RIDER_STATE = 4,
    MXBIKES_MP_MSG_CHAT = 5,
    MXBIKES_MP_MSG_REQUEST_TRACK = 6,
    MXBIKES_MP_MSG_TRACK_CHUNK = 7,
    MXBIKES_MP_MSG_PING = 8,
    MXBIKES_MP_MSG_READY = 9,
    MXBIKES_MP_MSG_DISCONNECT = 10,

    // Server -> Client
    MXBIKES_MP_MSG_WELCOME = 100,
    MXBIKES_MP_MSG_REJECTED = 101,
    MXBIKES_MP_MSG_SESSION_STATE_CHANGE = 102,
    MXBIKES_MP_MSG_PLAYER_JOINED = 103,
    MXBIKES_MP_MSG_PLAYER_LEFT = 104,
    MXBIKES_MP_MSG_PLAYER_UPDATED = 105,
    MXBIKES_MP_MSG_PLAYER_LIST = 106,
    MXBIKES_MP_MSG_BIKE_STATE_UPDATE = 107,
    MXBIKES_MP_MSG_RIDER_STATE_UPDATE = 108,
    MXBIKES_MP_MSG_CHAT_MESSAGE = 109,
    MXBIKES_MP_MSG_TRACK_DATA = 110,
    MXBIKES_MP_MSG_TRACK_COMPLETE = 111,
    MXBIKES_MP_MSG_PONG = 112,
    MXBIKES_MP_MSG_LAP_TIME = 113,
    MXBIKES_MP_MSG_RACE_RESULTS = 114,
    MXBIKES_MP_MSG_ERROR = 115,
} MxBikesMpMessageType;

// Session states
typedef enum {
    MXBIKES_MP_SESSION_LOBBY = 0,
    MXBIKES_MP_SESSION_LOADING = 1,
    MXBIKES_MP_SESSION_RACING = 2,
    MXBIKES_MP_SESSION_PAUSED = 3,
    MXBIKES_MP_SESSION_FINISHED = 4,
} MxBikesMpSessionState;

// Message header (packed)
#pragma pack(push, 1)
typedef struct {
    uint32_t magic;           // MXBIKES_MP_MAGIC
    uint32_t type;            // MxBikesMpMessageType
    uint32_t sequence;
    uint32_t payload_size;
    uint64_t timestamp;
} MxBikesMpMessageHeader;
#pragma pack(pop)

// UUID (128-bit)
typedef struct {
    uint64_t high;
    uint64_t low;
} MxBikesMpUUID;

// Vector3
typedef struct {
    float x, y, z;
} MxBikesMpVec3;

// Quaternion
typedef struct {
    float x, y, z, w;
} MxBikesMpQuat;

// Transform
typedef struct {
    MxBikesMpVec3 position;
    MxBikesMpQuat rotation;
} MxBikesMpTransform;

// Bike state (packed for network)
#pragma pack(push, 1)
typedef struct {
    MxBikesMpUUID bike_id;
    MxBikesMpUUID player_id;
    MxBikesMpTransform transform;
    MxBikesMpVec3 linear_velocity;
    MxBikesMpVec3 angular_velocity;
    float steering_angle;
    float throttle;
    float brake;
    float clutch;
    int32_t gear;
    float rpm;
    float suspension_compression[2];
    float wheel_speeds[2];
    float lean_angle;
    uint64_t timestamp;
    uint32_t sequence;
} MxBikesMpBikeState;
#pragma pack(pop)

// Rider state
#pragma pack(push, 1)
typedef struct {
    MxBikesMpUUID player_id;
    MxBikesMpTransform transform;
    MxBikesMpQuat head_rotation;
    float body_lean;
    MxBikesMpVec3 left_foot;
    MxBikesMpVec3 right_foot;
    MxBikesMpVec3 left_hand;
    MxBikesMpVec3 right_hand;
    uint64_t timestamp;
    uint32_t sequence;
} MxBikesMpRiderState;
#pragma pack(pop)

// Player info
#pragma pack(push, 1)
typedef struct {
    MxBikesMpUUID player_id;
    char name[MXBIKES_MP_MAX_NAME_LENGTH];
    char bike_model[MXBIKES_MP_MAX_MODEL_LENGTH];
    char bike_skin[MXBIKES_MP_MAX_MODEL_LENGTH];
    char rider_model[MXBIKES_MP_MAX_MODEL_LENGTH];
    char rider_skin[MXBIKES_MP_MAX_MODEL_LENGTH];
    char team[MXBIKES_MP_MAX_NAME_LENGTH];
    uint32_t ping;
    uint8_t is_admin;
    uint8_t is_spectator;
    uint8_t _padding[2];
} MxBikesMpPlayerInfo;
#pragma pack(pop)

// Input state
#pragma pack(push, 1)
typedef struct {
    float throttle;
    float brake;
    float steering;
    float clutch;
    uint8_t gear_up;
    uint8_t gear_down;
    uint8_t lean_left;
    uint8_t lean_right;
    uint8_t _padding[4];
} MxBikesMpInputState;
#pragma pack(pop)

// Payload structures for each message type
#pragma pack(push, 1)
typedef struct {
    uint32_t protocol_version;
    char player_name[MXBIKES_MP_MAX_NAME_LENGTH];
    char password[MXBIKES_MP_MAX_NAME_LENGTH];
    char bike_model[MXBIKES_MP_MAX_MODEL_LENGTH];
    char bike_skin[MXBIKES_MP_MAX_MODEL_LENGTH];
    char rider_model[MXBIKES_MP_MAX_MODEL_LENGTH];
    char rider_skin[MXBIKES_MP_MAX_MODEL_LENGTH];
} MxBikesMpHelloPayload;
#pragma pack(pop)

#pragma pack(push, 1)
typedef struct {
    uint32_t sequence;
    MxBikesMpInputState input;
    uint64_t timestamp;
} MxBikesMpInputPayload;
#pragma pack(pop)

#pragma pack(push, 1)
typedef struct {
    char message[MXBIKES_MP_MAX_CHAT_LENGTH];
} MxBikesMpChatPayload;
#pragma pack(pop)

#pragma pack(push, 1)
typedef struct {
    uint32_t sequence;
    uint64_t timestamp;
} MxBikesMpPingPayload;
#pragma pack(pop)

#pragma pack(push, 1)
typedef struct {
    uint32_t protocol_version;
    MxBikesMpUUID player_id;
    // ServerConfig would follow (variable size)
} MxBikesMpWelcomePayload;
#pragma pack(pop)

#pragma pack(push, 1)
typedef struct {
    char reason[256];
} MxBikesMpRejectedPayload;
#pragma pack(pop)

#pragma pack(push, 1)
typedef struct {
    uint32_t state;  // MxBikesMpSessionState
    uint32_t countdown;
} MxBikesMpSessionStateChangePayload;
#pragma pack(pop)

#pragma pack(push, 1)
typedef struct {
    MxBikesMpUUID player_id;
    char reason[256];
} MxBikesMpPlayerLeftPayload;
#pragma pack(pop)

#pragma pack(push, 1)
typedef struct {
    MxBikesMpUUID player_id;
    char player_name[MXBIKES_MP_MAX_NAME_LENGTH];
    char message[MXBIKES_MP_MAX_CHAT_LENGTH];
} MxBikesMpChatMessagePayload;
#pragma pack(pop)

// Track data
#pragma pack(push, 1)
typedef struct {
    uint32_t chunk_index;
    uint32_t total_chunks;
    char checksum[64];  // SHA256 hex
    // uint8_t data[]; // Flexible array member
} MxBikesMpTrackChunkPayload;
#pragma pack(pop)

// Lap time
#pragma pack(push, 1)
typedef struct {
    MxBikesMpUUID player_id;
    uint32_t lap_number;
    uint32_t total_time;
    uint32_t sector_count;
    // uint32_t sector_times[]; // Flexible array member
} MxBikesMpLapTimePayload;
#pragma pack(pop)

// Race result
#pragma pack(push, 1)
typedef struct {
    MxBikesMpUUID player_id;
    char player_name[MXBIKES_MP_MAX_NAME_LENGTH];
    uint32_t position;
    uint32_t total_time;
    uint32_t best_lap;
    uint32_t laps_completed;
    uint32_t points;
} MxBikesMpRaceResultPayload;
#pragma pack(pop)

// Helper functions for UUID
static inline bool mxbikes_mp_uuid_equal(const MxBikesMpUUID* a, const MxBikesMpUUID* b) {
    return a->high == b->high && a->low == b->low;
}

static inline void mxbikes_mp_uuid_copy(MxBikesMpUUID* dst, const MxBikesMpUUID* src) {
    dst->high = src->high;
    dst->low = src->low;
}

static inline void mxbikes_mp_uuid_generate(MxBikesMpUUID* out) {
    // Simple random UUID generation
    // In production, use proper UUID library
    #ifdef _WIN32
        UUID uuid;
        UuidCreate(&uuid);
        out->high = ((uint64_t)uuid.Data1 << 32) | ((uint64_t)uuid.Data2 << 16) | uuid.Data3;
        out->low = 0;
        for (int i = 0; i < 8; ++i) {
            out->low = (out->low << 8) | uuid.Data4[i];
        }
    #else
        // Linux: read from /dev/urandom
        FILE* f = fopen("/dev/urandom", "rb");
        if (f) {
            fread(out, 1, 16, f);
            fclose(f);
            // Set version 4 bits
            ((uint8_t*)out)[6] = (((uint8_t*)out)[6] & 0x0F) | 0x40;
            ((uint8_t*)out)[8] = (((uint8_t*)out)[8] & 0x3F) | 0x80;
        }
    #endif
}

// Timestamp helper
static inline uint64_t mxbikes_mp_timestamp_ms() {
    #ifdef _WIN32
        FILETIME ft;
        GetSystemTimeAsFileTime(&ft);
        uint64_t tt = ((uint64_t)ft.dwHighDateTime << 32) | ft.dwLowDateTime;
        return (tt - 116444736000000000ULL) / 10000; // Convert to milliseconds
    #else
        struct timespec ts;
        clock_gettime(CLOCK_REALTIME, &ts);
        return (uint64_t)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
    #endif
}