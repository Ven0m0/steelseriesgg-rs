---
title: Headsets and mice
description: Headset and mouse commands, polling rate.
---

## Mice

```bash
ssgg mouse info
ssgg mouse dpi 800 1600 --active 2 --yes   # two DPI stages, the second active
ssgg mouse poll-rate 1000
ssgg mouse color blue                      # all zones; --zone <n> for one
ssgg mouse save --yes                      # Rival 600: write the running settings to the mouse
```

Only the Rival 3 Gen 2 and the Rival 600 have been run on hardware; see the status notes under Supported Devices.

## Headsets

```bash
ssgg headset status
ssgg headset sidetone 50
ssgg headset mic-volume 80
ssgg headset auto-off 10
```

## Polling rate

`ssgg pollrate status`, `ssgg pollrate keyboard 1000` and `ssgg pollrate mouse 1000` set the OS-level USB polling
rate (Linux, needs sudo; `--persistent` also writes `/etc/modprobe.d/ssgg-usbhid.conf`, `--rebind` re-binds the
device so the rate applies at once; both EXPERIMENTAL). `ssgg mouse poll-rate` sets the rate in the mouse itself.
