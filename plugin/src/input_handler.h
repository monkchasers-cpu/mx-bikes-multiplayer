/**
 * Input Handler - Captures local player input and applies remote input
 */

#pragma once

#include "plugin_api.h"
#include "memory_scanner.h"

#include <array>

class InputHandler {
public:
    InputHandler(const PluginCallbacks& callbacks, MemoryScanner* memory);
    ~InputHandler();

    void update(float delta_time);

    // Get current input state for sending to server
    void get_input_state(InputState* out_state);

    // Apply input from server (for remote players or reconciliation)
    void apply_input(const InputState& input);

    // Check if specific key is pressed
    bool is_key_pressed(int key_code);

    // Set input override (for AI/replay)
    void set_input_override(const InputState* input);
    void clear_input_override();

private:
    const PluginCallbacks& m_callbacks;
    MemoryScanner* m_memory;

    // Input state
    InputState m_current_input = {};
    InputState m_override_input = {};
    bool m_has_override = false;

    // Key mappings (virtual key codes)
    struct KeyMap {
        int forward = 0x57;      // W
        int backward = 0x53;     // S
        int left = 0x41;         // A
        int right = 0x44;        // D
        int brake = 0x20;        // Space
        int clutch = 0xA0;       // LShift
        int gear_up = 0x45;      // E
        int gear_down = 0x51;    // Q
        int lean_left = 0x5A;    // Z
        int lean_right = 0x43;   // C
    } m_key_map;

    // Game input pointers
    uintptr_t m_input_address = 0;

    void scan_input_keys();
    void read_game_input(InputState& state);
    void write_game_input(const InputState& state);
};