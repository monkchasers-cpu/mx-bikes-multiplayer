/**
 * Memory Scanner Implementation
 */

#include "memory_scanner.h"
#include "plugin_api.h"

#include <algorithm>
#include <random>
#include <cstring>

#ifdef _WIN32
    #include <windows.h>
    #include <psapi.h>
    #pragma comment(lib, "psapi.lib")
#else
    #include <sys/mman.h>
    #include <unistd.h>
    #include <link.h>
    #include <dlfcn.h>
    #include <fstream>
    <sstream>
#endif

MemoryScanner::MemoryScanner() {
}

MemoryScanner::~MemoryScanner() {
}

bool MemoryScanner::initialize() {
    enumerate_modules();

    // Find main module (mxbikes.exe)
    for (const auto& mod : m_modules) {
        if (mod.name.find("mxbikes") != std::string::npos ||
            mod.name.find("MX Bikes") != std::string::npos) {
            m_main_module_base = mod.base;
            m_main_module_size = mod.size;
            break;
        }
    }

    // Fallback to first module
    if (!m_main_module_base && !m_modules.empty()) {
        m_main_module_base = m_modules[0].base;
        m_main_module_size = m_modules[0].size;
    }

    return m_main_module_base != 0;
}

void MemoryScanner::enumerate_modules() {
    m_modules.clear();

#ifdef _WIN32
    HANDLE process = GetCurrentProcess();
    HMODULE modules[1024];
    DWORD needed;

    if (EnumProcessModules(process, modules, sizeof(modules), &needed)) {
        for (size_t i = 0; i < needed / sizeof(HMODULE); ++i) {
            char name[MAX_PATH];
            if (GetModuleBaseNameA(process, modules[i], name, MAX_PATH)) {
                MODULEINFO info;
                if (GetModuleInformation(process, modules[i], &info, sizeof(info))) {
                    ModuleInfo mod;
                    mod.name = name;
                    mod.base = reinterpret_cast<uintptr_t>(modules[i]);
                    mod.size = info.SizeOfImage;
                    m_modules.push_back(mod);
                }
            }
        }
    }
#else
    // Linux: parse /proc/self/maps
    std::ifstream maps("/proc/self/maps");
    std::string line;
    while (std::getline(maps, line)) {
        std::istringstream iss(line);
        uintptr_t start, end;
        char perms[5];
        uint64_t offset;
        int dev_major, dev_minor;
        uint64_t inode;
        char path[1024];

        if (iss >> std::hex >> start >> end >> perms >> offset >> dev_major >> dev_minor >> inode) {
            iss >> path;
            if (path[0] != '[' && (perms[0] == 'r' || perms[1] == 'w' || perms[2] == 'x')) {
                ModuleInfo mod;
                mod.name = path;
                mod.base = start;
                mod.size = end - start;
                m_modules.push_back(mod);
            }
        }
    }
#endif
}

bool MemoryScanner::parse_pattern(const char* pattern, std::vector<uint8_t>& bytes, std::vector<bool>& mask) {
    bytes.clear();
    mask.clear();

    const char* p = pattern;
    while (*p) {
        // Skip whitespace
        while (*p == ' ') ++p;
        if (!*p) break;

        // Check for wildcard
        if (*p == '?') {
            bytes.push_back(0);
            mask.push_back(false);
            ++p;
            if (*p == '?') ++p; // Skip second ? if present
        } else {
            // Parse hex byte
            char byte_str[3] = { p[0], p[1], 0 };
            bytes.push_back(static_cast<uint8_t>(strtoul(byte_str, nullptr, 16)));
            mask.push_back(true);
            p += 2;
        }
    }

    return !bytes.empty();
}

uintptr_t MemoryScanner::scan_memory(uintptr_t start, size_t size, const std::vector<uint8_t>& pattern, const std::vector<bool>& mask) {
    if (pattern.empty() || size < pattern.size()) return 0;

    // Read memory region
    std::vector<uint8_t> buffer(size);
    read_bytes(start, buffer.data(), size);

    // Search
    for (size_t i = 0; i <= size - pattern.size(); ++i) {
        bool match = true;
        for (size_t j = 0; j < pattern.size(); ++j) {
            if (mask[j] && buffer[i + j] != pattern[j]) {
                match = false;
                break;
            }
        }
        if (match) {
            return start + i;
        }
    }

    return 0;
}

uintptr_t MemoryScanner::find_pattern(const char* pattern) {
    return find_pattern(m_main_module_base, m_main_module_size, pattern);
}

uintptr_t MemoryScanner::find_pattern(uintptr_t start, uintptr_t end, const char* pattern) {
    std::vector<uint8_t> pattern_bytes;
    std::vector<bool> mask;

    if (!parse_pattern(pattern, pattern_bytes, mask)) {
        return 0;
    }

    size_t size = end - start;
    return scan_memory(start, size, pattern_bytes, mask);
}

std::vector<uintptr_t> MemoryScanner::find_all_patterns(const char* pattern) {
    std::vector<uintptr_t> results;
    std::vector<uint8_t> pattern_bytes;
    std::vector<bool> mask;

    if (!parse_pattern(pattern, pattern_bytes, mask)) {
        return results;
    }

    // Scan all readable modules
    for (const auto& mod : m_modules) {
        uintptr_t addr = scan_memory(mod.base, mod.size, pattern_bytes, mask);
        while (addr) {
            results.push_back(addr);
            // Continue scanning after this match
            addr = scan_memory(addr + 1, mod.base + mod.size - addr - 1, pattern_bytes, mask);
        }
    }

    return results;
}

void MemoryScanner::read_bytes(uintptr_t address, uint8_t* buffer, size_t size) const {
#ifdef _WIN32
    SIZE_T bytes_read;
    ReadProcessMemory(GetCurrentProcess(), reinterpret_cast<LPCVOID>(address), buffer, size, &bytes_read);
#else
    // On Linux, we can directly memcpy since we're in the same process
    memcpy(buffer, reinterpret_cast<const void*>(address), size);
#endif
}

void MemoryScanner::write_bytes(uintptr_t address, const uint8_t* buffer, size_t size) {
    // Unprotect memory
    unprotect(address, size);

#ifdef _WIN32
    SIZE_T bytes_written;
    WriteProcessMemory(GetCurrentProcess(), reinterpret_cast<LPVOID>(address), buffer, size, &bytes_written);
#else
    memcpy(reinterpret_cast<void*>(address), buffer, size);
#endif

    // Restore protection (would need to track original protection)
}

bool MemoryScanner::protect(uintptr_t address, size_t size, uint32_t protection) {
#ifdef _WIN32
    DWORD old_protect;
    return VirtualProtect(reinterpret_cast<LPVOID>(address), size, protection, &old_protect);
#else
    return mprotect(reinterpret_cast<void*>(address & ~(sysconf(_SC_PAGE_SIZE) - 1)), size, protection) == 0;
#endif
}

bool MemoryScanner::unprotect(uintptr_t address, size_t size) {
    return protect(address, size,
#ifdef _WIN32
        PAGE_EXECUTE_READWRITE
#else
        PROT_READ | PROT_WRITE | PROT_EXEC
#endif
    );
}

void MemoryScanner::read_vector(uintptr_t address, float out[3]) const {
    read_bytes(address, reinterpret_cast<uint8_t*>(out), 12);
}

void MemoryScanner::write_vector(uintptr_t address, const float vec[3]) {
    write_bytes(address, reinterpret_cast<const uint8_t*>(vec), 12);
}

void MemoryScanner::read_quaternion(uintptr_t address, float out[4]) const {
    read_bytes(address, reinterpret_cast<uint8_t*>(out), 16);
}

void MemoryScanner::write_quaternion(uintptr_t address, const float quat[4]) {
    write_bytes(address, reinterpret_cast<const uint8_t*>(quat), 16);
}

uintptr_t MemoryScanner::get_module_base(const char* module_name) const {
    for (const auto& mod : m_modules) {
        if (mod.name.find(module_name) != std::string::npos) {
            return mod.base;
        }
    }
    return 0;
}

uintptr_t MemoryScanner::get_module_size(const char* module_name) const {
    for (const auto& mod : m_modules) {
        if (mod.name.find(module_name) != std::string::npos) {
            return mod.size;
        }
    }
    return 0;
}

void MemoryScanner::generate_uuid(uint64_t out[2]) const {
    // Generate a UUID based on address and random data
    std::random_device rd;
    std::mt19937_64 gen(rd());
    out[0] = gen();
    out[1] = gen();

    // Set version (4) and variant bits
    uint8_t* bytes = reinterpret_cast<uint8_t*>(out);
    bytes[6] = (bytes[6] & 0x0F) | 0x40; // Version 4
    bytes[8] = (bytes[8] & 0x3F) | 0x80; // Variant 10
}