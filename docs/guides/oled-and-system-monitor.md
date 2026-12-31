---
title: Keyboard screen (OLED)
description: Show computer stats, a picture or a GIF on the small screen of your keyboard.
---

Some Apex keyboards have a small black-and-white screen (128 by 40 pixels). steelseriesgg-rs can show live computer
stats on it, or your own picture or animation.

> Showing a picture is tested on the Apex Pro TKL 2023. The stats screens and animations are new and not tested on
> real hardware yet.

## In the desktop app

Open the **OLED** page and pick a mode:

- **Off**: the keyboard shows its own screen.
- **Monitor**: live stats, one page at a time: CPU (load, speed), GPU (load, speed or memory), RAM (used and total)
  and TEMP (CPU and GPU temperature). Pick one page, or let them rotate.
- **Image**: a picture or GIF. Load a PNG, JPEG, WebP, BMP or GIF, adjust the contrast, and draw or erase pixels by
  hand (left mouse button draws, right erases). **Show now** sends it to the keyboard once; **Use as screen** keeps
  it there.

The screen is only updated while the **daemon** runs. The page shows whether it does, with a **Start daemon** button;
the daemon keeps running after you close the app. After a reboot, press Start again, or start the daemon at login
(see [Get started](getting-started.md#keep-it-running-in-the-background)).

Quit SteelSeries GG, it draws its own screen over yours. Showing the same picture for months can leave a faint
burn-in on an OLED screen.

## From the terminal

```bash
ssgg oled monitor --dry-run                  # print the stats as text, send nothing
ssgg oled monitor --page auto --switch 5     # rotate the pages every 5 seconds, until Ctrl-C
ssgg oled monitor --page gpu --interval 2    # only the GPU page, updated every 2 seconds
ssgg oled play                               # play the saved picture or animation, until Ctrl-C
```

To have the daemon show the stats, put this in the [config file](configuration.md):

```toml
[oled]
mode = "monitor"   # off, monitor or image
page = "auto"      # auto, cpu, gpu, ram or temp
interval_secs = 1  # seconds between updates
switch_secs = 5    # seconds per page when page = "auto"
```

A running daemon notices changes to this file within about 2 seconds.

## The same stats without a screen

```bash
ssgg stats                   # CPU, GPU and RAM, once
ssgg stats --watch -i 5      # every 5 seconds until Ctrl-C
ssgg stats --json --watch    # one line of JSON per reading, for scripts
```

A value that cannot be read shows as `N/A`. Graphics card stats come from `nvidia-smi` on NVIDIA cards, from the
driver on Linux for AMD and Intel cards, and from Windows itself otherwise.

## CPU temperature on Windows

Windows does not give programs the CPU temperature. steelseriesgg-rs can get it from the free
[LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) app, which also gives a more
exact CPU speed. Set it up once:

1. Install PawnIO 2.0 or later from <https://pawnio.eu>. LibreHardwareMonitor needs it to read the sensors.
2. Install LibreHardwareMonitor 0.9.6 and run it as administrator.
3. In its menu choose **Options**, **Remote Web Server**, **Run**. Set the address to `127.0.0.1` and the port to
   `8085`. With any other address, other computers on your network can read your sensors.
4. Choose **Options**, **Run On Windows Startup**, so it is there after a reboot.

Check it with `ssgg stats`: the CPU line should now show a temperature. It does not matter which of the two programs
starts first. This has not been tried against a running LibreHardwareMonitor yet.
