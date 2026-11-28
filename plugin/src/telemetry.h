/**
 * Telemetry - Collects and sends game telemetry data
 */

#pragma once

#include "plugin_api.h"
#include "ipc_client.h"
#include "memory_scanner.h"

#include <chrono>

class Telemetry {
public:
    Telemetry(IPCClient* ipc, MemoryScanner* memory);
    ~Telemetry();

    void update(float delta_time);

    void on_lap_complete(uint32_t lap_number, uint32_t lap_time, const uint32_t* sector_times, uint32_t sector_count);
    void on_crash();
    void on_checkpoint(uint32_t checkpoint_index);

private:
    IPCClient* m_ipc;
    MemoryScanner* m_memory;

    struct TelemetryData {
        float speed = 0.0f;
        float rpm = 0.0f;
        int32_t gear = 1;
        float throttle = 0.0f;
        float brake = 0.0f;
        float lean_angle = 0.0f;
        float suspension_front = 0.0f;
        float suspension_rear = 0.0f;
        float wheel_speed_front = 0.0f;
        float wheel_speed_rear = 0.0f;
        float g_force_lateral = 0.0f;
        float g_force_longitudinal = 0.0f;
    };

    TelemetryData m_last_data;
    std::chrono::steady_clock::time_point m_last_send;
    float m_send_interval = 0.1f; // 10 Hz

    void collect_telemetry(TelemetryData& data);
    void send_telemetry(const TelemetryData& data);
};