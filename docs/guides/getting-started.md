---
title: Get started
description: Install steelseriesgg-rs, let it open your devices and run your first commands.
---

steelseriesgg-rs comes as two programs:

- **`ssgg-gui`**, the desktop app: a window with pages for lighting, keyboard, mouse, headset and the keyboard screen.
- **`ssgg`**, the command-line tool: the same features, typed in a terminal. The app runs it in the background.

## Download

Get the file for your system from the [latest release]({{ site.github_url }}/releases/latest):

| System | File | How to install |
|--------|------|----------------|
| Windows 10 / 11 | `ssgg-<version>-x86_64.msi` | Double-click it. It installs the app and the command-line tool. |
| Debian, Ubuntu (22.04 and later) | `ssgg-<version>-x86_64.deb` | `sudo apt install ./ssgg-<version>-x86_64.deb` |
| Arch Linux | `ssgg-linux-x86_64.pkg.tar.zst` | `sudo pacman -U ssgg-*.pkg.tar.zst` |
| Any other Linux | `ssgg-<version>-x86_64.AppImage` | `chmod +x ssgg-*.AppImage`, then run it. Also see the Linux step below. |

Files with `v3` in the name are a little faster on CPUs from roughly 2015 and later; the plain ones run everywhere.
To build it yourself instead, see [Build from source]({{ site.github_url }}#build-from-source) in the README.

## Linux: allow access to your devices

Linux only lets programs talk to a USB device directly when a rule file allows it. The Debian and Arch packages
install that rule for you. With the AppImage or a self-built copy, install it once:

```bash
sudo cp assets/70-steelseries.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules
sudo udevadm trigger
```

The file `70-steelseries.rules` is in the `assets` folder of the
[source code]({{ site.github_url }}/tree/main/assets). Without it, `ssgg devices` finds nothing.

## Quit SteelSeries GG

GG keeps sending its own settings to your devices many times a second, so anything you set here is undone right
away. Quit GG before you start. On Windows, end every process whose name starts with `SteelSeries` in Task Manager,
or GG starts itself again.

## Try it

```bash
ssgg devices              # list the SteelSeries devices that are plugged in
ssgg rgb color orange     # make the keyboard orange
ssgg rgb color "#ff5500"  # or any colour as a hex code
ssgg-gui                  # open the desktop app
```

## Keep it running in the background

Some features need a small background program, the **daemon**: animated effects that keep playing, the keyboard
screen, games that use GameSense, and putting your lighting back when you plug a device in again.

On Linux, start it now and at every login:

```bash
systemctl --user enable --now ssgg.service
```

On Windows, run `ssgg daemon` in a terminal, or press **Start daemon** on the OLED page of the app.

## Where next

- [Lighting](lighting.md): colours, effects and single keys
- [Desktop app and profiles](profile-editor.md)
- [All guides](index.md)
