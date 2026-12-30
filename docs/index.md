---
title: steelseriesgg-rs
description: Open-source SteelSeries GG replacement for Linux, with Windows builds
---

Open-source [SteelSeries GG](https://steelseries.com/gg/engine) replacement for Linux, with Windows builds. Control
SteelSeries keyboards, mice and headsets from the `ssgg` command line or the `ssgg-gui` profile editor: RGB lighting,
key actuation, key mappings, on-board profiles, the keyboard OLED, a GameSense-compatible server and optional
audio and Sonar integration.

Protocol support is reverse-engineered. Each device and command carries its test status (confirmed on hardware, or
`EXPERIMENTAL`); nothing marked experimental has been promised to work on your model.

## Install

Download a release for Linux (Arch package, deb, AppImage) or Windows (MSI, portable exe) from the
[latest release](https://github.com/Ven0m0/steelseriesgg-rs/releases/latest), or build from source. The
[README](https://github.com/Ven0m0/steelseriesgg-rs#installation) has every step, including the udev rules on Linux.

## Where to go next

- [Getting started]({{ '/guides/getting-started.html' | relative_url }}): first commands and what ssgg does
- [Guides]({{ '/guides/' | relative_url }}): lighting, the profile editor, the OLED, configuration, headsets and mice, key remapping, on-board profiles, troubleshooting
- [Reference]({{ '/reference/' | relative_url }}): the command line, supported devices and protocol status
- [Development]({{ '/development/' | relative_url }}): reverse-engineering notes
