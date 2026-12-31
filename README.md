# steelseriesgg-rs

[![License](https://img.shields.io/badge/license-MIT-blue?style=flat-square)](LICENSE)
[![Rust](https://img.shields.io/badge/dynamic/toml?url=https%3A%2F%2Fraw.githubusercontent.com%2FVen0m0%2Fsteelseriesgg-rs%2Fmain%2FCargo.toml&query=%24.package%5B%27rust-version%27%5D&label=rust&color=orange&style=flat-square)](https://www.rust-lang.org/)
![GitHub repo size](https://img.shields.io/github/repo-size/Ven0m0/steelseriesgg-rs)

An open-source replacement for [SteelSeries GG](https://steelseries.com/gg/engine), made for Linux and also built for
Windows. It sets up SteelSeries keyboards, mice and headsets without the official software:

- colours, brightness and lighting effects, for the whole keyboard or single keys
- how deep a key has to go down before it counts, and Rapid Trigger
- what each key does, and the profiles stored inside the keyboard
- the small screen on some keyboards
- mouse pointer speed (DPI), polling rate and colour; headset sidetone, mic volume and auto power-off
- games that use GameSense (SteelSeries' lighting API for games)

It comes as two programs: **`ssgg-gui`**, a desktop app, and **`ssgg`**, the same features as terminal commands.

SteelSeries does not publish how its devices work, so this was worked out by reverse engineering. Each device is marked either
tested or not tested yet, and a feature marked `EXPERIMENTAL` may not work on your model. See
[Supported devices](https://ven0m0.github.io/steelseriesgg-rs/reference/supported-devices.html) for what is tested
on which device.

## Documentation

The guides, the command list and the device list are on the site: <https://ven0m0.github.io/steelseriesgg-rs/>.

- [Get started](https://ven0m0.github.io/steelseriesgg-rs/guides/getting-started.html): install, first commands
- [Guides](https://ven0m0.github.io/steelseriesgg-rs/guides/): lighting, the desktop app, key settings, the keyboard screen, mice and headsets, settings and the background program, troubleshooting
- [Supported devices](https://ven0m0.github.io/steelseriesgg-rs/reference/supported-devices.html) and [test status](https://ven0m0.github.io/steelseriesgg-rs/reference/protocol-status.html)
- [Command line](https://ven0m0.github.io/steelseriesgg-rs/reference/command-line.html): every `ssgg` command
- [Development notes](https://ven0m0.github.io/steelseriesgg-rs/development/): how the devices talk, written down while reverse engineering

## Installation

Get the file for your system from the [latest release](https://github.com/Ven0m0/steelseriesgg-rs/releases/latest):

| System | File |
|--------|------|
| Windows 10 / 11 | `ssgg-<version>-x86_64.msi`, or the plain `.exe` files (see [Windows](#windows)) |
| Debian, Ubuntu 22.04 and later | `ssgg-<version>-x86_64.deb` |
| Arch Linux | `ssgg-linux-x86_64.pkg.tar.zst` |
| Any other Linux | `ssgg-<version>-x86_64.AppImage`, or [build from source](#build-from-source) |

Files with `v3` in the name are for CPUs from roughly 2015 and later (x86-64-v3, AVX2); the plain ones run on any
x86-64 CPU. There are no plain Linux binaries: use the Arch package, the deb or the AppImage.

On Linux, also allow access to your devices: see [Device permissions](#device-permissions-udev). Quit SteelSeries GG
before you use `ssgg`, or GG undoes your settings.

### Arch package

```bash
sudo pacman -U ssgg-*.pkg.tar.zst
```

It installs `/usr/bin/ssgg`, a systemd user service, the udev rule and the docs. Each release has
`ssgg-linux-x86_64.pkg.tar.zst` and `ssgg-linux-x86_64-v3.pkg.tar.zst`.

The AUR package `ssgg-git` is kept up by someone else and can be behind this repository. The `PKGBUILD` here is the
reference: it installs the udev file as `70-steelseries.rules`, builds `ssgg-gui` with `--features desktop` (needs
`gtk3`, `webkit2gtk-4.1` and `libayatana-appindicator`) and ships `ssgg.install`. If the AUR package differs, build
from this `PKGBUILD` and tell the AUR maintainer.

After installing:

```bash
sudo udevadm control --reload-rules
sudo udevadm trigger
systemctl --user daemon-reload
systemctl --user enable --now ssgg.service   # optional: run in the background
```

To start it at boot without logging in, run `sudo loginctl enable-linger $USER`. Outside a login session the
background program needs the `input` group (see [Device permissions](#device-permissions-udev)).

### deb, AppImage and MSI

Each release has `ssgg-<version>-x86_64.deb`, `.AppImage` and `.msi`, with `sha256sums-installers-*.txt`, plus
`ssgg-<version>-x86_64-v3.msi` for x86-64-v3 CPUs. They hold the desktop app `ssgg-gui` with the `ssgg` command
next to it.

- **deb** (Debian, Ubuntu 22.04 and later): `sudo apt install ./ssgg-<version>-x86_64.deb`. It installs
  `/usr/bin/ssgg`, `/usr/bin/ssgg-gui`, the udev rule (`/usr/lib/udev/rules.d/70-steelseries.rules`, loaded on
  install) and the `ssgg.service` user service. Turn it on with `systemctl --user enable --now ssgg.service`.
- **AppImage**: `chmod +x ssgg-*.AppImage`, then run it. It has no udev rule and no service, so install
  `assets/70-steelseries.rules` by hand (see [Device permissions](#device-permissions-udev)), or no device opens.
- **MSI** (Windows 10/11): installs `ssgg-gui.exe` and `ssgg.exe` side by side, and downloads WebView2 if it is
  missing.

To build the installers yourself, use `scripts/package.sh` (deb, AppImage) or `scripts/package.ps1` (MSI). Both need
tauri-cli 2 (2.13.1 in CI).

### Build from source

You need Linux with udev and Rust stable at or above the version in the badge above (`rust-version` in
`Cargo.toml`; `rust-toolchain.toml` follows stable). No extra HID packages are needed for the default build.

```bash
git clone https://github.com/Ven0m0/steelseriesgg-rs.git
cd steelseriesgg-rs
cargo build --release
```

The program is `target/release/ssgg`. The release build is optimised for size and speed (link-time optimisation,
stripped symbols, one codegen unit), so it takes a while.

The desktop app is the `desktop` feature: `cargo build --release --locked --features desktop` builds `ssgg-gui` as
well. On Linux it needs `libwebkit2gtk-4.1-dev`, `libgtk-3-dev` and `libayatana-appindicator3-dev` (Debian and
Ubuntu names). To install both programs into `~/.cargo/bin`:
`cargo install --path . --locked --features desktop`.

The optional `audio` feature (game and chat volume) needs `libpulse-dev` on Debian and Ubuntu:
`sudo apt install libpulse-dev`.

Optional, for faster rebuilds: `sccache` (`cargo install sccache`, then uncomment the `rustc-wrapper` line in
`.cargo/config.toml`) and the `lld` linker (`sudo apt install lld`, `sudo dnf install lld` or `sudo pacman -S lld`,
then uncomment the lld line in `.cargo/config.toml`).

The main libraries are `hidapi` (USB devices, pinned to an exact version), `tokio`, `axum` (the GameSense server),
`reqwest` (Sonar), `clap` (the command line) and `libpulse-binding` (audio). `Cargo.toml` has the full list.

### Device permissions (udev)

Linux only lets programs talk to a USB device when a rule file allows it. Install it once:

```bash
sudo rm -f /etc/udev/rules.d/99-steelseries.rules   # old name, if you installed it before
sudo cp assets/70-steelseries.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules
sudo udevadm trigger
```

If you are logged in on the desktop, that is all: you do not need the `input` group. Add yourself to it only if the
background program runs outside a login session (`enable-linger`) or you use the key remapper:

```bash
sudo usermod -aG input $USER   # log out and in again to apply
```

Members of `input` can read every keyboard and mouse on the computer, not only SteelSeries ones.

### Windows

Windows builds work but are not the main target. You need no udev rules and no driver changes.

**Ready-made files**: download `ssgg-windows-x86_64.exe` and `sha256sums-windows.txt` from the
[latest release](https://github.com/Ven0m0/steelseriesgg-rs/releases/latest), then check the hash in PowerShell:

```powershell
(Get-FileHash .\ssgg-windows-x86_64.exe -Algorithm SHA256).Hash.ToLower()
Get-Content .\sha256sums-windows.txt
Rename-Item .\ssgg-windows-x86_64.exe ssgg.exe
.\ssgg.exe devices
```

Put `ssgg.exe` in a folder on your `PATH` to run it from anywhere.

`ssgg-gui-windows-x86_64.exe` is the desktop app. Its device page runs the `ssgg` program it finds next to it (under
the release name or as `ssgg.exe`) or on your `PATH`, so keep the two downloads together or put `ssgg.exe` on `PATH`.

**Build from source**: install [rustup](https://rustup.rs) and the Visual Studio Build Tools with the "Desktop
development with C++" workload (the `x86_64-pc-windows-msvc` target needs the MSVC linker), then:

```powershell
git clone https://github.com/Ven0m0/steelseriesgg-rs.git
cd steelseriesgg-rs
cargo build --release --locked
.\target\release\ssgg.exe devices
```

Good to know:

- Quit SteelSeries GG before using `ssgg rgb`. GG keeps rewriting the lighting and overrides `ssgg`; `ssgg rgb`
  prints a warning while `SteelSeriesEngine.exe` is running. End every `SteelSeries*` process in Task Manager, or
  the engine starts itself again.
- The `audio` feature builds on Windows but does nothing there (it only works with PulseAudio on Linux). The `sonar`
  feature works.
- The CPU temperature and live clock in `ssgg stats` and the keyboard screen come from the LibreHardwareMonitor app
  (`EXPERIMENTAL`). Install PawnIO 2.0 or later from <https://pawnio.eu> and LibreHardwareMonitor 0.9.6, turn on
  Options -> Remote Web Server (address `127.0.0.1`, port 8085) and Run on Windows startup. Without it the
  temperature shows `N/A`. The [keyboard screen guide](https://ven0m0.github.io/steelseriesgg-rs/guides/oled-and-system-monitor.html)
  has the details.
- There is no Windows service. Run `ssgg daemon` in a terminal, or start it from Task Scheduler at logon.
- The config file is `%APPDATA%\steelseries-gg\ssgg\config\config.toml`.
- `ssgg pollrate status` says "unsupported on this driver" for USB devices: Windows does not show the USB polling
  rate.

## License

This project is licensed under the MIT License - see the [LICENSE](LICENSE) file for details.

## Contributing

Issues and pull requests are welcome. Please run `cargo fmt && cargo clippy --all-targets --locked` before sending
one.

Is your device missing or not tested? Record a guided capture of SteelSeries GG with `scripts/capture-device.ps1` and
share it; see [docs/development/adding-hardware.md](docs/development/adding-hardware.md). The full test records are
in [`.claude/rules/experimental-protocol.md`](.claude/rules/experimental-protocol.md).

## Acknowledgments

- [hidapi](https://crates.io/crates/hidapi) - access to USB devices
- [OpenRGB](https://openrgb.org) - how SteelSeries keyboards take lighting commands
- [rivalcfg](https://github.com/flozz/rivalcfg) - how SteelSeries mice are configured
- [OpenGG](https://github.com/Lampadina17/OpenGG) - another open-source GG replacement, a source of device commands
- [apex-tux](https://github.com/not-jan/apex-tux) and apex7tkl_linux - keyboard inspiration
