---
title: Configuration, daemon, audio and GameSense
description: config.toml, the daemon, the mixer, Sonar, GameSense and feature flags.
---

## Configuration

Configuration is stored in `~/.config/ssgg/config.toml`:

```toml
default_profile = "default"
debug = false

[gamesense]
enabled = true
bind_address = "127.0.0.1"
port = 27301

[audio]            # feature `audio`
master_volume = 1.0   # 0.0 - 1.0

[audio.channels]
game = 1.0
chat = 1.0

[gui]
theme = "auto"        # auto | light | dark
system_accent = true  # use the OS accent colour (Windows)

[oled]
mode = "off"          # off | monitor | image
page = "auto"         # monitor page: auto cycles through the pages
interval_secs = 1     # seconds between two monitor frames
switch_secs = 5       # seconds per page with page = "auto"
```

## Daemon mode

Run as a background daemon with device control and GameSense server:
```bash
ssgg daemon
```

The daemon will run in the foreground and can be stopped gracefully with Ctrl+C or `systemctl --user stop ssgg.service` when running as a systemd service.

Run as systemd user service:
```bash
systemctl --user daemon-reload
systemctl --user enable --now ssgg.service
journalctl --user -u ssgg.service -f
```

## GameSense server

Start the GameSense HTTP server:
```bash
ssgg server
```

The server runs on port 27301 by default and is compatible with games that support SteelSeries GameSense.

## Audio mixer (feature `audio`)

View audio status:
```bash
ssgg audio status
```

Set volume:
```bash
ssgg audio volume master 75
```

Mute/unmute:
```bash
ssgg audio mute game              # toggles; --state true|false sets it
```

Adjust chat mix:
```bash
ssgg audio chat-mix 25      # -100 to 100
```

## SteelSeries Sonar (feature `sonar`)

The Sonar integration provides direct control over the SteelSeries Sonar audio device through its HTTP API. Sonar must be running for these commands to work.

View Sonar status:
```bash
ssgg sonar status
```

Discover the dynamic Sonar API port:
```bash
ssgg sonar discover
```

List audio devices:
```bash
ssgg sonar devices
```

Set volume for a channel (classic mode):
```bash
ssgg sonar volume master 80
ssgg sonar volume game 100
ssgg sonar volume chat 75
```

Get current mode:
```bash
ssgg sonar mode
```

Control streamer mode volumes:
```bash
# Set monitoring volume
ssgg sonar streamer monitoring master 75
ssgg sonar streamer monitoring game 80

# Set streaming volume
ssgg sonar streamer streaming master 90
```

List available configurations:
```bash
ssgg sonar configs
```

## Feature Flags

- `audio` - Enable audio mixer with PulseAudio/PipeWire support
- `sonar` - Enable SteelSeries Sonar API integration
- `remap` - Enable the evdev key remapper (`ssgg remap run`, Linux only, experimental)
- `desktop` - Build `ssgg-gui`, the Tauri window around the profile editor
- `dev-tools` - Build the developer helper binaries (see below)

By default, no optional features are enabled. The Arch package and the installers build with `desktop`.

Build with audio support:
```bash
cargo build --release --features audio
```

Build with all features:
```bash
cargo build --release --all-features
```

## Helper binaries

The project includes developer and testing utilities:

- `discover_actuation` - Probe actuation firmware commands (`--features dev-tools`)
- `verify_key_mapping` - Check key-mapping frames (`--features dev-tools`)
- `benchmark_fragment`, `benchmark_rgb_alloc`, `benchmark_validation_io` - Timing benchmarks (`--features dev-tools`)
- `sonar_control` - SteelSeries Sonar HTTP API exerciser (requires `sonar` feature)
