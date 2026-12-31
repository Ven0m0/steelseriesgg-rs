---
title: Supported devices
description: Every keyboard, mouse and headset, and what is tested on each.
---

**Tested** means someone ran it from `ssgg` on that device and it worked. **Not tested** means it should work, but
nobody has tried it on the device yet. See [Test status](protocol-status.md) for the details, and
[Help test a device]({{ '/guides/troubleshooting.html' | relative_url }}#help-test-a-device) if you own one.

`ssgg devices` shows the model name and a product ID for each device; the ID tells apart models with similar names.

## Keyboards

| Keyboard | What is tested | Notes |
|----------|----------------|-------|
| Apex Pro TKL (2023), wired | Colours, single keys, brightness, effects, giving the lighting back; key depth and Rapid Trigger; changing what a key does; reading the stored profiles; pictures on the screen | Tested on Windows, not yet on Linux. Writing a stored profile is experimental. |
| Apex Pro TKL (2024), wired | One colour on all keys; key depth | Tested on a German (ISO) board. Single keys, brightness, the screen and the Cyber and Steel editions are not tested. |
| Apex Pro (2024) | Colours, single keys, brightness | Tested on a German (ISO) board. Editing stored profiles is experimental. |
| Apex Pro TKL (older model) | Colours, single keys, brightness, lights off, wave effect | Tested on Linux. |
| Apex Pro (original) | Colours, single keys, wave and spectrum effects, lighting restored by the daemon | Tested on Linux, German (ISO) board. Brightness and lights off not tested. |
| Apex (original, 5 zones) | One colour, a colour per zone, brightness | Tested on Linux. The Apex 300, 350 and Guild Wars 2 editions are not tested. |
| Apex 7 | Reading and writing its stored profiles | Tested on Linux. Lighting is not tested. |
| Apex 5 (2024) | - | A user's test showed the right kind of lighting command; `ssgg`'s own is not tested yet. |

Not tested yet: Apex Pro TKL (2023) Wireless, Apex Pro TKL Wireless (2024), Apex Pro Mini, Apex Pro Mini (2024),
Apex Pro Mini Wireless, Apex 9 TKL, Apex 9 Mini, Apex 7 TKL, Apex 7 (2024), Apex 5, Apex 3, Apex 3 TKL, Apex 150 and
Apex M750 (one colour only).

The Mini keyboards only have the US key layout so far: on other layouts some keys stay dark.

## Mice

| Mouse | What is tested | Notes |
|-------|----------------|-------|
| Rival 3 Gen 2 (wired) | DPI, DPI steps for the DPI button, polling rate 125 and 1000, colour on all or one light, firmware version | Tested on Linux. The mouse keeps its DPI after unplugging; colour and polling rate go back to its own. |
| Rival 600 | DPI for both DPI button positions, polling rate, colour on all or one of its eight lights, saving the settings into the mouse | Tested on Linux. Without `ssgg mouse save` it forgets everything when unplugged. |

Not tested yet: Rival 600 Dota 2 Edition, Rival 5, Aerox 3, Aerox 5, Aerox 9 (wired and wireless), Prime Mini,
Prime Mini Wireless and Prime Wireless. The older Rival 3, Prime and Prime+ are not supported.

## Headsets

| Headset | What is tested | Notes |
|---------|----------------|-------|
| Arctis Nova 7 Gen 2 | Battery, charging, game/chat balance, sidetone, mic volume, auto power-off | Tested on Linux. |

Not tested yet: the rest of the Arctis Nova 7 family (Nova 7, 7X, 7P, the special editions), Arctis 7+, Arctis Nova
4 and 4X, Arctis Nova 5, Arctis Nova 3 (wired and wireless), Arctis Nova Pro and Nova Pro Wireless. The Nova 5 has
no game/chat balance.

Recognised, but no settings yet: Arctis 1, Arctis 1 Wireless, Arctis 5, Arctis 7 (2018 and 2019), Arctis 9, Arctis
Pro, Arctis Pro Wireless, Arctis Nova 1 and Arctis Nova Pro Omni.
