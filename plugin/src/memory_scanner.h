/**
 * Memory Scanner - Pattern scanning and memory reading/writing for MX Bikes
 */

#pragma once

#include <cstdint>
#include <vector>
#include <string>
#include <optional>

#ifdef _WIN32
    #include <windows.h>
    #include <psapi.h>
#else
    #include <sys/mman.h>
    #include <unistd.h>
    #include <link.h>
#endif

class MemoryScanner {
public:
    MemoryScanner();
    ~MemoryScanner();

    bool initialize();

    // Pattern scanning
    uintptr_t find_pattern(const char* pattern);
    uintptr_t find_pattern(uintptr_t start, uintptr_t end, const char* pattern);
    std::vector<uintptr_t> find_all_patterns(const char* pattern);

    // Memory reading
    template<typename T>
    T read(uintptr_t address) const {
        T value{};
        read_bytes(address, reinterpret_cast<uint8_t*>(&value), sizeof(T));
        return value;
    }

    template<typename T>
    void write(uintptr_t address, const T& value) {
        write_bytes(address, reinterpret_cast<const uint8_t*>(&value), sizeof(T));
    }

    void read_bytes(uintptr_t address, uint8_t* buffer, size_t size) const;
    void write_bytes(uintptr_t address, const uint8_t* buffer, size_t size);

    // Typed reads/writes
    float read_float(uintptr_t address) const { return read<float>(address); }
    void write_float(uintptr_t address, float value) { write(address, value); }

    int32_t read_int32(uintptr_t address) const { return read<int32_t>(address); }
    void write_int32(uintptr_t address, int32_t value) { write(address, value); }

    uint8_t read_uint8(uintptr_t address) const { return read<uint8_t>(address); }
    void write_uint8(uintptr_t address, uint8_t value) { write(address, value); }

    uintptr_t read_pointer(uintptr_t address) const { return read<uintptr_t>(address); }
    void write_pointer(uintptr_t address, uintptr_t value) { write(address, value); }

    void read_vector(uintptr_t address, float out[3]) const;
    void write_vector(uintptr_t address, const float vec[3]);

    void read_quaternion(uintptr_t address, float out[4]) const;
    void write_quaternion(uintptr_t address, const float quat[4]);

    // Module information
    uintptr_t get_module_base(const char* module_name) const;
    uintptr_t get_module_size(const char* module_name) const;

    // UUID generation for object identification
    void generate_uuid(uint64_t out[2]) const;

    // Protection manipulation
    bool protect(uintptr_t address, size_t size, uint32_t protection);
    bool unprotect(uintptr_t address, size_t size);

private:
    struct ModuleInfo {
        std::string name;
        uintptr_t base = 0;
        size_t size = 0;
    };

    std::vector<ModuleInfo> m_modules;
    uintptr_t m_main_module_base = 0;
    size_t m_main_module_size = 0;

    void enumerate_modules();
    bool parse_pattern(const char* pattern, std::vector<uint8_t>& bytes, std::vector<bool>& mask);
    uintptr_t scan_memory(uintptr_t start, size_t size, const std::vector<uint8_t>& pattern, const std::vector<bool>& mask);
};