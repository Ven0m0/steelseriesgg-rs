---
title: Settings, daemon and games
description: The config file, the background daemon, GameSense for games, and the audio and Sonar options.
---

## The config file

Settings live in one text file:

- Linux: `~/.config/ssgg/config.toml`
- Windows: `%APPDATA%\steelseries-gg\ssgg\config\config.toml`

The desktop app writes most of it for you. A typical file looks like this:

```toml
default_profile = "default"

[gamesense]
enabled = true
bind_address = "127.0.0.1"   # only programs on this computer can connect
port = 27301

[gui]
theme = "auto"               # auto, light or dark
system_accent = true         # use the Windows accent colour

[oled]
mode = "off"                 # off, monitor or image; see the keyboard screen guide
```

## The daemon

The daemon is `ssgg` running in the background. You need it for:

- animated lighting effects that keep running,
- the [keyboard screen](oled-and-system-monitor.md),
- games that use GameSense (below),
- putting your lighting back when a device is plugged in again.

Start it by hand with `ssgg daemon` and stop it with Ctrl-C.

**Linux**: run it at every login with

```bash
systemctl --user enable --now ssgg.service
journalctl --user -u ssgg.service -f     # watch what it does
```

**Windows**: there is no service. Press **Start daemon** on the OLED page of the app, or run `ssgg daemon` from Task
Scheduler at logon.

## Games (GameSense)

Games that support SteelSeries GameSense send events such as health, ammo or kills, and the keyboard lights up to
match. The daemon answers them on the same port SteelSeries GG uses (27301), and only programs on your own computer
can connect. To run only this part, without the rest of the daemon:

```bash
ssgg server
```

## Audio mixer (Linux)

With PulseAudio or PipeWire, `ssgg` can set the volume of your game and chat audio separately. This is an optional
part that the release packages do not include; build it with `cargo build --release --features audio` (Debian and
Ubuntu first need `sudo apt install libpulse-dev`).

```bash
ssgg audio status
ssgg audio volume master 75
ssgg audio mute game            # switch mute on or off
ssgg audio chat-mix 25          # -100 = only game, 100 = only chat
```

## SteelSeries Sonar

If SteelSeries Sonar is running, `ssgg` can control its volumes. Also optional: build with
`cargo build --release --features sonar`.

```bash
ssgg sonar status
ssgg sonar volume game 100
ssgg sonar volume chat 75
ssgg sonar streamer streaming master 90   # streamer mode: what your stream hears
```

`ssgg sonar --help` lists the rest.
