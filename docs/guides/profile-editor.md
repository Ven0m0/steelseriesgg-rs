---
title: Desktop app and profiles
description: The ssgg-gui window, and saving your settings as named profiles.
---

## The desktop app

Start it with `ssgg-gui`, or from your app menu or Start menu after installing a package. It has a page for each
kind of device:

| Page | What you do there |
|------|-------------------|
| Lighting | Colours, brightness and effects |
| Keyboard | Key press depth, Rapid Trigger, Rapid Tap, Key Guard and key bindings, read from and written to the keyboard's stored profiles ([details](onboard-profiles.md)) |
| Mouse | Pointer speed (DPI), polling rate, colour, and saving them into the mouse |
| Headset | Battery, sidetone, mic volume, auto power-off |
| OLED | What the keyboard screen shows ([details](oled-and-system-monitor.md)) |
| Settings | Light or dark theme, accent colour, start at login, the daemon settings |

The pages run the same `ssgg` commands you can type in a terminal, so the same rules apply: quit SteelSeries GG
first, and on Linux install the device rule from [Get started](getting-started.md).

Closing the window keeps the app in the tray (the icon next to the clock). Choose **Quit** in the tray menu to end
it. Turn on **Start ssgg at login** on the Settings page to have it start hidden in the tray when you log in.
Only one copy runs at a time; starting it again brings the open window to the front.

## Profiles

A profile is a named snapshot of your device settings that you can switch back to later.

```bash
ssgg profile save gaming     # save the current settings as "gaming"
ssgg profile load gaming     # put them back
ssgg profile list            # show all saved profiles
```

These profiles live on your computer. The profiles stored inside the keyboard itself are a different thing, see
[Stored keyboard profiles](onboard-profiles.md).
