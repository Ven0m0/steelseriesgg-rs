---
title: Command line
description: Every ssgg command in one list.
---

Type `ssgg --help` for this list, and `ssgg <command> --help` for the options of one command. The
[guides](../guides/index.md) show the commands in use.

## Everyday

| Command | What it does | Guide |
|---------|--------------|-------|
| `ssgg devices` | List the SteelSeries devices that are plugged in | [Get started](../guides/getting-started.md) |
| `ssgg rgb` | Colours, brightness, effects, single keys | [Lighting](../guides/lighting.md) |
| `ssgg profile` | Save and load your settings as named profiles | [Desktop app and profiles](../guides/profile-editor.md) |
| `ssgg mouse` | DPI, polling rate, colour, saving into the mouse | [Mice and headsets](../guides/headsets-and-mice.md) |
| `ssgg headset` | Battery, sidetone, mic volume, auto power-off | [Mice and headsets](../guides/headsets-and-mice.md) |
| `ssgg daemon` | Run in the background: effects, keyboard screen, games, reconnects | [Settings, daemon and games](../guides/configuration.md) |
| `ssgg-gui` | Open the desktop app | [Desktop app and profiles](../guides/profile-editor.md) |

## Keyboard features

| Command | What it does | Guide |
|---------|--------------|-------|
| `ssgg actuation` | How deep keys trigger, Rapid Trigger | [Key settings](../guides/key-remapping.md) |
| `ssgg keymap` | Show or change what a key does | [Key settings](../guides/key-remapping.md) |
| `ssgg onboard` | Read, back up and write the profiles stored in the keyboard | [Stored keyboard profiles](../guides/onboard-profiles.md) |
| `ssgg oled` | Stats, pictures and animations on the keyboard screen | [Keyboard screen](../guides/oled-and-system-monitor.md) |
| `ssgg device` | Keyboard firmware, layout and region | [Key settings](../guides/key-remapping.md) |
| `ssgg remap` | Linux key remapper (optional, needs a special build) | [Key settings](../guides/key-remapping.md#key-remapper-on-linux-experimental) |

## System and extras

| Command | What it does |
|---------|--------------|
| `ssgg stats` | CPU, graphics card and memory readings |
| `ssgg pollrate` | How often Linux asks a USB device for input (needs `sudo`) |
| `ssgg server` | Only the GameSense server for games |
| `ssgg audio` | Game and chat volume on Linux (optional build) |
| `ssgg sonar` | Control SteelSeries Sonar (optional build) |

## When something goes wrong

| Command | What it does |
|---------|--------------|
| `ssgg bug-report` | One report about your system and devices, to attach to an issue |
| `ssgg status` | Which devices are connected, live |
| `ssgg test-device` | Check that a device answers |
| `ssgg validate` | Run checks on the connected devices |
| `ssgg hid-logs` | What was sent to the devices |
| `ssgg performance`, `ssgg verify-performance` | Lighting speed measurements |

Add `--debug` to any command for more detail.
