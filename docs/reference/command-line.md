---
title: Command line
description: The ssgg commands.
---

`ssgg --help` lists the commands; `ssgg <command> --help` lists the options of one. The guides show each command in use.

```text
A complete open-source SteelSeries GG replacement for Linux - RGB lighting, audio mixer, and GameSense support

Usage: ssgg [OPTIONS] <COMMAND>

Commands:
  devices             List connected SteelSeries devices
  rgb                 Control RGB lighting
  actuation           Control actuation points on compatible keyboards
  oled                Apex Pro TKL 2023 OLED (EXPERIMENTAL and untested on hardware)
  keymap              Apex Pro TKL 2023 live key mappings and macro data (36, B6, B7 confirmed on 0x1628, Windows; Linux untested)
  device              Apex Pro TKL 2023 device info, meta key and region (info confirmed on 0x1628, Windows; meta key and region EXPERIMENTAL)
  headset             Control headsets (Arctis Nova 3/4/5/7, Nova Pro and Arctis 7+ families only, EXPERIMENTAL and untested on hardware)
  mouse               Control mice: Modern family (Aerox, Prime Mini/Wireless, Rival 3 Gen 2, Rival 5) and Rival 600 (EXPERIMENTAL; partly confirmed on a wired Rival 3 Gen 2 and a Rival 600 `0x1724`, the only models tested on hardware)
  remap               Remap keys on a SteelSeries keyboard (Linux, needs the `remap` feature; EXPERIMENTAL and never run on hardware)
  profile             Manage profiles
  pollrate            Configure USB polling rate (requires sudo)
  onboard             Read a keyboard's on-board profile, decode a saved one, encode a decode report back to bytes, write a profile and deploy a slot (reverse-engineered protocol, hardware-confirmed on the Apex 7; decode and encode touch files only)
  server              Start the GameSense server
  validate            Run validation tests on connected devices
  performance         Monitor and control RGB performance optimizations
  bug-report          Generate a comprehensive bug report with diagnostic information
  status              Show real-time device connection status
  stats               Print CPU, GPU and memory readings, the ones the OLED monitor shows [EXPERIMENTAL]
  hid-logs            View HID communication logs with filtering
  daemon              Run as a daemon (device control + GameSense server)
  test-device         Run automated device tests to verify responsiveness
  verify-performance  Verify RGB performance metrics over time
  help                Print this message or the help of the given subcommand(s)

Options:
  -d, --debug      Enable debug logging
      --debug-hid  Enable HID communication debugging and diagnostics
  -h, --help       Print help
  -V, --version    Print version
```

`ssgg-gui` is the windowed profile editor; its device panels run these same commands.
