---
title: Lighting
description: Colours, brightness, effects and single keys.
---

Everything on this page also works from the **Lighting** page of the desktop app. Quit SteelSeries GG first, or it
changes the lighting back within a second.

## One colour

```bash
ssgg rgb color red
ssgg rgb color "#ff5500"
ssgg rgb off
```

Colours are a hex code (`ff5500` or `#ff5500`) or a name: `red`, `green`, `blue`, `white`, `black`, `off`, `cyan`,
`magenta`, `yellow`, `orange`, `purple`, `pink`.

## Brightness

```bash
ssgg rgb brightness 80    # 0 to 100 percent
```

## Effects

```bash
ssgg rgb effect breathing --speed 1.5
ssgg rgb effect spectrum
ssgg rgb effect wave
```

| Effect | What you see |
|--------|--------------|
| `static` | One colour, no movement |
| `breathing` | The light slowly fades in and out |
| `spectrum` | The whole keyboard cycles through the colours |
| `wave` | A rainbow moves across the keyboard |
| `off` | All lights off |

On most newer keyboards the computer draws the animation and sends it to the keyboard 25 times a second. The effect
then runs while the command runs; press Ctrl-C to stop it, and the keyboard keeps the last picture. To keep an effect
running in the background, use the [daemon](configuration.md#the-daemon).

## Single keys

```bash
ssgg rgb perkey set-key W red
ssgg rgb perkey set-keys "W:red,A:green,S:blue,D:green"
```

Key names are the labels on the keys (`A`, `Enter`, `Space`, `F1`, ...). The other keys keep their colour.

## Zones on the original Apex

The original Apex has five light zones instead of single keys. Give one colour per zone, in this order: main keys,
arrows and number pad, top row, side macro keys, logo.

```bash
ssgg rgb zones ff0000 00ff00 0000ff ffff00 ff00ff
```

## Give the lighting back to the keyboard

```bash
ssgg rgb release
```

On the Apex Pro TKL 2023 this ends the computer's control, and the keyboard goes back to the lighting stored in it.
Unplugging the keyboard usually does the same.
