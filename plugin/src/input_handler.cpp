/**
 * Input Handler Implementation
 */

#include "input_handler.h"
#include "plugin_api.h"

#ifdef _WIN32
    #include <windows.h>
#endif

InputHandler::InputHandler(const PluginCallbacks& callbacks, MemoryScanner* memory)
    : m_callbacks(callbacks)
    , m_memory(memory) {

    // Find game input structure
    if (m_memory) {
        m_input_address = m_memory->find_pattern("48 8D 0D ? ? ? ? 48 8B 01 48 85 C0 74 ? 48 8B 08");
        if (m_input_address) {
            m_input_address = m_memory->read_pointer(m_input_address + 3);
        }
    }

    scan_input_keys();
}

InputHandler::~InputHandler() {
}

void InputHandler::update(float delta_time) {
    InputState input = {};

    if (m_has_override) {
        input = m_override_input;
    } else {
        read_game_input(input);
    }

    m_current_input = input;
}

void InputHandler::get_input_state(InputState* out_state) {
    *out_state = m_current_input;
}

void InputHandler::apply_input(const InputState& input) {
    if (m_callbacks.apply_input) {
        m_callbacks.apply_input(&input);
    }
    write_game_input(input);
}

bool InputHandler::is_key_pressed(int key_code) {
#ifdef _WIN32
    return (GetAsyncKeyState(key_code) & 0x8000) != 0;
#else
    // Linux implementation would use X11 or similar
    return false;
#endif
}

void InputHandler::set_input_override(const InputState* input) {
    if (input) {
        m_override_input = *input;
        m_has_override = true;
    }
}

void InputHandler::clear_input_override() {
    m_has_override = false;
}

void InputHandler::scan_input_keys() {
    // Could read key bindings from game config
    // For now, use defaults
}

void InputHandler::read_game_input(InputState& state) {
    // Read from game's input structure
    if (m_input_address && m_memory) {
        state.throttle = m_memory->read_float(m_input_address);
        state.brake = m_memory->read_float(m_input_address + 0x4);
        state.steering = m_memory->read_float(m_input_address + 0x8);
        state.clutch = m_memory->read_float(m_input_address + 0xC);
        state.gear_up = m_memory->read_uint8(m_input_address + 0x10) != 0;
        state.gear_down = m_memory->read_uint8(m_input_address + 0x11) != 0;
        state.lean_left = m_memory->read_uint8(m_input_address + 0x12) != 0;
        state.lean_right = m_memory->read_uint8(m_input_address + 0x13) != 0;
    } else {
        // Fallback: read from keyboard directly
        state.throttle = is_key_pressed(m_key_map.forward) ? 1.0f : 0.0f;
        state.brake = is_key_pressed(m_key_map.brake) ? 1.0f : 0.0f;
        state.steering = 0.0f;
        if (is_key_pressed(m_key_map.left)) state.steering -= 1.0f;
        if (is_key_pressed(m_key_map.right)) state.steering += 1.0f;
        state.clutch = is_key_pressed(m_key_map.clutch) ? 1.0f : 0.0f;
        state.gear_up = is_key_pressed(m_key_map.gear_up);
        state.gear_down = is_key_pressed(m_key_map.gear_down);
        state.lean_left = is_key_pressed(m_key_map.lean_left);
        state.lean_right = is_key_pressed(m_key_map.lean_right);
    }
}

void InputHandler::write_game_input(const InputState& state) {
    // Write to game's input structure
    if (m_input_address && m_memory) {
        m_memory->write_float(m_input_address, state.throttle);
        m_memory->write_float(m_input_address + 0x4, state.brake);
        m_memory->write_float(m_input_address + 0x8, state.steering);
        m_memory->write_float(m_input_address + 0xC, state.clutch);
        m_memory->write_uint8(m_input_address + 0x10, state.gear_up ? 1 : 0);
        m_memory->write_uint8(m_input_address + 0x11, state.gear_down ? 1 : 0);
        m_memory->write_uint8(m_input_address + 0x12, state.lean_left ? 1 : 0);
        m_memory->write_uint8(m_input_address + 0x13, state.lean_right ? 1 : 0);
    }
}