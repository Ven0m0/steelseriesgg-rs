# steelseriesgg-rs – SteelSeries GG for Linux

[![License](https://img.shields.io/badge/license-MIT-blue?style=flat-square)](LICENSE)
[![Rust](https://img.shields.io/badge/dynamic/toml?url=https%3A%2F%2Fraw.githubusercontent.com%2FVen0m0%2Fsteelseriesgg-rs%2Fmain%2FCargo.toml&query=%24.package%5B%27rust-version%27%5D&label=rust&color=orange&style=flat-square)](https://www.rust-lang.org/)
![GitHub repo size](https://img.shields.io/github/repo-size/Ven0m0/steelseriesgg-rs)

Open-source [SteelSeries GG](https://steelseries.com/gg/engine) replacement for Linux, with Windows builds. Control
SteelSeries keyboards, mice and headsets from the `ssgg` CLI or the `ssgg-gui` profile editor: RGB lighting, key
actuation, key mappings, on-board profiles, the keyboard OLED, a GameSense-compatible server, and (optional)
audio/Sonar integration.

Protocol support is reverse-engineered. Each device and command carries its test status (confirmed on hardware, or
`EXPERIMENTAL`); nothing marked experimental has been promised to work on your model.

## Quickstart

Install a release package (see [Installation](#installation)), then:

```bash
ssgg devices                 # list connected SteelSeries devices
ssgg rgb color "#ff5500"     # set a static colour
ssgg-gui                     # open the profile editor (deb, AppImage, MSI, Arch package)
```

Linux needs the udev rule first, or no device opens (the deb and Arch packages install it; see
[Device permissions](#device-permissions-udev)). To run the daemon as a user service:

```bash
systemctl --user daemon-reload
systemctl --user enable --now ssgg.service
```

Building from source instead: `cargo build --release --locked`, then `./target/release/ssgg devices`.

## Features

- **RGB lighting**: static colour, brightness, breathing, spectrum, wave, per-key colours, per-zone colours on the
  legacy Apex, off. Direct-mode keyboards render effects per key at 25 fps
- **Profile editor** (`ssgg-gui`): native window with tray icon and optional autostart; Lighting, Keyboard,
  Mouse, Headset and OLED pages and a Settings page (theme, accent colour)
- **Keyboard settings** (Apex Pro TKL 2023 and siblings): per-key actuation, Rapid Trigger, Rapid Tap, Key Guard,
  key remapping, on-board profile slots read, edit and write (`ssgg actuation`, `ssgg keymap`, `ssgg onboard`)
- **OLED**: system monitor pages (CPU, GPU, memory), pictures and GIFs, GameSense screen events
- **Mice** (`ssgg mouse`): DPI and DPI stages, polling rate, colour, on-board save (Rival 600)
- **Headsets** (`ssgg headset`): battery, sidetone, mic volume, auto-off, ChatMix (Arctis Nova 7 family)
- **Key remapper** (`ssgg remap`, Linux, feature `remap`): remap a key to a key or chord
- **GameSense server**: HTTP API compatible with SteelSeries GameSense, including per-key context colours, bitmaps
  and persistent bindings
- **Profiles**: save/load device configurations
- **Daemon mode**: background service with animations, GameSense overlays, hot-plug handling and retry of devices
  that failed to open
- **Audio mixer** (feature `audio`): PulseAudio/PipeWire per-channel volume, mute and ChatMix (Linux)
- **Sonar API** (feature `sonar`): control SteelSeries Sonar via HTTP (Sonar must be running)
- **Installers**: Arch package, deb, AppImage and MSI, each with `ssgg` and `ssgg-gui`

## Supported Devices

### Keyboards
- Apex Pro TKL 2023 wired (`0x1628`): confirmed on hardware (Windows; Linux untested)
- Apex Pro (2024) (`0x1640`): lighting confirmed on hardware (Linux, 2026-11-02; ISO-DE only)
- Apex Pro TKL (2024) wired (`0x1642`): solid colour confirmed on hardware (Linux, 2026-12-12; ISO-DE only)
- Apex 5 (2024) (`0x1650`): lighting frame confirmed by a user report (Linux, 2026-11-15; US), ssgg's own frame not yet replayed
- Apex (legacy 5-zone, `0x1202`): solid colour, five zone colours (`ssgg rgb zones`) and brightness confirmed on
  hardware (Linux, 2026-12-14)
- Apex Pro TKL 2023 wireless (`0x1630`): experimental, pending hardware confirmation
- Apex 3 / Apex 3 TKL
- Apex 5
- Apex 7 / Apex 7 TKL
- Experimental, never run on hardware (community-fork protocol data): legacy Apex siblings `0x1204`, `0x1206`,
  `0x1208`, `0x120A`, Apex 9 TKL / Mini, Apex M750 (solid colour only),
  Apex 5 / Apex 7 TKL / Apex Pro TKL lighting

### Mice (`ssgg mouse`)
- Rival 3 Gen 2 (wired, `0x1870`), tested on hardware (Linux, 2026-11-17/18; Windows untested): DPI, DPI stages (2
  with the first active, 4 with the second; other combinations untested), poll rate (125 and 1000 Hz), colour on all
  zones or one, firmware version. `ssgg` sends no save command to this mouse (`ssgg mouse save` refuses on its
  family), but it keeps its DPI stages after unplugging, so `ssgg mouse dpi` needs `--yes`; colour and poll rate
  return to the mouse's own.
- Rival 600 (`0x1724`), tested on hardware (Linux, 2026-11-25 to 12-04): DPI presets 1 and 2, poll rate (125 to 1000
  Hz), colour on all eight LEDs and on each LED alone (`--zone` 1 to 8), and `ssgg mouse save --yes`, which writes the
  running settings to the mouse's memory (a faster DPI, by feel, and 500 Hz survived a replug, the GG lighting effect
  and rapid-fire binding stayed, 2026-12-04; a colour sent by `ssgg` and saved replaces the GG lighting effect, which
  `ssgg` cannot write back). Without the save, after a replug the mouse did not keep DPI 6400, 400 or 3200 (or 3200 on
  preset 2) or a polling rate of 125 Hz that `ssgg` sent (other values untested) and came back with its own stored
  lighting and its GG rapid-fire binding. DPI preset 2, the speed after the DPI button, works too (2026-12-04, owner's
  feel; set from the Mouse tab of `ssgg-gui`, the frame `ssgg mouse dpi <value> --preset 2` sends). Untested: the
  Rival 600 Dota 2 Edition (`0x172E`).
- Experimental, never run on hardware (community-fork protocol data): Aerox 3 / 5 / 9 (incl. wireless), Prime Mini /
  Prime Wireless, Rival 5: DPI, poll rate, colour, battery.

### Headsets
- Arctis 1 / Arctis 1 Wireless
- Arctis 5 / Arctis 7 / Arctis 7 (2019 Edition)
- Arctis 9 / Arctis Pro / Arctis Pro Wireless
- Arctis Nova Pro / Arctis Nova Pro Wireless
- Arctis Nova Pro Omni (PID `0x2290` - pending hardware confirmation)
- Arctis Nova 5 / Arctis Nova 3 / Arctis Nova 1
- Arctis Nova 7 family (experimental, `ssgg headset`: status, sidetone, auto-off, mic volume; 34 PIDs, also covering
  the Arctis 7+, Nova 4, Nova 5 / Nova 3 Wireless and Nova Pro families; all four confirmed on the Nova 7 Gen 2 `0x227E`)

## Installation

### Prerequisites

- Linux with udev
- Rust stable at or above the MSRV in the badge above (`rust-version` in `Cargo.toml`; `rust-toolchain.toml` tracks stable)

No extra HID development packages are required for the default source build.

### Arch package

```bash
sudo pacman -U ssgg-*.pkg.tar.zst
```

What you get: `/usr/bin/ssgg`, systemd user unit, udev rules, docs.

Each release carries `ssgg-linux-x86_64.pkg.tar.zst` (generic x86-64) and `ssgg-linux-x86_64-v3.pkg.tar.zst`
(x86-64-v3). There are no plain Linux binaries: use this package, the deb or the AppImage.

The AUR package `ssgg-git` is maintained outside this repository and can lag behind it. The `PKGBUILD` in this repository is the reference: it installs the udev file as `70-steelseries.rules`, builds `ssgg-gui` with `--features desktop` (needs `gtk3`, `webkit2gtk-4.1` and `libayatana-appindicator`) and ships `ssgg.install`. If the AUR package differs, build from this `PKGBUILD` and report the difference to the AUR maintainer.

After install:
```bash
sudo udevadm control --reload-rules
sudo udevadm trigger
systemctl --user daemon-reload
systemctl --user enable --now ssgg.service   # optional
```
For boot without login: `sudo loginctl enable-linger $USER`. The daemon then runs outside a login session and
needs the `input` group (see [Device permissions](#device-permissions-udev)).

### Installers: deb, AppImage, MSI

Each release carries `ssgg-<version>-x86_64.deb`, `.AppImage` and `.msi` (generic x86-64) with their
`sha256sums-installers-*.txt`, plus `ssgg-<version>-x86_64-v3.msi` for x86-64-v3 CPUs (AVX2). They hold the windowed editor `ssgg-gui` with the `ssgg` CLI next to it.

- **deb** (Debian, Ubuntu 22.04 and later): `sudo apt install ./ssgg-<version>-x86_64.deb`. Installs `/usr/bin/ssgg`,
  `/usr/bin/ssgg-gui`, the udev rule (`/usr/lib/udev/rules.d/70-steelseries.rules`, reloaded on install) and the
  `ssgg.service` user unit; enable it with `systemctl --user enable --now ssgg.service`.
- **AppImage**: `chmod +x ssgg-*.AppImage` and run it. It carries no udev rule and no service: install
  `assets/70-steelseries.rules` by hand (see [Device permissions](#device-permissions-udev)), or no device opens.
- **MSI** (Windows 10/11): installs `ssgg-gui.exe` and `ssgg.exe` side by side and downloads WebView2 if it is missing.

Build them yourself with `scripts/package.sh` (deb, AppImage) or `scripts/package.ps1` (MSI); both need tauri-cli 2 (2.13.1 in CI).

### Build from source

```bash
git clone https://github.com/Ven0m0/steelseriesgg-rs.git
cd steelseriesgg-rs
cargo build --release
```

For the optional `audio` feature on Debian/Ubuntu, install `libpulse-dev` first:

```bash
sudo apt install libpulse-dev
```

Binary: `target/release/ssgg`.

The profile editor is the `desktop` feature: `cargo build --release --locked --features desktop` builds `ssgg-gui`
as well. On Linux it needs `libwebkit2gtk-4.1-dev`, `libgtk-3-dev` and `libayatana-appindicator3-dev` (Debian/Ubuntu
names). To install both binaries into `~/.cargo/bin`: `cargo install --path . --locked --features desktop`.

The release profile uses link-time optimization, symbol stripping, and single codegen unit for an optimized binary.

### Optional Build Optimizations

The project includes optional build optimizations in `.cargo/config.toml`. These are not required but can improve build times:

**sccache** (compilation cache):
```bash
cargo install sccache
# Then uncomment the rustc-wrapper line in .cargo/config.toml
```

**lld** (faster linker):
```bash
# Debian/Ubuntu
sudo apt install lld

# Fedora
sudo dnf install lld

# Arch Linux
sudo pacman -S lld

# Then uncomment the lld line in .cargo/config.toml
```

### Device permissions (udev)

```bash
sudo rm -f /etc/udev/rules.d/99-steelseries.rules   # old name, if you installed it before
sudo cp assets/70-steelseries.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules
sudo udevadm trigger
```
Logged-in desktop users get access through `uaccess`, so they do not need the `input` group. Add yourself to it
only for the daemon running outside a login session (`enable-linger`) or for the key remapper:

```bash
sudo usermod -aG input $USER   # log out/in to apply
```

Members of `input` can read every keyboard and mouse on the system, not only SteelSeries devices.

### Key remapper (optional, EXPERIMENTAL)

`ssgg remap run` grabs a SteelSeries keyboard, rewrites key events and re-emits them through uinput. It is
Linux-only, needs `cargo build --features remap`, and has not been run against real hardware yet. It can only
remap one key to another key or to a chord (up to 4 keys); there are no macros, text typing or commands.

```bash
sudo cp assets/70-steelseries.rules /etc/udev/rules.d/
sudo cp assets/70-steelseries-uinput.rules /etc/udev/rules.d/   # /dev/uinput for group `input` (moved out of 70-steelseries.rules)
sudo cp assets/ssgg-uinput.conf /etc/modules-load.d/            # load uinput at boot
sudo usermod -aG input $USER                                     # the remapper needs the group; log out/in
sudo modprobe uinput
sudo udevadm control --reload-rules && sudo udevadm trigger
```

```toml
[remap]
device = "0x1628"        # optional USB product id filter; omit to use every SteelSeries keyboard

[remap.bindings]
caps_lock = "esc"
f13 = ["left_ctrl", "left_shift", "t"]   # chord: pressed in order, released in reverse
```

`ssgg remap list` validates and prints the bindings. Stop a running remapper with Ctrl-C, or hold left Ctrl +
right Ctrl + left Shift + right Shift for 2 seconds.
The keyboard is grabbed exclusively while `remap run` is active.

### Windows

Windows builds work but are not the primary target. No udev rules or driver changes are needed.

**Prebuilt binary**: download `ssgg-windows-x86_64.exe` and `sha256sums-windows.txt` from the
[latest release](https://github.com/Ven0m0/steelseriesgg-rs/releases/latest), then check the hash in PowerShell:

```powershell
(Get-FileHash .\ssgg-windows-x86_64.exe -Algorithm SHA256).Hash.ToLower()
Get-Content .\sha256sums-windows.txt
Rename-Item .\ssgg-windows-x86_64.exe ssgg.exe
.\ssgg.exe devices
```

Move `ssgg.exe` to a folder on your `PATH` to run it from anywhere.

`ssgg-gui-windows-x86_64.exe` is the windowed editor. Its device panel runs the `ssgg` CLI found next to it
(under the release name or as `ssgg.exe`) or on your `PATH`, so keep the two downloads together or put `ssgg.exe`
on `PATH`.

**Build from source**: install [rustup](https://rustup.rs) and the Visual Studio Build Tools with the
"Desktop development with C++" workload (the `x86_64-pc-windows-msvc` target needs the MSVC linker), then:

```powershell
git clone https://github.com/Ven0m0/steelseriesgg-rs.git
cd steelseriesgg-rs
cargo build --release --locked
.\target\release\ssgg.exe devices
```

Notes:

- Quit SteelSeries GG before using `ssgg rgb`. GG's engine keeps rewriting the lighting and overrides `ssgg`;
  `ssgg rgb` prints a warning while `SteelSeriesEngine.exe` is running. End every `SteelSeries*` process in Task
  Manager, or the engine restarts itself.
- The `audio` feature builds on Windows but applies nothing (the PulseAudio backend is Linux-only). `--features sonar` works.
- There is no Windows service; run `ssgg daemon` in a terminal or from Task Scheduler at logon.
- Config file: `%APPDATA%\steelseries-gg\ssgg\config\config.toml`.
- `ssgg pollrate status` reports "unsupported on this driver" for USB devices; Windows HID drivers do not expose the
  poll rate.

## Usage

### List devices

```bash
ssgg devices
```

### RGB lighting

Set a static color:
```bash
ssgg rgb color red
ssgg rgb color "#ff5500"
```

Set brightness:
```bash
ssgg rgb brightness 80
```

Apply effects:
```bash
ssgg rgb effect breathing --speed 1.5
ssgg rgb effect spectrum
ssgg rgb effect wave
```

Available effects: `static`, `breathing`, `spectrum`, `wave`, `off`. On a direct-mode keyboard the effect runs in
the foreground until Ctrl-C; on other keyboards it is saved for the daemon to animate.

Per-key and per-zone colours:
```bash
ssgg rgb perkey set-key W red
ssgg rgb perkey set-keys "W:red,A:green,S:blue"
ssgg rgb zones ff0000 00ff00 0000ff ffff00 ff00ff   # legacy Apex 5-zone boards
ssgg rgb release                                    # Apex Pro TKL 2023: hand lighting back to the board
```

### Profiles

Save current configuration:
```bash
ssgg profile save my-profile
```

Load a profile:
```bash
ssgg profile load my-profile
```

List profiles:
```bash
ssgg profile list
```

### Profile editor

`ssgg-gui` opens the editor in a native window (WebView2 on Windows, WebKitGTK on Linux). Closing the window hides
it to the tray icon; "Quit" in the tray menu ends it. `ssgg-gui --tray` starts hidden, which is what the autostart
entry passes; turn autostart on from the Settings page. Only one instance runs at a time. Its device panels run the
same code as the CLI below, so a stopped GG and the udev rule matter the same way.

### Actuation, Rapid Trigger and key mappings

Apex Pro TKL 2023 (`0x1628`, the other boards are listed in the status table of `.claude/rules/experimental-protocol.md`):
```bash
ssgg actuation set 1.0                 # all keys, 0.1-4.0 mm
ssgg actuation set-key W=1.0 A=2.0     # single keys; the others keep their values
ssgg actuation rapid-trigger 10        # sensitivity in tenths of a mm (1-40)
ssgg keymap read                       # print the base layer
ssgg keymap set CAPSLOCK=key:ESC --yes # rebind a key (live write, GG stopped)
ssgg device info                       # firmware, layout, region
```

### Mice

```bash
ssgg mouse info
ssgg mouse dpi 800 1600 --active 2 --yes   # two DPI stages, the second active
ssgg mouse poll-rate 1000
ssgg mouse color blue                      # all zones; --zone <n> for one
ssgg mouse save --yes                      # Rival 600: write the running settings to the mouse
```

Only the Rival 3 Gen 2 and the Rival 600 have been run on hardware; see the status notes under Supported Devices.

### Headsets

```bash
ssgg headset status
ssgg headset sidetone 50
ssgg headset mic-volume 80
ssgg headset auto-off 10
```

### Polling rate

`ssgg pollrate status`, `ssgg pollrate keyboard 1000` and `ssgg pollrate mouse 1000` set the OS-level USB polling
rate (Linux, needs sudo; `--persistent` also writes `/etc/modprobe.d/ssgg-usbhid.conf`, `--rebind` re-binds the
device so the rate applies at once; both EXPERIMENTAL). `ssgg mouse poll-rate` sets the rate in the mouse itself.

### On-board profiles, Apex Pro TKL 2023 (EXPERIMENTAL write)

Read the five on-board slots (read-back confirmed on `0x1628`, Windows), decode them and, after a backup, write one
back. The write is gated: every slot must be read and saved in the same run, the slot must re-encode byte-identically
and `--yes` is required. Stop GG first.
```bash
ssgg onboard gen3-read --slot 0 --bin slot0.bin
ssgg onboard gen3-decode <blob>
ssgg onboard gen3-write --slot 4 --from <blob-or-json> --yes
```

### On-board profile slot, Apex Pro (2024) (EXPERIMENTAL)

Rewrite a stored config that the keyboard is not running (firmware 4.16.8 only, GG closed). `--active` is the config
the keyboard runs now; ssgg cannot detect it. Without `--yes` it reads, backs up and prints the plan only:
```bash
ssgg onboard slot-edit --slot 5 --active 1 --remap CAPSLOCK=ESCAPE --actuation A=1.2 --rapid-trigger W=on --yes
ssgg onboard slot-restore --slot 5 --active 1 --from <backup.bin> --yes
```

### OLED system monitor (EXPERIMENTAL)

Four pages on the OLED of a keyboard with a screen, each with GG's icon: CPU (load, clock), GPU (load, clock or
video memory), RAM (percent, used/total GB) and TEMP (CPU and GPU). Untested on hardware. GPU readings come from
`nvidia-smi` (Linux and Windows), the amdgpu / i915 / xe DRM sysfs nodes (Linux) or, on Windows without `nvidia-smi`,
the PDH GPU counters (load, used video memory, any vendor) plus an AMD card's temperature through its driver library
(ADL); the Windows total video memory is not read. The CPU temperature needs a CPU sensor (Linux `coretemp`,
`k10temp`, ...). A missing value shows as `N/A`.
```bash
ssgg oled monitor --dry-run                  # print the pages as text and the readings, send nothing
ssgg oled monitor --page auto --switch 5     # each page for 5 s, until Ctrl-C; then the OLED goes back to the firmware
ssgg oled monitor --page gpu --interval 2    # one page, a frame every 2 s
```
The daemon does the same for every keyboard with a screen with this in `config.toml` (`oled_monitor = true` from
older versions still works and means `mode = "monitor"`):
```toml
[oled]
mode = "monitor"   # off | monitor | image
page = "auto"      # auto | cpu | gpu | ram | temp
interval_secs = 1
switch_secs = 5
```
The labels stay lit while it runs, which an OLED may show as burn-in over months; close GG first, it redraws the screen.
A running daemon follows `config.toml` (and the saved picture) within about 2 seconds, so the OLED page of `ssgg-gui`
(Off / Monitor / Image, the statistics tabs and a live preview) takes effect without a restart.

The same readings, without a screen:
```bash
ssgg stats                       # CPU (load, clock, temperature), GPU and RAM, once
ssgg stats --watch -i 5          # every 5 s until Ctrl-C
ssgg stats --json --watch        # one JSON object per line (NDJSON) with a Unix `timestamp`
```

### OLED picture or animation (EXPERIMENTAL)

The OLED tab of `ssgg-gui` turns a PNG, JPEG, WebP, BMP or GIF (up to 10 MB, 20 megapixels, 600 GIF frames) into
128x40 one-bit frames, with a contrast slider and dithering. **Show now** sends the frame to the keyboard,
**Use as screen** saves the frames as `oled-animation.bin` in the data directory and sets `[oled] mode = "image"`, so a
running daemon plays them within a few seconds (100 ms per frame, a still picture is resent every 5 s). The conversion
is GG's (brightest channel on a dark background, S-curve contrast, Atkinson dithering); on a single picture a pencil
draws (left button) and erases (right button), with Clear, Invert and Reset. Without the daemon:
```bash
ssgg oled play             # the saved file, until Ctrl-C
ssgg oled play --file my.bin --dry-run
```
GIF frames need a webview with `ImageDecoder` (WebView2, Chromium); elsewhere only the first frame is used. Untested on
hardware.

### Audio mixer (feature `audio`)

View audio status:
```bash
ssgg audio status
```

Set volume:
```bash
ssgg audio volume --channel master --level 75
```

Mute/unmute:
```bash
ssgg audio mute --channel game
ssgg audio unmute --channel game
```

Adjust chat mix:
```bash
ssgg audio chat-mix --balance 25
```

### SteelSeries Sonar (feature `sonar`)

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

### GameSense server

Start the GameSense HTTP server:
```bash
ssgg server
```

The server runs on port 27301 by default and is compatible with games that support SteelSeries GameSense.

### Daemon mode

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

### Device diagnostics and testing

View HID device logs:
```bash
ssgg hid-logs
```

Run device self-test:
```bash
ssgg test-device
```

Verify device performance metrics:
```bash
ssgg verify-performance
```

Run HID report fuzzing (development tool):
```bash
ssgg fuzz --yes
```

## Configuration

Configuration is stored in `~/.config/ssgg/config.toml`:

```toml
[gamesense]
enabled = true
bind = "127.0.0.1"
port = 27301

[audio]
master_volume = 100
game_volume = 100
chat_volume = 100

[gui]
theme = "auto"        # auto | light | dark
system_accent = true  # use the OS accent colour (Windows)

[oled]
page = "auto"         # monitor page: auto cycles through the pages
interval_secs = 2     # seconds between two monitor frames
switch_secs = 5       # seconds per page with page = "auto"

[general]
default_profile = "default"
debug = false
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

## Dependencies

| Crate | Purpose |
|-------|---------|
| hidapi | HID device communication (exact version pin, see `Cargo.toml`) |
| tokio | Async runtime |
| axum | GameSense HTTP server |
| reqwest | Sonar HTTP client (optional, `sonar` feature) |
| serde / serde_json | Serialization |
| clap | CLI argument parsing |
| tracing / tracing-subscriber | Logging |
| thiserror / anyhow | Error handling |
| libpulse-binding | Audio integration (`audio` feature) |
| sysinfo | System diagnostics |
| tabled | Terminal table output |
| colored | Colored terminal output |
| indicatif | Progress indicators |
| chrono | Timestamps for diagnostics |

## License

This project is licensed under the MIT License - see the [LICENSE](LICENSE) file for details.

## Contributing

Issues and PRs are welcome. Please run `cargo fmt && cargo clippy --all-targets --locked` before submitting.

Device not supported yet? Record a guided capture of SteelSeries GG with `scripts/capture-device.ps1` and
share it; see [docs/development/adding-hardware.md](docs/development/adding-hardware.md).

## Acknowledgments

- [hidapi](https://crates.io/crates/hidapi) - HID access
- [apex-tux](https://github.com/not-jan/apex-tux) and apex7tkl_linux - keyboard inspiration
