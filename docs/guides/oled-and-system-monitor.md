---
title: OLED and system monitor
description: System statistics, pictures and animations on a keyboard screen.
---

## OLED system monitor (EXPERIMENTAL)

Four pages on the OLED of a keyboard with a screen, each with GG's icon: CPU (load, clock), GPU (load, clock or
video memory), RAM (percent, used/total GB) and TEMP (CPU and GPU). Untested on hardware. GPU readings come from
`nvidia-smi` (Linux and Windows), the amdgpu / i915 / xe DRM sysfs nodes (Linux) or, on Windows without `nvidia-smi`,
the PDH GPU counters (load, used video memory, any vendor) plus an AMD card's temperature through its driver library
(ADL); the Windows total video memory is not read. The CPU temperature needs a CPU sensor (Linux `coretemp`,
`k10temp`, ...; on Windows see [CPU temperature on Windows](#cpu-temperature-on-windows)). A missing value shows as `N/A`.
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

Only a running daemon sends frames: the OLED tab only saves the mode. The tab shows "Daemon: running" or "Daemon: not
running" with a **Start daemon** button (it starts `ssgg daemon` detached, so it keeps running after you close the
editor), and says so when SteelSeries GG is running. After a reboot, press Start again or run `ssgg daemon` at login.

The same readings, without a screen:
```bash
ssgg stats                       # CPU (load, clock, temperature), GPU and RAM, once
ssgg stats --watch -i 5          # every 5 s until Ctrl-C
ssgg stats --json --watch        # one JSON object per line (NDJSON) with a Unix `timestamp`
```

## OLED picture or animation (EXPERIMENTAL)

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

## CPU temperature on Windows

`[EXPERIMENTAL]` Windows has no CPU temperature without a kernel driver. `ssgg` reads it, the live core clock and the
CPU load from the [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) app when its
web server answers on `127.0.0.1:8085`; without it, `ssgg` keeps its own load and base clock and the temperature shows
`N/A`. Set it up once:

1. Install PawnIO 2.0 or later from <https://pawnio.eu> (the driver LibreHardwareMonitor uses).
2. Install LibreHardwareMonitor 0.9.6 and start it as administrator.
3. Options -> Remote Web Server -> Run, with the IP address set to `127.0.0.1` and port `8085`. Left on all
   interfaces, other machines on your network can read the sensors.
4. Options -> Run On Windows Startup, so it is there after a reboot.

Check with `ssgg stats`: the CPU line shows the live clock and the Temp page a temperature. `ssgg` looks for the server
again every 10 seconds, so start order does not matter. The port and the lack of a login are fixed. Not yet tried against a live
LibreHardwareMonitor.
