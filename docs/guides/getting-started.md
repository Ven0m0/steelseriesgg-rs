---
title: Getting started
description: First commands and what ssgg does.
---

Install first: see [Installation](https://github.com/Ven0m0/steelseriesgg-rs#installation) (udev rules on Linux, the MSI or exe on Windows).

## Quickstart

Install a release package (see [Installation](https://github.com/Ven0m0/steelseriesgg-rs#installation)), then:

```bash
ssgg devices                 # list connected SteelSeries devices
ssgg rgb color "#ff5500"     # set a static colour
ssgg-gui                     # open the profile editor (deb, AppImage, MSI, Arch package)
```

Linux needs the udev rule first, or no device opens (the deb and Arch packages install it; see
[Device permissions](https://github.com/Ven0m0/steelseriesgg-rs#device-permissions-udev)). To run the daemon as a user service:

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
