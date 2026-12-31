---
title: Key settings and remapping
description: Key press depth, Rapid Trigger, key bindings, and the Linux key remapper.
---

## Key press depth and Rapid Trigger

Apex Pro keyboards have magnetic switches: you choose how far a key has to go down before it counts as pressed.

```bash
ssgg actuation set 1.0                 # every key triggers at 1.0 mm (0.1 = very light, 4.0 = all the way down)
ssgg actuation set-key W=1.0 A=2.0     # only these keys; the others keep their setting
ssgg actuation rapid-trigger 10        # Rapid Trigger sensitivity, 1 to 40 (tenths of a mm)
```

**Rapid Trigger** releases a key as soon as you start lifting it, instead of at a fixed point, and presses it again
as soon as you push down. A low number reacts to the smallest movement.

The press depth is tested on the Apex Pro TKL 2023 and the Apex Pro TKL (2024), Rapid Trigger on the 2023 model only.
Switching profile on the keyboard brings back the stored settings, and whether these changes survive unplugging is
not known yet. To keep them for sure, change the [stored profile](onboard-profiles.md) instead.

## Change what a key does (Apex Pro TKL 2023)

```bash
ssgg keymap read                         # show what every key does now
ssgg keymap set CAPSLOCK=key:ESC --yes   # make Caps Lock work as Escape
ssgg device info                         # firmware version, keyboard layout and region
```

Quit SteelSeries GG first. Without `--yes` nothing is changed. It is not yet known whether the change survives
unplugging the keyboard.

## Key remapper on Linux (experimental)

The remapper is a separate way to change keys, done by the computer instead of the keyboard: `ssgg remap run` takes
over the keyboard and types the keys you chose in place of the ones you press. It works with any SteelSeries
keyboard, but it has not been tried on real hardware yet. It can turn one key into another key or into a
combination of up to four keys; it cannot type text, run commands or play macros.

It is not in the release packages: build it with `cargo build --release --features remap`, then give it access to
the keyboard once:

```bash
sudo cp assets/70-steelseries.rules /etc/udev/rules.d/
sudo cp assets/70-steelseries-uinput.rules /etc/udev/rules.d/
sudo cp assets/ssgg-uinput.conf /etc/modules-load.d/
sudo usermod -aG input $USER      # then log out and back in
sudo modprobe uinput
sudo udevadm control --reload-rules && sudo udevadm trigger
```

Members of the `input` group can read every keyboard and mouse on the computer, not only SteelSeries ones.

Put the keys you want in the [config file](configuration.md):

```toml
[remap]
device = "0x1628"        # optional: only this keyboard (its product ID from `ssgg devices`); leave out for all

[remap.bindings]
caps_lock = "esc"
f13 = ["left_ctrl", "left_shift", "t"]   # a combination: pressed in this order, let go in reverse
```

`ssgg remap list` checks the bindings and prints them. Stop the remapper with Ctrl-C, or by holding both Ctrl and
both Shift keys for 2 seconds.
