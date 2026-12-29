# Development notes

Reverse-engineering and reference notes. Source code wins over every file here; command status lives in
`.claude/rules/experimental-protocol.md`, open work in `PLAN.md`.

| File | Content | State |
|------|---------|-------|
| [adding-hardware.md](adding-hardware.md) | How to capture a new device with GG and turn it into a PR | Current |
| [apex-7-gg-capture.md](apex-7-gg-capture.md) | Apex 7 wired (`0x1612`) GG wire protocol: read/write frames, payload layout, checksum; the other Apex keyboards of this legacy platform share it | Frames confirmed on hardware 2026-10-20; payload decoded and encoded by the crate's codec, only the insides of the OLED and macro byte arrays are uninterpreted |
| [apex-pro-2024-slot-edit.md](apex-pro-2024-slot-edit.md) | Apex Pro (2024) (`0x1640`) on-board profile slot edit: shared legacy transfer values, schema `0x000F` layout, what the planner admits, guards, canary journal | Ported from OpenGG 73a99390 2026-12-11 (journal 2026-12-29), `[EXPERIMENTAL]`: confirmed in OpenGG (fw 4.16.8, Windows, 2026-12-05..08), not replayed from ssgg |
| [apex-pro-tkl-2023-gg-capture.md](apex-pro-tkl-2023-gg-capture.md) | Apex Pro TKL 2023 wired (`0x1628`) GG wire protocol: lighting, profile blob, slot map, and the engine-to-HID transport table | Lighting, `0x41`, OLED, `83 01` read, `36`/`B6`/`B7`/`F2`/`F5` and `38 61` layer `00` confirmed on hardware (2026-10-14 to 2026-11-11); profile write chain captured from GG (2026-11-10), implemented, not replayed from ssgg; blob layout and GG action frames in the capture note; effect, per-key and second-actuation frames and the `DeviceLib::SendCommand` buffer format captured 2026-12-10 (no brightness or idle-timeout control in GG) |
| [devices.md](devices.md) | GG firmware product IDs, keyboard control endpoint, command codes with status | Checked against source 2026-11-11; mouse section 2026-11-24, Rival 600 2026-12-04; Zones 2026-12-08 |
| [gamesense-api.md](gamesense-api.md) | ssgg GameSense server endpoints and CORS; observed GG responses | Checked against source 2026-10-15; GG part from 2026-05 |
| [../../HANDOFF.md](../../HANDOFF.md) | RE work order: GG map, toolbox, tasks W1-W7 | Rewritten 2026-11-10, local only (gitignored) |
| [gg-parity.md](gg-parity.md) | PIDs in GG's device specs vs `product_ids`, per class, with the missing list | Generated 2026-10-25 by `scripts/gg_parity.py` |
| [gg-gamesense-engine.md](gg-gamesense-engine.md) | GameSense surface of GG's engine binary (internal endpoints, GSI installer) vs ssgg's server | Static string scan 2026-10-25, tagged observed/inferred/unknown |
| [gg-keyboard-apis.md](gg-keyboard-apis.md) | Every keyboard API in GG's device specs, per protocol family: frames, transports, ssgg coverage, PID map | Generated from the decrypted specs 2026-11-10; spec-only, so `[EXPERIMENTAL]`, except the hardware results it names (`0x1202` `00 07 00`, Linux, 2026-12-14) |
| [firmware-notes.md](firmware-notes.md) | Keyboard firmware images GG ships: inventory, how to load them, Apex Pro TKL 2023 1.19.7 HID descriptor, request/reply path and decoded command tables, Apex 3 TKL 3.0.4, Gen 1 container layout, Apex 7 4.16.8 `60`/`41` (capstone, static) | Ghidra pass 2026-11-14 incl. the engine macro codec and the Gen 1 apps (supersedes the 2026-11-10 sweep), `[EXPERIMENTAL]`, load base `0x08009000` |
| [database-schemas.md](database-schemas.md) | GG engine, Prism and Sonar SQLite schemas | Read 2026-05; per-key fields corrected 2026-10-15 |
