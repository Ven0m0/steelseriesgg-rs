---
title: Key remapping, actuation and key mappings
description: The evdev remapper and the keyboard's own key mappings and actuation.
---

## Key remapper (optional, EXPERIMENTAL)

`ssgg remap run` grabs a SteelSeries keyboard, rewrites key events and re-emits them through uinput. It is
Linux-only, needs `cargo build --features remap`, and has not been run against real hardware yet. It can only
remap one key to another key or to a chord (up to 4 keys); there are no macros, text typing or commands.

```bash
sudo cp assets/70-steelseries.rules /etc/udev/rules.d/
sudo cp assets/70-steelseries-uinput.rules /etc/udev/rules.d/   # /dev/uinput for group `input` (moved out of 70-steelseries.rules)
sudo cp assets/ssgg-uinput.conf /etc/modules-load.d/            # load uinput at boot
sudo usermod -aG input $USER                                     # the remapper needs the group; log out/in
sudo modprobe uinput
sudo udevadm control --reload-rules && sudo udevadm trigger
```

```toml
[remap]
device = "0x1628"        # optional USB product id filter; omit to use every SteelSeries keyboard

[remap.bindings]
caps_lock = "esc"
f13 = ["left_ctrl", "left_shift", "t"]   # chord: pressed in order, released in reverse
```

`ssgg remap list` validates and prints the bindings. Stop a running remapper with Ctrl-C, or hold left Ctrl +
right Ctrl + left Shift + right Shift for 2 seconds.
The keyboard is grabbed exclusively while `remap run` is active.

## Actuation, Rapid Trigger and key mappings

Apex Pro TKL 2023 (`0x1628`, the other boards are listed in the status table of `.claude/rules/experimental-protocol.md`):
```bash
ssgg actuation set 1.0                 # all keys, 0.1-4.0 mm
ssgg actuation set-key W=1.0 A=2.0     # single keys; the others keep their values
ssgg actuation rapid-trigger 10        # sensitivity in tenths of a mm (1-40)
ssgg keymap read                       # print the base layer
ssgg keymap set CAPSLOCK=key:ESC --yes # rebind a key (live write, GG stopped)
ssgg device info                       # firmware, layout, region
```
