# SteelSeries devices: product IDs and keyboard HID protocol

Research reference. Source code wins over this file: product IDs live in `product_ids` (`src/devices/mod.rs`),
command codes and report layouts in `src/devices/hid_reports.rs`, command status in
`.claude/rules/experimental-protocol.md`. The Apex Pro TKL 2023 wired (`0x1628`) wire protocol is in
[apex-pro-tkl-2023-gg-capture.md](apex-pro-tkl-2023-gg-capture.md).

All SteelSeries devices use VID `0x1038`.

---

## Product IDs from GG firmware

PIDs below come from the GG 111.0.0 firmware folder names, which encode `(VID << 16) | PID` (checked
2026-05-26). Only the low 16-bit USB PID is listed. A GG name is not proof that ssgg can drive the device.
Which PIDs ssgg registers, and the known naming problems (`ARCTIS_1` is GG's `arctis_7_2018_tx`,
`ARCTIS_NOVA_PRO` is the wireless TX dongle, `0x12CF` / `0x12E4` / `0x12EA` / `0x12EE` are not in GG
firmware), are commented in `product_ids`.

GG names PID `0x1628` `apex_pro_tkl_2022` regardless of the retail year.

### Keyboards

| PID | GG firmware name |
|-----|-----------------|
| 0x1200 | apex-raw |
| 0x1202 | apex |
| 0x1204 | guildwars2-keyboard |
| 0x1206 | apex-350 |
| 0x1208 | apex-300 |
| 0x120A | hp_omen_apex-350 |
| 0x1600 | apex_m800 |
| 0x1607 | apex_m500 |
| 0x160C | apex_m400 |
| 0x160E | apex_100 |
| 0x1610 | apex_pro |
| 0x1612 | apex_7 |
| 0x1614 | apex_pro_tkl |
| 0x1616 | apex_150 |
| 0x1618 | apex_7_tkl |
| 0x161A | apex_3 |
| 0x161C | apex_5 |
| 0x161E | apex_pro_mini |
| 0x1620 | apex_9_mini |
| 0x1622 | apex_3_tkl |
| 0x1624 | apex_pro_mini_wireless_dongle |
| 0x1626 | apex_pro_mini_wireless |
| 0x1628 | apex_pro_tkl_2022 |
| 0x1630 | apex_pro_tkl_wireless_dongle |
| 0x1632 | apex_pro_tkl_wireless |
| 0x1634 | apex_9_tkl |
| 0x1640 | apex_pro_2024 |
| 0x1642 | apex_pro_tkl_2024 |
| 0x1644 | apex_pro_tkl_wireless_2024_dongle |
| 0x1646 | apex_pro_tkl_wireless_2024 |
| 0x1648 | apex-pro-mini-2024 |
| 0x1650 | apex_5_2024 |
| 0x1652 | apex_7_2024 |
| 0x1660 | apex_pro_tkl_2024_cyber |
| 0x1662 | apex_pro_tkl_2024_steel |

#### Wired Gen 3 siblings of `0x1628`: capability table `[EXPERIMENTAL]`

`src/devices/keyboards/model_caps.rs` holds one row per board, derived from GG's decrypted device specs
(2026-11-11); only `0x1628` is confirmed on hardware, every other row is untested. Commands outside a row are
refused before anything is sent. Mapping counts are the keys of a base or meta layer; analog counts are keys with
hall switches. "Spec lighting keys" is the layout GG lights, not necessarily the frame `ssgg` sends (the
2024 TKLs send a 645-byte frame with the 85-key spec layout; `0x1634` sends a 513-byte frame with the 84-key wired
2023 table; `0x1620` sends the 61-key Mini frame, US layout only; the 112-key `TKL_KEYS` table is the Gen 1 frame's
only).

| PID | Feature report | Mapping keys | Analog keys | Second layer | OLED | Spec lighting keys |
|-----|----------------|--------------|-------------|--------------|------|---------------|
| 0x1628 | 645 | 91 | 68 | yes | yes, row-major | 84 |
| 0x1642, 0x1660, 0x1662 | 645 | 91 | 68 | yes | yes, column-packed `[EXPERIMENTAL]` | 85 (+ `0xFB`) |
| 0x161E, 0x1648 | 513 | 68 | 68 | yes | no | 61 |
| 0x1634 (Apex 9 TKL) | 513 | 91 | no live table | no | no | 84 |
| 0x1620 (Apex 9 Mini) | 513 | 68 | no live table | no | no | 61 |

The typed mapping, macro, query, display and profile commands are sized for the 645-byte report, so the 513-byte
boards get only the direct lighting frame. The `00 41` release is allowed only on the hardware-confirmed
`0x1628`; its output report shape is unverified on the other boards. The 2024 Pro TKL boards (`0x1642`, `0x1660`, `0x1662`) have their own raw
hall-threshold tables. Each capability row carries its table (`actuation_points`): the live `38 6x` frames run on
`0x1628` and on `0x1642` (table captured from GG 2026-12-12, confirmed on hardware), and stay off on `0x1660` and
`0x1662` until their tables are known.

The OLED column is not taken from this table: each keyboard row in `src/devices/keyboards/models.rs` carries its
`screen` (family and picture layout, from the OpenGG fork d31ce99d, ported 2026-12-11). `DirectWrite` (`1F 81`/`1F 82`)
on `0x1628` (row-major, confirmed) and `0x1642`/`0x1660`/`0x1662` (column-packed); `GameSense` (`61` picture,
`69` release) on `0x1640`/`0x1650`/`0x1652` (column-packed) and `0x1610`/`0x1612`/`0x1614`/`0x1618`/`0x161C`
(row-major); `Wireless` (`0A`/`0B`, `| 0x40` through the receiver) on `0x1630`/`0x1632` (row-major) and
`0x1644`/`0x1646` (column-packed). Everything but `0x1628` is `[EXPERIMENTAL]`; the on-board image (`38 83`) stays
`0x1628`-only.

**Mini lighting supports US layouts only**, including the Apex 9 Mini (`0x1620`) and Pro Mini
(`0x161E`, `0x1648`). Layout detection is unavailable because the `F2` query is refused on these 513-byte
boards. ISO/UK/JP layouts can leave `0x32` / `0x64` dark and address a nonexistent `0x31`; opening a Mini
logs a warning about this limitation.

### Headsets

| PID | GG firmware name |
|-----|-----------------|
| 0x1240 | siberia_840 |
| 0x1250 | arctis_5 (2017) |
| 0x1252 | arctis_pro |
| 0x1260 | arctis_7_dongle |
| 0x1261 | arctis_7 (2017) |
| 0x1290 | arctis_pro_wireless |
| 0x1292 | arctis_pro_wireless_headset |
| 0x12AA | arctis_5_2018 |
| 0x12AD | arctis_7_2018_tx |
| 0x12AE | arctis_7_2018_rx |
| 0x12B1 | arctis_9x |
| 0x12B3 | arctis_1w_tx |
| 0x12B4 | arctis_1w_rx |
| 0x12B6 | arctis_1x_tx |
| 0x12B7 | arctis_1x_rx |
| 0x12C0 | arctis_9_rx |
| 0x12C2 | arctis_9_tx |
| 0x12CB | arctis_nova_pro |
| 0x12CD | arctis_nova_pro_xbox |
| 0x12D5 | arctis_7p_tx |
| 0x12D6 | arctis_7p_rx |
| 0x12D7 | arctis-7x-tx |
| 0x12D8 | arctis-7x-rx |
| 0x12E0 | arctis_nova_pro_wireless_tx |
| 0x12E2 | arctis_nova_pro_wireless_rx |
| 0x12E5 | arctis_nova_pro_wireless_xbox_tx |
| 0x12E8 | arctis_nova_pro_wireless_xbox_rx |
| 0x12EC | arctis_nova_3 |
| 0x12F0 | arctis_nova_4_rx |
| 0x12F2 | arctis_nova_4_tx |
| 0x12F4 | arctis_nova_4x_rx |
| 0x12F6 | arctis_nova_4x_tx |
| 0x12FA | arctis_nova_pro_v2 |
| 0x2200 | arctis_nova_7_rx |
| 0x2202 | arctis_nova_7_tx |
| 0x2204 | arctis_nova_7x_rx |
| 0x2206 | arctis_nova_7x_tx |
| 0x2208 | arctis_nova_7p_rx |
| 0x220A | arctis_nova_7p_tx |
| 0x220C | arctis_7_plus_rx |
| 0x220E | arctis_7_plus_tx |
| 0x2210 | arctis_7p_plus_rx |
| 0x2212 | arctis_7p_plus_tx |
| 0x2214 | arctis_7x_plus_rx |
| 0x2216 | arctis_7x_plus_tx |
| 0x2230 | arctis_nova_5_rx |
| 0x2232 | arctis_nova_5_tx |
| 0x2238 | arctis_nova_7_diablo_iv_rx |
| 0x2240 | arctis_nova_pro_wireless_v2_rx |
| 0x2244 | arctis_nova_elite_tx |
| 0x2249 | arctis_nova_elite_rx |
| 0x2251 | arctis_nova_5x_rx |
| 0x2253 | arctis_nova_5x_tx |
| 0x2267 | arctis_nova_3_wireless_rx |
| 0x2269 | arctis_nova_3_wireless_tx |
| 0x227C | arctis_nova_7_gen2_rx |
| 0x227E | arctis_nova_7_gen2_tx |
| 0x2288 | arctis_nova_7p_gen2_rx |
| 0x2290 | arctis_nova_pro_omni_tx |
| 0x2296 | arctis_nova_pro_omni_rx |
| 0x2298 | arctis_nova_7p_gen2_tx |
| 0x229C | arctis_nova_7x_gen2_rx |
| 0x229E | arctis_nova_7x_gen2_tx |
| 0x230A | arctis_gamebuds_dongle |
| 0x230C | arctis_gamebuds_case |

### Arctis Nova 7 family protocol [EXPERIMENTAL]

Source: two community forks and GG's decrypted device specs (`base_arctis_7_plus_tx`, `base_arctis_nova_5_tx`,
`base_arctis_nova_pro` and others, named in the code comments). Code: `src/devices/headsets/nova7.rs` (per-PID table
`NOVA7_MODELS`, confirmed PIDs in `HARDWARE_CONFIRMED`) and `HeadsetSettingCommand` / `HeadsetStatusQueryCommand` in
`src/devices/hid_reports.rs`. Every command is Experimental on every PID except the one below (see
`.claude/rules/experimental-protocol.md`).

Hardware results, Arctis Nova 7 Gen 2 `0x227E`, Linux, 2026-10-25 (owner test, GG not running):

- Detection: control collection is interface 3 (usage page `0xFFC0`), picked automatically; the serial is empty.
- Status `00 b0`: percent battery matched an independent reading; the charge byte flipped to charging on USB
  plug-in; ChatMix read -1.00 / +0.02 / +1.00 with the dial at full game / middle / full chat.
- Sidetone `00 39`: step 3 audible, step 0 silent. After a power cycle the headset falls back to its own saved
  level, because the save frame is never sent. Steps 1-2 untested.
- Mic volume `00 37`: recorded mic level -80 dBFS at step 0 and -39 dBFS at step 7 (alternating takes through
  PipeWire). Sidetone does not follow the mic volume. Middle steps untested.
- Auto-off `00 a3`: `01` turned the headset off after about a minute idle, so the value is minutes. `00`
  (disable) was sent but not observed.

- Transport: 64-byte output reports `00 <opcode> <arg>` zero padded (byte 0 is the hidapi report number), on the
  vendor control collection (usage page `0xFFC0`, interface 3 in the forks). `control_score` already ranks that
  usage page first, so no Nova 7 specific selection is needed.
- Commands: sidetone `00 39 <0..=3>`, microphone volume `00 37 <0..=7>`, auto-off `00 a3 <minutes>`,
  status query `00 b0`. The save frame `00 09` persists to the headset and is never sent.
- Status reply (no report ID): `b0 <power> <battery> <charge> <chat game> <chat chat>`. Connected only when
  power is 3 and charge is not 0. Charge 1 or 2 is charging, 3 is not. Battery is 0-100 on percent models and 0-4
  steps (x25) on the 4-step models. ChatMix bytes are 0-100 each.
- No EQ preset or mic mute opcode is known; `ssgg` returns an error for both without sending anything.
- 0x2200, 0x2204 and 0x2208 (the RX dongles) are not in the table and stay on `GenericHeadset`.
- 7P variants (0x220A, 0x2298, 0x22A7) have neither sidetone nor ChatMix. Variants with the 4-step battery:
  0x2202, 0x2206, 0x220A, 0x223A, 0x227A, 0x22A4. Everything else reports percent.
- Arctis Nova Pro Omni (0x2290) has no known protocol and is detect-only.

### Mice: Modern family [EXPERIMENTAL]

Source: a community fork derived from rivalcfg (data licensed WTFPL/GPL, reimplemented here from the facts, with
our own test vectors). Only the wired Rival 3 Gen 2 `0x1870` has been run from `ssgg` on hardware (below): colour on
all zones and on one zone, DPI as one stage, as 2 stages with the first active and as 4 with the second, polling rate
125 and 1000 Hz, the `90 00` and `AB` queries and the echo work there. The rest, and every other model, is Experimental
(see `.claude/rules/experimental-protocol.md`).
Code: `src/devices/mice/` (`modern.rs` holds the per-PID table `MOUSE_MODELS`, `dpi_tables.rs` the sensor code
tables) and the `Mouse*Command` types in `src/devices/hid_reports.rs`. CLI: `ssgg mouse status |
dpi <value>... [--active <n>] --yes | poll-rate <hz> | color <name|hex> [--zone <n>] | info [--poll-rate]`.

Supported (24 PIDs): Aerox 3 `0x1836`; Aerox 3 Wireless `0x1838` (2.4 GHz), `0x183A`, `0x1878`, `0x187A`;
Aerox 5 `0x1850`; Aerox 5 Wireless `0x1852`, `0x1854`, `0x185C`, `0x185E`, `0x1860`, `0x1862`; Aerox 9 Wireless
`0x1858`, `0x185A`, `0x1874`, `0x1876`; Prime Mini `0x184D`; Prime Mini Wireless `0x1848`, `0x184A`; Prime
Wireless `0x1840`, `0x1842`; Rival 3 Gen 2 `0x1870`; Rival 5 `0x183C`, `0x183E`. Every PID in the requested
scope belongs to this family in the fork; none was dropped.

- Transport: output reports `00 <opcode> <args>`; settings are variable in length and not padded by `ssgg`
  (hidapi pads on Windows), the read-only queries are zero padded to 64 bytes. Commands go to one interface per
  model: 3 for everything but the Rival 5, which uses 0. A 2.4 GHz receiver PID sets bit `0x40` on every opcode
  and answers each setting with a 64-byte report that is read and dropped. Commands are spaced 50 ms apart.
- Echo (added 2026-11-16; confirmed on the Rival 3 Gen 2, below): on every PID but a receiver's, `ssgg` reads the answer
  to each setting frame, a 64-byte input report `<opcode> <status>` (status `00` throughout GG's capture of a Rival 3
  Gen 2 and in the contributor's 2026-11-17/18 run, below), with a 50 ms timeout, and prints how many frames were echoed
  and their status (`Echo from the mouse (EXPERIMENTAL): ..`, `Mouse::last_acknowledgements`); a status other than `00`
  has no known meaning. Queued reports are dropped right before each write, after the 50 ms spacing. A missing echo is
  not an error; a failed read is (since 2026-11-24), and its message says the frame was sent. Whether models other than
  the Rival 3 Gen 2 echo is unknown.
- DPI: `00 2D 01 <preset> <code>`; the Rival 3 Gen 2 uses opcode `34` and sends the code once per axis. Preset
  index is 1 on Aerox 3, 0 elsewhere; the Rival 3 Gen 2 takes it 0-based per rivalcfg PR #292 (merged 2026-10-07;
  its author's wired `0x1870` under macOS ignored `34 01 01 08 08` and applied `34 01 00 12 12`), where the fork
  had 1. Ranges: 200-8500 (Aerox 3, Rival 3 Gen 2, TrueMove Core table), 100-18000 in steps of 100 (all others,
  TrueMove Air table), Prime Mini 50-18000 in steps of 50 with a 16-bit little-endian code `dpi / 50`. Off-step
  and out-of-range values are rejected. One value goes out as a single stage (count byte `01`), which in
  rivalcfg's format replaces any stages set before; on the Rival 3 Gen 2 it did (below).
- DPI stages (added 2026-11-16; 2 stages with the first active and 4 with the second confirmed, below), Rival 3 Gen 2
  only: `00 34 <count> <active, 0-based> x1 y1 .. xn yn`, 1 to 5 stages for the DPI button, unpadded (`ssgg mouse dpi
  800 1600 --active 2 --yes`; `--active` is 1-based, so this sends `01`), after rivalcfg master's
  `multidpi_range_choice_xy` handler and its test vector `34 04 00 04 04 08 08 12 12 24 29`; one stage is the single-DPI
  frame byte for byte. Every other model refuses it (no verified multi-stage frame).
- Polling rate: `00 2B <code>`; 125/250/500/1000 Hz is `04 03 02 01` on wired-only models and Rival 5 / Prime
  Mini, `03 02 01 00` on the wireless models.
- Colour: `00 21 <selector> ... <r g b>` once per LED zone. Aerox 3/5 and Rival 3 Gen 2 (3 zones): selector is a
  mask byte with the zone bit, then 3 zero bytes per earlier zone. Rival 5 (10 zones): 16-bit little-endian mask,
  same padding. Wireless Aerox and Prime Wireless: `01 <zone>`. Prime Mini: `00`. A receiver PID sends `61`.
  `--zone <n>` (1-based, added 2026-11-16; confirmed on the Rival 3 Gen 2, below) sends only that zone's frame.
- Battery: `00 92` (`D2` on a receiver PID) on wireless models; reply byte 1 is bit 7 charging, low bits charge
  in 5 percent steps plus one. Levels outside 0-100 decode as unknown.
- Read-only queries (added 2026-11-16; both confirmed on the Rival 3 Gen 2, below), wired-only models (Aerox 3, Aerox 5,
  Prime Mini, Rival 3 Gen 2, Rival 5): `90 00`, the firmware version (reply `90 <ASCII>`), and `AB`, the polling rate
  read back (from Mousework's read-only probe, `mousework/probe.py`), both zero padded to 64 bytes; `ssgg mouse info
  [--poll-rate]`. A reply is matched by its first byte, the opcode (hidapi hands these reports over without a report
  number), other or stale reports are skipped within 8 reads, and a read that times out prints "no reply". `ssgg`
  decodes the `AB` level 1/2/3/4 as 1000/500/250/125 Hz from the byte after the echoed opcode; Mousework reads it from
  the first byte, as if the reply carried no echo, and marks the decoded values of every model of this family
  unverified. The Rival 3 Gen 2 answered `ab 01` at 1000 Hz and `ab 04` at 125 Hz, so there the level follows the echoed
  opcode; levels 2 and 3 and the other models are unverified. The `AB` reply is printed in every case: the first report
  starting with `AB`, or, when none does, the first report read, undecoded. The wireless models are not queried (`ssgg
  mouse info` says "not queried" and sends nothing): Mousework reads their `90` answer over the cable without the echoed
  opcode. A read or write failure ends `ssgg mouse info` with an error.
- Never implemented: the save command `11 00` (writes to the mouse's on-board memory). `ssgg` sends no save, yet the
  Rival 3 Gen 2 keeps its DPI stages across a replug, not its colour or polling rate (below); other models untested.
  There is no DPI read-back, so a DPI command overwrites stages that cannot be read first; `ssgg mouse dpi` therefore
  sends nothing without `--yes` (since 2026-11-24).

Skipped on purpose: reactive and rainbow effects, button mapping, multi-stage sensitivity presets on models other
than the Rival 3 Gen 2, brightness, sleep and dim timers. Not covered, other command sets: Prime and Prime+
(`0x182E`, `0x182C`, `0x182A`, `0x1856`), Rival 3 / Rival 3 Wireless, the older Rival (95-710, except the Rival 600
below), Sensei (310, TEN, [RAW]), Kana v2 and Kinzu v2.

#### Rival 3 Gen 2 (`0x1870`, wired): hardware results

- First result (contributor, Linux, 2026-11-16, a downloaded release binary, firmware not recorded; every release from
  v0.1.9, the first with mice, to v0.1.21 builds the colour frames identically): `ssgg mouse color <colour>` lit every
  LED of the mouse in the requested colour. That code sends one `21 <mask> R G B` frame per zone (`21 01 ..`, `21 02 00
  00 00 ..`, `21 04 00 00 00 00 00 00 ..`), all with the same colour, so this confirms one colour on all three zones
  only. The contributor also saw a white wave run front to back on each click; its source is unknown (rivalcfg names
  `26` the reactive colour, `26 00 00 00 00 00` turning it off, and `27` the default lighting at startup; unverified),
  and `ssgg` has no command for either. Third-party, unverified: rivalcfg's docs say this mouse keeps no colour in its
  on-board memory (only the startup lighting set with `27`), and a comment on rivalcfg issue #249 (2025-07-15, frame not
  given) saw a zone-3 write turn zones 1 and 2 off; the contributor's all-zone result, whose last frame was the zone-3
  one, did not show that for `ssgg`'s frame.
- Second run (contributor, Ubuntu 24.04 on X11, firmware `1.1.6 +e57ff6a1`, 2026-11-17/18 in local time, UTC+3: the
  queries, the polling rate and `dpi 400` on the 17th, the rest after midnight; a local build of these mouse changes
  (unreleased, after v0.1.21; it reports 0.1.21) with the 0-based DPI preset, the queries and the echo, none of which is
  in a release yet; no `sudo`, through a udev access rule). Every setting frame was echoed with status `00`.
  - `ssgg mouse info` answered firmware `1.1.6 +e57ff6a1`, GG's string; `--poll-rate` answered `ab 01` (1000 Hz).
  - Polling rate, counted reports: `poll-rate 125` took about 4990 per 5 s down to 625, and the read-back answered
    `ab 04`; `poll-rate 1000` brought it back to 4920.
  - DPI, by the contributor's feel (the DPI itself was not measured): `dpi 400` slower, `dpi 3200` faster.
    `dpi 800 1600` started on the slower stage and the DPI button toggled two speeds; `dpi 400 800 1600 3200
    --active 2` started on 800, and the button cycled four speeds and wrapped. The mouse lights a colour per stage
    position when the stage changes (1 magenta, 2 probably blue, 3 green, 4 yellow); the frame carries no colour, so
    it comes from the mouse.
  - Colour: `color red`, `yellow` and `off` reached all three zones. `--zone 1` lit the front, `--zone 2` the
    middle, `--zone 3` the rear, each leaving the zones set before as they were (after the zone 1 write the middle
    looked magenta, which the contributor took for the red and blue light mixing; rivalcfg names the zones top, middle
    and bottom). The white click wave stays, also with the lights off.
  - Replug (5 s unplugged), right after `color red`, `dpi 400` and `poll-rate 125` (2026-11-18, 02:08 local, each
    echoed `00`): the colour came back as the mouse's own rainbow effect, not red, and the polling rate as about
    1000 Hz (4902 per 5 s), not 125, but the DPI stayed. The single stage at 400 sent just before survived, and the DPI
    button no longer changed the speed, so it had replaced the four stages set earlier. After the four stages were
    restored and the mouse replugged again, all four came back. The contributor reports that the mouse comes back on the
    stage last picked with the button (2026-11-18; which stage that check used is not recorded). No save command was
    sent; whether the firmware stores each DPI frame at once or later is unknown. The stages the mouse held before the
    test are lost: there is no DPI read-back.
  - Untested: 250 and 500 Hz, 3 or 5 stages, 2 stages with the second active, 4 stages with another active, sleep, a
    power cycle other than a replug.
- GG's capture of this mouse (the USBPcap text attached to rivalcfg issue #249, 2025-07-29: GG opening the mouse on
  Windows; the PID comes from the issue, the capture does not decode the descriptors), in order: `90 00`, answered
  `90 31 2e 31 2e 36 20 2b 65 35 37 66 66 36 61 31` (`1.1.6 +e57ff6a1`); `2a 01 00 00 00 00 02 ..` (rivalcfg: the
  button mapping, unverified); `21 07 0b 00 21 0b 00 21 0b 00 21`, all three zones in one frame (mask `07`, then one
  RGB triple per zone), a form `ssgg` does not send; `34 01 00 3e 3e`, one stage at 2700 DPI with preset byte 0, as
  `ssgg` now builds it (unit test); `26` and zeros (rivalcfg: reactive colour off, unverified); `2b 01` (1000 Hz);
  then `11 00`, the save to on-board memory, which `ssgg` never sends. Every frame went out as a 64-byte
  zero-padded `SET_REPORT` on interface 3 (`ssgg` sends its settings unpadded) and was answered on endpoint 0x84:
  each setting with `<opcode> 00` 1-2 ms later, the `11 00` save after 28 ms, the `90 00` query with the version.
  After the DPI frame an unsolicited `ad 01 00 3e` arrived on endpoint 0x83, another interface.

### Mice: Rival 600

Source: rivalcfg 4.17.0, profile `rivalcfg/devices/rival600.py` and the `rgbgradient` handler; the frames are
byte-identical to rivalcfg's own output. PIDs `0x1724` (Rival 600) and `0x172E` (Dota 2 Edition), commands on
interface 0 (usage page `0xFFC0`), 50 ms apart. Code: `src/devices/mice/rival600.rs` and the `Rival600*Command` types
in `src/devices/hid_reports.rs` (tags `0xF9`, `0xF7`, `0xF8`, `0xFD`). CLI as above plus `--preset <n>`, without DPI
stages, `--active` or the `info` queries; `ssgg mouse dpi` sets preset 1, `ssgg mouse dpi <value> --preset 2` preset 2
(rivalcfg's `sensitivity2`); neither needs `--yes` on the `0x1724` (both need it on the untested `0x172E`); `ssgg
mouse save --yes` (Rival 600 only) sends the save.

| Setting | Frame | Status |
|---|---|---|
| DPI preset | output `00 03 00 <preset 1/2> <dpi / 100 - 1> 00 42`, 100 to 12000 in steps of 100 | Preset 1 confirmed on `0x1724` (tested at 400, 800, 3200 and 6400 DPI); 6400, 400 and 3200 not kept after a replug without `ssgg mouse save`; preset 2 confirmed on `0x1724` (2026-12-04: a lower value slowed the pointer once the DPI button switched to it, owner's feel); 3200 on preset 2 not kept after a replug without the save (2026-12-04) |
| Polling rate | output `00 04 00 <4/3/2/1>` for 125/250/500/1000 Hz | Confirmed on `0x1724`, all four rates; 125 Hz not kept after a replug without `ssgg mouse save` (2026-12-04), 500 Hz kept with it |
| LED colour | feature `00 05 00` + 28-byte header + `<RGB> <RGB> 00`, one frame per LED 0-7 (wheel, logo, left/right strip top, middle, bottom) | Confirmed on `0x1724` for all eight LEDs and for each LED alone; not kept after a replug without the save; one colour on all LEDs, and colours per zone set from the Mouse tab of `ssgg-gui`, kept with it |
| Save | output `00 09 00`, `ssgg mouse save --yes` | Confirmed on `0x1724` (2026-12-04): a faster DPI (1600, owner's feel) and 500 Hz survived a replug, the GG lighting effect and rapid-fire binding stayed; a steady blue sent by `ssgg` and saved survived a replug in place of the GG effect (`ssgg` cannot write the effect back); both DPI presets and zone colours set from the Mouse tab of `ssgg-gui` and saved from its Save form also stayed (DPI by the owner's feel, not measured; colours by eye, 2026-12-04) |
| Button mapping `31 00` | - | Not implemented: in rivalcfg the mapping rewrites all seven buttons at once |

#### Rival 600 (`0x1724`, wired): hardware results

Linux, owner present. 2026-11-25: DPI preset 1 at 400, 3200 and 800 changed the pointer speed; polling rate measured
on evdev at 999 Hz before any command, 500 Hz after `poll-rate 500` and 997 Hz after `poll-rate 1000`; a steady colour
lit all eight LEDs. 2026-11-27: 125, 250 and 1000 Hz measured as 125, 250 and 999-1000 Hz (median gaps 8 / 4 / 1 ms);
`--zone 1` lit only the wheel, `--zone 8` only the right strip's bottom LED; DPI 6400 changed the pointer speed, and
after a replug the mouse came back at 800 DPI (owner's feel; not measured), not 6400, with its stored lighting effect
and its GG rapid-fire binding on the thumb button. 2026-12-04: with all LEDs off first, `--zone` 2 to 7 each lit only
their own LED, in rivalcfg's order (logo, then left/right strip top, middle, bottom); `dpi 400` slowed the pointer and
`poll-rate 125` gave a median gap of 8.9 ms (counted on hidraw, interface 1); after a replug the mouse came back at
its usual speed (not 400; owner's feel), at 999 Hz (gap 1.00 ms) and with its stored lighting effect; then `dpi 3200`
made the pointer clearly faster, and after a replug it came back at the same usual speed (owner's feel). On
2026-12-04, 400 and 3200 each stayed set for at least tens of seconds before the replug (the owner checked the speed
first), longer than an on-board save takes (owner's estimate: at most 1-2 s), and each time the mouse came back at the
same speed. So after a replug it returns to its stored DPI (800 by the owner's feel), not to the last value `ssgg`
sent. Without the save, other DPI values and polling rates were not tested across a replug. Also 2026-12-04: after
`dpi 400` the DPI button switched to the other, faster preset and back to the slow preset 1, so `ssgg mouse dpi`
changes preset 1 only. Save, 2026-12-04: after a replug, `dpi 1600 --yes`, `poll-rate 500` (gap 2.00 ms) and `mouse
save --yes`; after the next replug the pointer stayed clearly faster (owner's feel), the rate stayed at 500 Hz (gap
2.00 ms), and the GG lighting effect and rapid-fire binding stayed. `dpi 800 --yes`, `poll-rate 1000` and `save --yes`
then brought back the usual speed (owner's feel) and 1000 Hz (987 Hz) after a replug. Then `mouse color blue` and
`save --yes`: after a replug all LEDs were steady blue in place of the GG lighting effect, and rapid fire still worked
(`ssgg` cannot write the effect back). Preset 2 (`--preset 2`), 2026-12-04: a lower value sent to it from the Mouse
tab of `ssgg-gui` slowed the pointer once the DPI button switched to it (owner's feel; value not recorded). Later the
same day the owner set both presets and zone colours from the tab, saved them with its Save form and replugged: both
presets and the zone colours stayed (DPI by the owner's feel, not measured; colours by eye; values not recorded, but
different from the ones stored before, with different colours on different zones). Later the same day, `ssgg mouse dpi
3200 --preset 2` from the CLI (no `--yes`, no save) made preset 2 clearly faster once the DPI button switched to it;
after a replug preset 2 was back at the 400 DPI the owner had stored on it (the owner's stored value; the speed by the
owner's feel), so preset 2, like preset 1, keeps no DPI change without a save. `0x172E` is untested.

---

## Keyboard HID protocol

The per-code status of record is the table in `.claude/rules/experimental-protocol.md`; it is complete and wins
over this page. Summary of what has been replayed on hardware from this project:

- the wired Apex Pro TKL 2023 (`0x1628`, fw 1.19.7, Windows, 2026-11-10): `0x40` lighting frames, `0x41`
  release, `0x1F` OLED, `38 61` layer 0, `38 83` onboard image and the `83 01` profile read-back (details in
  the capture note); Linux untested;
- the Apex Pro (2024) `0x1640` `0x3A` frame (ISO-DE, Linux, 2026-11-02);
- the legacy Apex on-board profile frames on an Apex 7 (`0x1612`) under Linux, 2026-10-20 - `90` firmware
  poll, `85` pull, `83` payload read, `88` file open, `03 00` resource-buffer write, `05` push, `EB` commit,
  `89` profile deploy.

Every other code is `[EXPERIMENTAL]` or `[PLACEHOLDER]` unless the rules file says otherwise.

### Control endpoint

Discovery picks the control collection by usage page (`control_score`, `src/devices/discovery.rs`):
`0xFFC0` first, then any other vendor page (`>= 0xFF00`), then a per-PID interface fallback. On `0x1628`
the control collection is interface 1, usage page `0xFFC0`, output report 65 bytes, feature report 645
bytes (measured on Windows 2026-08-18; `STEELSERIES_CONTROL_USAGE_PAGE` in `src/devices/mod.rs`).
Interface 4 is vendor page `0xFFC1`, input only. The full 10-collection list is the
`apex_pro_tkl_2023_table()` test fixture in `discovery.rs`. Other models are unverified. `[EXPERIMENTAL]` The Apex M750 (`0x0616`) exposes many interfaces and only interface 2 is used (fork, untested): `control_score` accepts no other interface for it, preferring its vendor-defined collection.

### Report format

Keyboard output reports are 65 bytes: report ID `0x00`, command byte, data, zero padding
(`KEYBOARD_REPORT_SIZE`). Headset reports are 64 bytes without a report ID. Lighting frames for the
2023/2024 Apex Pro TKL family are feature reports: 645 bytes on `0x1628`, `0x1642`, `0x1660`, `0x1662`; 513 on
`0x1634`, `0x1620`, `0x161E`, `0x1648`; 642 on the wireless boards; 643 for the Gen 1 `0x3A` frame.

### Command codes

This table is the legacy command set only. Codes it omits (`0x41`, `0x1F`, `0x38`, `0x36`/`0xB6`/`0xB7`, `0x35`,
`0x75`, `0x02`/`0xB1`/`0xB2`/`0x34`, Gen 3 `0x83 01`) are listed in `.claude/rules/experimental-protocol.md`, which is
the complete table.

| Code | Name in code | Status | Notes |
|------|--------------|--------|-------|
| `0x09` | `Apply` | `[EXPERIMENTAL]` | `[00 09 00 ..]`. Code comments say it makes the 2023 controller fall back to its stored profile, so `ApexProTkl2023::apply()` skips it in direct mode. |
| `0x21` | `RgbControl` | `[EXPERIMENTAL]` | `[00 21 zone R G B ..]`, zone `0xFF` = all. Does nothing on the Apex 3 TKL (issues #173, #257). Not used on `0x1628`: zone colours go through the `0x40` frame (first colour only). |
| `0x22` | `Brightness` | `[EXPERIMENTAL]` | `[00 22 level ..]`, level 0-100. Not sent to the Apex 3 TKL (OpenRGB's 8-zone dialect reads `0x22` as rainbow wave). GG scales RGB in software on `0x1628`. |
| `0x23` | `PerKeyRgb` | `[PLACEHOLDER]` | Real per-key command for non-2023 models is unknown. |
| `0x23` | `Apex8ZoneBrightnessCommand` | `[EXPERIMENTAL]` | Apex 3 TKL brightness `[00 23 level ..]`, level `0x00`-`0x10` scaled from 0-100 (OpenRGB `SteelSeriesApex8ZoneController`). Sent by `rgb brightness` on `0x1622`. |
| `0x25`, `0x26` | `ReactiveMode`, `ColorShift` | `[EXPERIMENTAL]` | Enum values only; the uncalled `Apex3Tkl` helpers (and the `0x24` OSD helper) were removed on 2026-10-15. |
| `0x2D` | `ActuationControl` | Not sent | Old actuation guess, dropped 2026-12-11: none of GG's keyboard specs send it, and `ssgg actuation` refuses boards without `can_set_actuation_live`. GG does not use it; it writes actuation through the on-board profile blob (capture note). |
| `0x40` | `Apex2023Direct` | confirmed (`0x1628`) | Lighting frame `40 54 [usage R G B] x84`, feature report. Used for `rgb color` and `rgb perkey` on `0x1628`; status details in the rules file, Linux untested. See the capture note. |
| `0x40` | `Apex2023Direct` (other PIDs) | `[EXPERIMENTAL]` | The Apex 9 TKL `0x1634` takes the same frame in a 513-byte report with the `0x1628` key table (84 keys, count byte `0x54`), no init and no firmware poll (GG 125 spec via OpenGG ffa4ae08, 2026-12-09, untested). The Apex Pro TKL (2024) `0x1642` and its Cyber / Steel siblings `0x1660` / `0x1662` take it in 645 bytes with the spec's 85-key layout (count byte `0x55`), no init (GG 125 spec via OpenGG ffa4ae08, 2026-12-09, untested). The Apex 9 Mini `0x1620` and the Apex Pro Mini `0x161E` / `0x1648` take it in 513 bytes with the Mini layout (61 keys, count byte `0x3D`), no init, `[EXPERIMENTAL]`, GG spec, untested. |
| `0x3A` | `ApexGen1Direct` | confirmed (`0x1610`, `0x1614`, `0x1640`), `[EXPERIMENTAL]` elsewhere | Original Apex Pro `0x1610` direct frame: 643-byte feature report `00 3A N [usage R G B] xN` on interface 1, no init (OpenRGB `SteelSeriesApexController`, Gen 1). Confirmed on `0x1610` by issue #372 (ISO-DE, Linux, 2026-12-06, firmware not recorded: solid colours, wave/spectrum streaming, per-key named keys); the ISO keys and brightness are untested there. The same frame is routed to Apex 5 `0x161C`, Apex 7 TKL `0x1618`, Apex Pro TKL `0x1614` and Apex Pro (2024) `0x1640` from a community fork's table; unverified except on `0x1614` (solid colour, brightness, off, per-key and 25 fps effects, Linux, 2026-12-02, firmware 4.8.1) and `0x1640`, where solid-colour and per-key frames were confirmed on hardware (ISO-DE, firmware 4.16.8, Linux: all 106 keys lit at their HID usage; the Gen 3 `0x40` frame did nothing there). Apex 5 (2024) `0x1650` is routed the same way after issue #339 (user report, Linux, 2026-11-15, US, KBD fw 2.2.3: a hand-built 108-usage `3A` frame lit it; `4B` + `40` only blinked, `61` did nothing, `6C 00 01` not needed); ssgg's own 112-key frame has not been replayed. The Apex 7 `0x1612` and Apex 7 (2024) `0x1652` get the same frame per GG's 125 spec via OpenGG ffa4ae08 (2026-12-09), untested. |
| `0x8E` | `ApexMDirect` | `[EXPERIMENTAL]` | Apex M750 `0x0616` direct frame, 513-byte feature report on interface 2: header `00 00 00 01 8E 01 03 06 16`, then 132 `R G B` slots from index 9. The slot-to-key map is unknown, so `ssgg` fills every slot (solid colour and off only). Community fork, untested (issue #276). |
| `0x01` | `ApexMEnable` | `[EXPERIMENTAL]` | Apex M750 enable sequence, three 513-byte feature reports sent once before the first frame, all zero but (index 0 is the report ID): `[4]=01 [6]=85`; `[4]=03 [5]=01 [7]=FF`; `[4]=01 [6]=85 [7]=FF`. `0x01` is only byte 4 of the first and third; the three share no leading byte. Community fork, untested. |
| `0x4B` | - | Not sent | OpenRGB's Gen 3 init feature report. Removed 2026-12-11: no model sends it (GG 125 spec via OpenGG ffa4ae08, 2026-12-09, untested); through a 2.4 GHz receiver `00 4B` is the wireless OLED release. |
| `0x61` / `0x21` | `CommandCode::Apex2023DirectWireless` / `RgbControl` (`DirectFrameCommand`) | `[EXPERIMENTAL]` | Direct frame of the wireless boards, 642 bytes, no init: `0x61` through the receiver (`0x1630`, `0x1644`, `0x1624`), `0x21` over the cable (`0x1632`, `0x1646`, `0x1626`); key tables: `0x1628`'s 84 keys on `0x1630` / `0x1632`, the 2024 TKL's 85 on `0x1644` / `0x1646`, the Mini's 61 on `0x1624` / `0x1626` (GG 125 spec via OpenGG ffa4ae08, 2026-12-09, untested). A community fork's code comment reported `0x61` over the cable on `0x1646`; no test record in this repo. |
| `0x83` | `OnboardBufferRead` | confirmed (`0x1612`) | `83 \| 00 \| buffer offset u16 \| size u16` feature report, answered by the 642-byte `GET_REPORT` read-back. Reads a profile slot (`ssgg onboard read`). |
| `0x85` | `OnboardPayloadPull` | confirmed (`0x1612`) | `85 \| 00 \| file id u16 \| file offset u32 \| size u16`: file into the resource buffer. Answered only by the keyboard's ordinary input report (flow control). |
| `0x88` | `OnboardFileOpen` | confirmed (`0x1612`) | `88 \| 00 \| file id u16`: open the profile file a write is about to push, answered `88 01 …`. |
| `0x03` (legacy header `03 00`) | `OnboardBufferWriteCommand` | confirmed (`0x1612`) | `03 \| 00 \| buffer offset u16 \| size u16 \| data` in the 642-wire-byte feature report: half of one 1024-byte write window. No reply of its own. |
| `0x05` | `OnboardPayloadPush` | confirmed (`0x1612`) | `05 \| 00 \| file id u16 \| file offset u32 \| size u16`: buffer into the profile file, answered `05 01 …`. |
| `0xEB` | `OnboardFileCommit` | confirmed (`0x1612`) | `eb \| 1-based profile id`: commit the slot after the last push; no write-specific answer. |
| `0x89` | `OnboardProfileDeploy` | confirmed (`0x1612`) | `89 \| 1-based profile id`: GG's `load_profile`; the keyboard runs the slot named. Send it 250 ms after a commit - right after `eb` it can do nothing. |
| `0x90` | `OnboardFirmwareVersion` | confirmed (`0x1612`) | `90 \| source` (`00` keyboard, `01` LED controller), answered with the ASCII firmware version on the interrupt endpoint. |
| `0x6C` | `OnboardDriverMode` | `[EXPERIMENTAL]` | `6c 00 01` on GG's device open, `6c 00 00` on session close. Nothing in `ssgg` sends it. |

No live actuation read-back is confirmed (static Ghidra pass 2026-11-14 found a `B8 61` read handler in 1.19.7, untested; see `firmware-notes.md`); the actuation tables are part of the on-board profile blob. The wired
Apex Pro TKL 2023 (`0x1628`) profile read (`83 01`, `ssgg onboard gen3-read`) is confirmed on hardware (2026-11-10): GG
reads all five slots at startup, and `src/bin/discover_actuation.rs` (2026-05-27, no reply to a `0x00`-`0xFF` probe) only
looked for a different command. `ssgg keymap`, `ssgg device` and `ssgg oled` frames for `0x1628` are listed with their
status in the rules file.

### Zones

Zone counts come from the `zone_count` field of each `KeyboardModel` row (`src/devices/keyboards/models.rs`; read by
`zone_count_for_product_id`) and layouts from
`src/devices/zone_mapping.rs`. Models whose `KeyboardModel` row sets no zone count (`.zones(n)`), and product IDs with no row, return 1 zone. The Apex 3 TKL (`0x1622`) has 8 zones, as
SteelSeries advertises and OpenRGB's `SteelSeriesApex8ZoneController` models (changed from 9 on 2026-10-15;
the zone names in `zone_mapping.rs` are not measured). The Apex 3 (`0x161A`) zones are 10 vertical columns, left to
right (`column_zones`); `[EXPERIMENTAL]`, read off GG's lighting UI by way of the zfzfh fork (2026-11-27), untested on
hardware.

OpenRGB's 8-zone dialect, an unverified lead for the Apex 3 TKL: 65-byte report; `0x21` with byte 1 = LED
bitmask (`0xFF` = all 8) and `R G B` x8; `0x22` with `0xFF` = rainbow wave; `0x23` with `0x00`-`0x10` =
brightness.

### Key addressing

Per-key frames use USB HID keyboard usage IDs (page 7), not a row/column matrix. SteelSeries uses `0xF0`
(240) for the FN / SteelSeries key. GG's 84-usage table for `0x1628` is in the capture note and
`WIRED_2023_KEYS`; GG's key coordinates are in [database-schemas.md](database-schemas.md) (`zone_cache`).

---

## Open questions

- Per-key RGB command for keyboards other than the 2023/2024 Apex Pro TKL family.
- Real zone counts for `APEX_PRO`, `APEX_PRO_TKL`, `APEX_5`, `APEX_7`, `APEX_7_TKL` (all return 1).
- Whether the 8-zone `0x21` frame and `0x23` brightness make the Apex 3 TKL show colours (`PLAN.md` P3).
- `key_mapping.rs` maps `Menu` (HID 101) for `0x1628`; GG's `zone_cache` has no such key.
- Whether wireless Arctis models use the same HID protocol through the USB dongle.

## References

- [GameSense SDK](https://github.com/SteelSeries/gamesense-sdk): official high-level API
- [OpenRGB SteelSeriesApex8ZoneController](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/master/Controllers/SteelSeriesController/SteelSeriesApex8ZoneController/SteelSeriesApex8ZoneController.h)
- [apex-tux](https://github.com/not-jan/apex-tux): Rust OLED support for Apex keyboards
- [apex7tkl_linux](https://github.com/FrankGrimm/apex7tkl_linux): Python RGB and OLED for Apex 7 TKL
- [apexctl](https://github.com/AstroSnail/apexctl): C tool using hidapi-hidraw
- [msi-perkeyrgb](https://github.com/Askannz/msi-perkeyrgb): per-key protocol notes for SteelSeries keyboards in MSI laptops
- [USB HID 1.11 Specification](https://www.usb.org/sites/default/files/documents/hid1_11.pdf); keyboard usage
  IDs are in the separate HID Usage Tables document (page 7)
