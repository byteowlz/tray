![banner](banner.png)

# tray

A cross-platform system tray application for managing daemonized services like [kokorox](https://github.com/WismutHansen/kokorox), [ears](https://github.com/byteowlz/eaRS), [mmry](https://github.com/byteowlz/mmry), [lst-syncd](https://github.com/WismutHansen/lst), and more.

Works on **macOS**, **Linux**, and **Windows**.

## Features

- System tray icon with status indicators for each service
- Start/stop/restart services from the tray menu
- Multiple start variants per service (e.g., different server modes)
- Automatic periodic status checks
- Auto-detection of installed services
- CLI interface for scripting and automation
- Multiple status detection methods (PID files, port checks, process names, custom commands)
- Cross-platform autostart on login
- Respects XDG environment variables

## Installation

```bash
cargo build --release
cp target/release/tray ~/.cargo/bin/
```

## Usage

### Tray Application

Run without arguments to start the tray icon:

```bash
tray
```

The tray icon will appear in your menu bar with a dropdown showing all configured services and their status.

### CLI Commands

```bash
# List all services
tray list

# Check status of all services
tray status

# Start a service
tray start kokorox

# Stop a service
tray stop ears

# Restart a service
tray restart mmry

# Show config file location
tray config

# Reload configuration (updates running tray)
tray reload
```

### Status Indicators

- `[+]` Running
- `[-]` Stopped
- `[~]` Starting/Stopping
- `[?]` Unknown

## Configuration

Configuration is stored at `~/.config/tray/config.toml`. A default config is created on first run.

### General Settings

```toml
[general]
check_interval = 10  # seconds between status checks
notifications = true # show desktop notifications
```

### Service Configuration

Each service can define multiple ways to check its status:

```toml
[[services]]
name = "kokorox"
display_name = "Kokoro TTS"
start_command = "koko openai --ip 0.0.0.0 --port 3000"
stop_command = "pkill -f 'koko openai'"
check_port = 3000          # Check if port is listening
process_name = "koko"      # Check with pgrep
enabled = true

[[services]]
name = "ears"
display_name = "eaRS Transcription"
start_command = "ears server start"
stop_command = "ears server stop"
pid_file = "$XDG_STATE_HOME/ears/server.pid"  # Check PID file
enabled = true

[[services]]
name = "mmry"
display_name = "Memory Service"
start_command = "mmry service start"
stop_command = "mmry service stop"
status_command = "mmry service status"  # Custom status check
enabled = true
```

### Status Detection Methods

Services can use one or more of these methods:

1. **status_command**: Runs a command and checks exit code (0 = running)
2. **pid_file**: Reads PID from file and checks if process exists
3. **check_port**: Attempts TCP connection to port
4. **process_name**: Uses pgrep to find process by name

Path variables `$XDG_STATE_HOME`, `$XDG_CONFIG_HOME`, `$HOME`, and `~` are automatically expanded.

## Environment

Configuration files follow XDG Base Directory specification when environment variables are set:

- **Config**: `$XDG_CONFIG_HOME/tray/config.toml`

  Fallback when XDG_CONFIG_HOME is not set:
  - **macOS**: `~/Library/Application Support/tray/config.toml`
  - **Linux**: `~/.config/tray/config.toml`
  - **Windows**: `%APPDATA%\tray\config.toml`

- **State**: `$XDG_STATE_HOME/tray/`

  Fallback when XDG_STATE_HOME is not set:
  - **macOS**: `~/Library/Application Support/tray/`
  - **Linux**: `~/.local/state/tray/`
  - **Windows**: `%LOCALAPPDATA%\tray\`

## Autostart

Enable automatic startup on login:

```bash
# Enable autostart
tray autostart enable

# Disable autostart
tray autostart disable

# Check status
tray autostart status
```

Platform-specific implementation:

- **macOS**: Creates a LaunchAgent in `~/Library/LaunchAgents/`
- **Linux**: Creates an XDG autostart entry in `~/.config/autostart/`
- **Windows**: Creates a startup script in the Startup folder

## Default Services

The tray comes pre-configured with these byteowlz services:

| Service   | Description        | Install URL                               |
| --------- | ------------------ | ----------------------------------------- |
| kokorox   | Kokoro TTS server  | <https://github.com/WismutHansen/kokorox> |
| ears      | eaRS Transcription | <https://github.com/byteowlz/eaRS>        |
| mmry      | Memory Service     | <https://github.com/byteowlz/mmry>        |
| lst-syncd | LST Sync Daemon    | <https://github.com/WismutHansen/lst>     |

Services are auto-detected - if a binary isn't installed, the tray shows an "Install..." option that opens the GitHub page.

## License

MIT
