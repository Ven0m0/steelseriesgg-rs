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

## Documentation

Guides, the command reference and the supported-device list are on the site: <https://ven0m0.github.io/steelseriesgg-rs/>.

- [Getting started](https://ven0m0.github.io/steelseriesgg-rs/guides/getting-started.html): first commands, features
- [Guides](https://ven0m0.github.io/steelseriesgg-rs/guides/): lighting, the profile editor, the OLED and system monitor, configuration and the daemon, headsets and mice, key remapping, on-board profiles, troubleshooting
- [Supported devices](https://ven0m0.github.io/steelseriesgg-rs/reference/supported-devices.html) and [protocol status](https://ven0m0.github.io/steelseriesgg-rs/reference/protocol-status.html)
- [Development notes](https://ven0m0.github.io/steelseriesgg-rs/development/): reverse-engineering notes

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
- The CPU temperature and live clock in `ssgg stats` and the OLED monitor come from the LibreHardwareMonitor app
  (`[EXPERIMENTAL]`): install PawnIO 2.0+ from <https://pawnio.eu> and LibreHardwareMonitor 0.9.6, turn on
  Options -> Remote Web Server (bind `127.0.0.1`, port 8085) and Run on Windows startup. Without it the temperature
  shows `N/A`. See the OLED guide on the site.
- There is no Windows service; run `ssgg daemon` in a terminal or from Task Scheduler at logon.
- Config file: `%APPDATA%\steelseries-gg\ssgg\config\config.toml`.
- `ssgg pollrate status` reports "unsupported on this driver" for USB devices; Windows HID drivers do not expose the
  poll rate.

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
