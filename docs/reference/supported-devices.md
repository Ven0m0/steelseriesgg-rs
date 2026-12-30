---
title: Supported devices
description: Keyboards, mice and headsets, and how well each is tested.
---

## Supported Devices

### Keyboards
- Apex Pro TKL 2023 wired (`0x1628`): confirmed on hardware (Windows; Linux untested)
- Apex Pro (2024) (`0x1640`): lighting confirmed on hardware (Linux, 2026-11-02; ISO-DE only)
- Apex Pro TKL (2024) wired (`0x1642`): solid colour confirmed on hardware (Linux, 2026-12-12; ISO-DE only)
- Apex 5 (2024) (`0x1650`): lighting frame confirmed by a user report (Linux, 2026-11-15; US), ssgg's own frame not yet replayed
- Apex (legacy 5-zone, `0x1202`): solid colour, five zone colours (`ssgg rgb zones`) and brightness confirmed on
  hardware (Linux, 2026-12-14)
- Apex Pro TKL 2023 wireless (`0x1630`): experimental, pending hardware confirmation
- Apex 3 / Apex 3 TKL
- Apex 5
- Apex 7 / Apex 7 TKL
- Experimental, never run on hardware (community-fork protocol data): legacy Apex siblings `0x1204`, `0x1206`,
  `0x1208`, `0x120A`, Apex 9 TKL / Mini, Apex M750 (solid colour only),
  Apex 5 / Apex 7 TKL / Apex Pro TKL lighting

### Mice (`ssgg mouse`)
- Rival 3 Gen 2 (wired, `0x1870`), tested on hardware (Linux, 2026-11-17/18; Windows untested): DPI, DPI stages (2
  with the first active, 4 with the second; other combinations untested), poll rate (125 and 1000 Hz), colour on all
  zones or one, firmware version. `ssgg` sends no save command to this mouse (`ssgg mouse save` refuses on its
  family), but it keeps its DPI stages after unplugging, so `ssgg mouse dpi` needs `--yes`; colour and poll rate
  return to the mouse's own.
- Rival 600 (`0x1724`), tested on hardware (Linux, 2026-11-25 to 12-04): DPI presets 1 and 2, poll rate (125 to 1000
  Hz), colour on all eight LEDs and on each LED alone (`--zone` 1 to 8), and `ssgg mouse save --yes`, which writes the
  running settings to the mouse's memory (a faster DPI, by feel, and 500 Hz survived a replug, the GG lighting effect
  and rapid-fire binding stayed, 2026-12-04; a colour sent by `ssgg` and saved replaces the GG lighting effect, which
  `ssgg` cannot write back). Without the save, after a replug the mouse did not keep DPI 6400, 400 or 3200 (or 3200 on
  preset 2) or a polling rate of 125 Hz that `ssgg` sent (other values untested) and came back with its own stored
  lighting and its GG rapid-fire binding. DPI preset 2, the speed after the DPI button, works too (2026-12-04, owner's
  feel; set from the Mouse tab of `ssgg-gui`, the frame `ssgg mouse dpi <value> --preset 2` sends). Untested: the
  Rival 600 Dota 2 Edition (`0x172E`).
- Experimental, never run on hardware (community-fork protocol data): Aerox 3 / 5 / 9 (incl. wireless), Prime Mini /
  Prime Wireless, Rival 5: DPI, poll rate, colour, battery.

### Headsets
- Arctis 1 / Arctis 1 Wireless
- Arctis 5 / Arctis 7 / Arctis 7 (2019 Edition)
- Arctis 9 / Arctis Pro / Arctis Pro Wireless
- Arctis Nova Pro / Arctis Nova Pro Wireless
- Arctis Nova Pro Omni (PID `0x2290` - pending hardware confirmation)
- Arctis Nova 5 / Arctis Nova 3 / Arctis Nova 1
- Arctis Nova 7 family (experimental, `ssgg headset`: status, sidetone, auto-off, mic volume; 34 PIDs, also covering
  the Arctis 7+, Nova 4, Nova 5 / Nova 3 Wireless and Nova Pro families; all four confirmed on the Nova 7 Gen 2 `0x227E`)
