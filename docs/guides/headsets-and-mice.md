---
title: Mice and headsets
description: Pointer speed, polling rate and colour for mice; battery, sidetone and mic volume for headsets.
---

The **Mouse** and **Headset** pages of the desktop app do the same as the commands below.

## Mice

```bash
ssgg mouse info                            # firmware version; add --poll-rate for the current rate
ssgg mouse dpi 800 --yes                   # pointer speed
ssgg mouse dpi 800 1600 --active 2 --yes   # two speeds for the DPI button, start on the second
ssgg mouse poll-rate 1000                  # reports per second: 125, 250, 500 or 1000
ssgg mouse color blue                      # every light; --zone <n> for one
ssgg mouse save --yes                      # Rival 600: keep the current settings after unplugging
```

**DPI** is the pointer speed: a higher number moves the pointer further for the same hand movement.
**Polling rate** is how often the mouse tells the computer where it is; 1000 is the usual choice for games.

What stays after you unplug the mouse depends on the model:

- **Rival 3 Gen 2**: keeps its DPI by itself, which is why `ssgg mouse dpi` asks for `--yes`. The old DPI steps are
  replaced and cannot be read back. Colour and polling rate go back to the mouse's own after unplugging.
- **Rival 600**: forgets everything unless you run `ssgg mouse save --yes`. Saving a colour replaces the lighting
  effect GG stored in the mouse, and `ssgg` cannot put that effect back.

These two mice are tested on real hardware. Aerox, Prime and Rival 5 mice use the same commands but are not tested
yet.

## Headsets

```bash
ssgg headset status          # battery, charging, game/chat balance
ssgg headset sidetone 50     # how loud you hear your own voice, 0 to 100
ssgg headset mic-volume 80   # 0 to 100
ssgg headset auto-off 10     # turn off after 10 idle minutes
```

Tested on the Arctis Nova 7 Gen 2. Other Arctis Nova 3, 4, 5, 7, Nova Pro and Arctis 7+ headsets use the same
commands but are not tested yet. Older Arctis headsets (1, 5, 7, 9, Pro) are recognised, but there are no settings
for them yet.

## USB polling rate on Linux

`ssgg mouse poll-rate` changes the setting inside the mouse. `ssgg pollrate` instead changes how often Linux asks the
device, for any keyboard or mouse. It needs `sudo` and is experimental.

```bash
ssgg pollrate status
sudo ssgg pollrate mouse 1000
sudo ssgg pollrate keyboard 1000 --persistent   # also after a reboot
```

Windows does not allow this; there `ssgg pollrate status` says the driver does not support it.
