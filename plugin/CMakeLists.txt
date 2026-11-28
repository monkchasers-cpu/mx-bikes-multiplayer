cmake_minimum_required(VERSION 3.20)
project(mxbikes_mp_plugin LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

# Platform-specific settings
if(WIN32)
    set(CMAKE_WINDOWS_EXPORT_ALL_SYMBOLS ON)
    set(CMAKE_SHARED_MODULE_PREFIX "")
    set(CMAKE_SHARED_MODULE_SUFFIX ".dlo")
    add_compile_definitions(WIN32_LEAN_AND_MEAN NOMINMAX _CRT_SECURE_NO_WARNINGS)
    add_link_options(/DLL /EXPORT:PluginInit /EXPORT:PluginShutdown /EXPORT:PluginUpdate /EXPORT:GetPluginInfo)
elseif(UNIX)
    set(CMAKE_SHARED_MODULE_PREFIX "")
    set(CMAKE_SHARED_MODULE_SUFFIX ".dlo")
    add_compile_definitions(_GNU_SOURCE)
    add_link_options(-shared -fPIC)
endif()

# Output directory
set(CMAKE_RUNTIME_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR}/bin)
set(CMAKE_LIBRARY_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR}/bin)
set(CMAKE_ARCHIVE_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR}/bin)

# Include directories
include_directories(${CMAKE_CURRENT_SOURCE_DIR}/include)
include_directories(${CMAKE_CURRENT_SOURCE_DIR}/src)

# Source files
set(PLUGIN_SOURCES
    src/plugin_main.cpp
    src/ipc_client.cpp
    src/bike_sync.cpp
    src/rider_sync.cpp
    src/input_handler.cpp
    src/telemetry.cpp
    src/hook_manager.cpp
    src/memory_scanner.cpp
)

add_library(mxbikes_mp MODULE ${PLUGIN_SOURCES})

# Link libraries
if(WIN32)
    target_link_libraries(mxbikes_mp ws2_32 iphlpapi)
endif()

# Install
install(TARGETS mxbikes_mp DESTINATION plugins)

# Build plugin info header
configure_file(${CMAKE_CURRENT_SOURCE_DIR}/include/plugin_version.h.in
               ${CMAKE_CURRENT_BINARY_DIR}/include/plugin_version.h)