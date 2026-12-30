---
title: RGB lighting
description: Colours, effects, per-key frames and brightness.
---

## List devices

```bash
ssgg devices
```

## RGB lighting

Set a static color:
```bash
ssgg rgb color red
ssgg rgb color "#ff5500"
```

Set brightness:
```bash
ssgg rgb brightness 80
```

Apply effects:
```bash
ssgg rgb effect breathing --speed 1.5
ssgg rgb effect spectrum
ssgg rgb effect wave
```

Available effects: `static`, `breathing`, `spectrum`, `wave`, `off`. On a direct-mode keyboard the effect runs in
the foreground until Ctrl-C; on other keyboards it is saved for the daemon to animate.

Per-key and per-zone colours:
```bash
ssgg rgb perkey set-key W red
ssgg rgb perkey set-keys "W:red,A:green,S:blue"
ssgg rgb zones ff0000 00ff00 0000ff ffff00 ff00ff   # legacy Apex 5-zone boards
ssgg rgb release                                    # Apex Pro TKL 2023: hand lighting back to the board
```
