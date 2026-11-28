# MX Bikes Multiplayer

An external multiplayer mod for MX Bikes, inspired by BeamMP for BeamNG.drive. This mod enables multiplayer racing over the internet using a dedicated server architecture with a hybrid Rust/C++ codebase.

## 🎮 Features

- **External Launcher** - Modern GUI built with egui/eframe for server browsing and game launching
- **Dedicated Server** - Authoritative server with physics simulation, session management, and track distribution
- **Game Plugin (.dlo)** - Native C++ plugin loaded by MX Bikes for memory scanning, hooking, and IPC
- **Named Pipe IPC** - Low-latency communication between plugin and launcher/server
- **UDP Networking** - Custom binary protocol with bincode serialization, compression (LZ4), and encryption stubs
- **Server-Authoritative Physics** - Client prediction with server reconciliation
- **Track Distribution** - Chunked download with SHA256 verification
- **Admin System** - Kick, ban, mute, teleport, track change, and more
- **Session Management** - Lobby → Loading → Racing → Finished lifecycle

## 🏗️ Architecture

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                            MX Bikes Multiplayer                              │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                                              │
│  ┌──────────────┐     ┌──────────────┐     ┌──────────────┐                │
│  │   Launcher   │────▶│    Server    │◀───▶│    Plugin    │                │
│  │  (Rust/egui) │     │   (Rust)     │     │  (C++/.dlo)  │                │
│  └──────┬───────┘     └──────┬───────┘     └──────┬───────┘                │
│         │                    │                    │                         │
│         │   Named Pipe IPC   │                    │                         │
│         │◀───────────────────┤                    │                         │
│         │                    │   UDP Networking   │                         │
│         │                    │◀───────────────────┤                         │
│         │                    │                    │                         │
│  ┌──────▼───────┐     ┌──────▼───────┐     ┌──────▼───────┐                │
│  │ Master Server│     │ Session Mgr  │     │ Memory Scan  │                │
│  │ (HTTP/REST)  │     │ Physics Sync │     │ Hook Manager │                │
│  │ Server List  │     │ Track Dist.  │     │ Bike/Rider   │                │
│  └──────────────┘     │ Admin Cmds   │     │ Sync & Input │                │
│                       └──────────────┘     └──────────────┘                │
│                                                                              │
└─────────────────────────────────────────────────────────────────────────────┘
```

### Data Flow

```
Player Input          Server Physics          Remote Bike States
┌──────────┐         ┌──────────────┐         ┌──────────────────┐
│  Plugin  │         │    Server    │         │     Plugin       │
│  reads   │         │  receives    │         │  receives via    │
│  local   │──────▶  │  input,      │──────▶  │  IPC,            │
│  bike    │  UDP    │  simulates,  │  UDP    │  interpolates    │
│  state   │         │  sends back  │         │  remote bikes    │
└──────────┘         └──────────────┘         └──────────────────┘
```

### Components

| Component | Language | Purpose |
|-----------|----------|---------|
| `shared` | Rust | Core types, protocol, serialization |
| `server` | Rust | Dedicated server with physics, sessions, admin |
| `launcher` | Rust | GUI launcher with server browser, settings |
| `plugin` | C++ | MX Bikes .dlo plugin for game integration |
| `common` | C | Shared C header for IPC protocol |

## 📋 Requirements

- **MX Bikes** (Steam version) installed at `E:\SteamLibrary\steamapps\common\MX Bikes` (or custom path)
- **Windows 10/11** (64-bit)
- **Visual Studio 2022** with C++ workload (for plugin)
- **Rust 1.80+** (for server/launcher)
- **CMake 3.20+** (for plugin build)

## 🚀 Quick Start

### 1. Build Everything

```powershell
# Build C++ plugin
cd plugin
cmake -B build
cmake --build build --config Release

# Build Rust workspace (server + launcher)
cd ..
cargo build --release --workspace
```

### 2. Install Plugin

Copy the built plugin to your MX Bikes installation:

```powershell
# From project root
copy plugin\build\bin\Release\mxbikes_mp.dlo "E:\SteamLibrary\steamapps\common\MX Bikes\plugins\"
```

### 3. Start Server

```powershell
# From project root
.\target\release\mxbikes-server.exe --name "My Server" --port 27015 --max-players 16
```

### 4. Launch Game

```powershell
# From project root
.\target\release\mxbikes-launcher.exe
```

Or connect directly:
```powershell
.\target\release\mxbikes-launcher.exe --connect 127.0.0.1:27015 --name "PlayerName"
```

## 🎯 Detailed Installation

### Prerequisites Setup

1. **Install Rust**: https://rustup.rs/
2. **Install CMake**: https://cmake.org/download/ (or `winget install Kitware.CMake`)
3. **Install Visual Studio 2022 Community**: https://visualstudio.microsoft.com/
   - Select "Desktop development with C++" workload
4. **Clone repository**:
   ```powershell
   git clone https://github.com/monkchasers-cpu/mx-bikes-multiplayer.git
   cd mx-bikes-multiplayer
   ```

### Build Plugin (C++)

```powershell
cd plugin
cmake -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release
# Output: plugin/build/bin/Release/mxbikes_mp.dlo
```

### Build Server & Launcher (Rust)

```powershell
cargo build --release --workspace
# Output:
# target/release/mxbikes-server.exe
# target/release/mxbikes-launcher.exe
```

### Configure MX Bikes Path

1. Run the launcher once to generate config
2. Edit `launcher_settings.toml` in `%APPDATA%\MX Bikes Multiplayer\`:
   ```toml
   mx_bikes_path = "E:\\SteamLibrary\\steamapps\\common\\MX Bikes"
   ```

### Install Plugin

```powershell
# Automatic (launcher can do this)
# Or manual:
copy target\release\mxbikes_mp.dlo "E:\SteamLibrary\steamapps\common\MX Bikes\plugins\"
```

## 🌐 Running a Server

### Command Line Options

```powershell
mxbikes-server.exe [OPTIONS]

Options:
  -c, --config <FILE>       Config file path
  -p, --port <PORT>         UDP port to listen on [default: 27015]
  -n, --name <NAME>         Server name
  -m, --max-players <N>     Maximum players [default: 16]
  -t, --track <NAME>        Default track
  --tick-rate <HZ>          Physics tick rate [default: 60]
  --no-master               Don't register with master server
```

### Admin Commands (in-game chat)

| Command | Description |
|---------|-------------|
| `/kick <player> [reason]` | Kick a player |
| `/ban <player> [reason]` | Ban a player |
| `/unban <player>` | Unban a player |
| `/mute <player> [duration]` | Mute a player |
| `/unmute <player>` | Unmute a player |
| `/tp <player> <target>` | Teleport player to target |
| `/settrack <track>` | Change track |
| `/restart` | Restart current race |
| `/shutdown [seconds] [reason]` | Shutdown server |
| `/say <message>` | Send server message |
| `/players` | List connected players |
| `/info` | Show server info |
| `/help` | Show help |

### Server Config File

Create `server_config.toml`:

```toml
name = "MX Bikes Multiplayer Server"
port = 27015
max_players = 32
tick_rate = 60
max_ping = 200
password = ""  # Optional

[track]
name = "Default Track"
author = "Track Author"
version = "1.0"
checksum = "sha256..."
max_players = 32
```

## 🎮 Using the Launcher

### Main Window Tabs

1. **Servers** - Browse master server list, filter by name/ping/players
2. **Direct Connect** - Enter IP:port manually
3. **Settings** - Configure MX Bikes path, graphics, network, audio, keybindings
4. **Profile** - Set player name, view stats

### Launching the Game

1. Select a server from the list
2. Click "Join" or "Connect"
3. Launcher will:
   - Copy plugin to MX Bikes plugins folder
   - Start MX Bikes with plugin loaded
   - Establish IPC connection
   - Send server connection info to plugin

### Headless Mode (for testing)

```powershell
mxbikes-launcher.exe --headless --connect 127.0.0.1:27015 --name "TestBot"
```

## 🔧 Development

### Project Structure

```
mx-bikes-multiplayer/
├── Cargo.toml              # Workspace root
├── common/
│   └── plugin_interface.h  # Shared C header for IPC
├── launcher/               # Rust GUI launcher
│   ├── Cargo.toml
│   └── src/
│       ├── main.rs
│       ├── ui.rs
│       ├── client.rs
│       ├── game_launcher.rs
│       ├── master_server.rs
│       └── settings.rs
├── plugin/                 # C++ MX Bikes plugin
│   ├── CMakeLists.txt
│   ├── include/
│   │   ├── plugin_api.h
│   │   └── utils.h
│   └── src/
│       ├── plugin_main.cpp
│       ├── ipc_client.cpp
│       ├── bike_sync.cpp
│       ├── rider_sync.cpp
│       ├── input_handler.cpp
│       ├── hook_manager.cpp
│       ├── memory_scanner.cpp
│       └── telemetry.cpp
├── server/                 # Rust dedicated server
│   ├── Cargo.toml
│   └── src/
│       ├── main.rs
│       ├── server.rs
│       ├── session.rs
│       ├── player.rs
│       ├── track.rs
│       ├── physics.rs
│       └── admin.rs
└── shared/                 # Shared Rust types & protocol
    ├── Cargo.toml
    └── src/
        ├── lib.rs
        ├── types.rs
        ├── protocol.rs
        └── serialization.rs
```

### Adding New Protocol Messages

1. Add to `shared/src/protocol.rs`:
   - Add variant to `ClientMessage` or `ServerMessage`
   - Derive `Encode`, `Decode`, `Serialize`, `Deserialize`
2. Update `common/plugin_interface.h` with matching struct
3. Handle in server (`server/src/`) and plugin (`plugin/src/ipc_client.cpp`)

### Memory Scanning

The plugin uses pattern scanning to find game structures. Update patterns in:
- `plugin/src/memory_scanner.cpp` - `find_pattern()` calls
- `plugin/src/hook_manager.cpp` - Hook installation patterns

Patterns are specific to MX Bikes version (tested on beta21).

## 📡 Network Protocol

### Packet Format

```
┌────────────────────────────────────────────────────────────┐
│                    Packet Header (32 bytes)                │
├──────┬──────────┬──────────┬──────────┬──────────┬────────┤
│Magic │ Version  │ Sequence │Timestamp │PayloadSz │ Flags  │
│(4B)  │  (4B)    │  (4B)    │  (8B)    │  (4B)    │ (2B)   │
└──────┴──────────┴──────────┴──────────┴──────────┴────────┘
┌────────────────────────────────────────────────────────────┐
│                    Payload (variable)                      │
└────────────────────────────────────────────────────────────┘
```

- **Magic**: `0x4D58424D` ("MXBM" little-endian)
- **Flags**: Reliable, Ordered, Fragmented, Compressed, Encrypted, Heartbeat, Control
- **Serialization**: bincode 2.0 with big-endian, fixed-int encoding
- **Compression**: LZ4 (optional, for large payloads like track data)

### Channels

| ID | Name | Reliable | Ordered | Purpose |
|----|------|----------|---------|---------|
| 0 | Control | ✓ | ✓ | Handshake, admin, chat |
| 1 | State | ✗ | ✗ | Bike/rider position (latest only) |
| 2 | Input | ✗ | ✗ | Player input (latest only) |
| 3 | Track | ✓ | ✓ | Track download chunks |
| 4 | Voice | ✗ | ✗ | Voice chat (future) |
| 5 | Events | ✓ | ✓ | Lap times, race events |

## 🛠️ Troubleshooting

### Plugin Not Loading
- Ensure `.dlo` is in MX Bikes `plugins/` folder
- Check MX Bikes log for plugin load errors
- Verify Visual C++ Redistributable is installed

### Connection Failed
- Check firewall allows UDP port 27015
- Verify server is running (`mxbikes-server.exe`)
- Check launcher shows "Connected" status

### High Ping / Desync
- Reduce `tick_rate` on server (default 60)
- Check `max_ping` setting
- Ensure stable network connection

### Build Errors
- **C++**: Ensure Visual Studio 2022 + Windows SDK 10.0.26100+
- **Rust**: Run `rustup update` and `cargo clean`

## 📄 License

MIT License - see [LICENSE](LICENSE) for details.

## 🤝 Contributing

1. Fork the repository
2. Create feature branch (`git checkout -b feature/amazing-feature`)
3. Commit changes (`git commit -m 'Add amazing feature'`)
4. Push to branch (`git push origin feature/amazing-feature`)
5. Open a Pull Request

## 🙏 Acknowledgments

- **BeamMP** - Inspiration for external multiplayer architecture
- **MX Bikes** - By PiBoSo for the amazing sim
- **Rust Community** - For excellent networking crates
- **Dear ImGui / egui** - For the launcher UI

## 📞 Support

- **Issues**: https://github.com/monkchasers-cpu/mx-bikes-multiplayer/issues
- **Discussions**: https://github.com/monkchasers-cpu/mx-bikes-multiplayer/discussions

---

**Status**: Early Alpha - Expect bugs and breaking changes. Not ready for production use.