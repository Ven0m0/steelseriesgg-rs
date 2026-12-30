# PLAN: next steps

Single backlog for steelseriesgg-rs. Replaces the earlier backlog and work-order documents.
Last reviewed 2026-10-21 against branch `feat/backlog-2026-10` (software-only round: everything below marked
"untested" has no hardware result yet).
Software sweep 2026-12-28 (branch `feat/plan-backlog-2026-12`, nothing run on hardware): editor Write status, legacy Apex
siblings, remapper hot-plug, `pollrate --rebind` / modprobe.d; see the P7 and P9 entries. The open items that remain need a
device or a GitHub post. Issues #173, #257, #283, #165 and #372 are closed; #276, #211 and #277 are open.

Read `AGENTS.md` (same file as `CLAUDE.md`) and `.claude/rules/experimental-protocol.md` before any code change.
Protocol facts for the Apex Pro TKL 2023 are in `AGENTS.md` ("Protocol research notes") and
`docs/development/apex-pro-tkl-2023-gg-capture.md`; this file only tracks work.

## Baseline (verified 2026-10-15, Windows)

- `cargo clippy-ci` (alias for `clippy --all-targets --locked -- -D warnings`): clean.
- `cargo test --locked`: 303 passed, 2 ignored (Windows, branch `feat/backlog-2026-10`, 2026-10-21); 311 passed, 2
  ignored on Linux with `--features remap` (WSL Ubuntu, before the last review-fix commit).
- Linux `cargo clippy --all-targets -- -D warnings`, also with `--features sonar`: clean (WSL, 2026-10-15).
- `cargo report future-incompatibilities --id 1`: "no reports are currently available".
- `audio` builds on Windows but applies nothing (PulseAudio backend is Linux-only); CI covers the real backend on Linux.

## How to work this list

- Items marked **[HW]** need the physical device. The owner has an Apex Pro TKL 2023 wired (`0x1628`) on Windows 11
  with SteelSeries GG installed. Other devices need an outside tester (named per item).
- Hardware steps: prepare the build and the exact commands, then ask the user to run them and report what the
  keyboard shows. Do not claim a result the user did not confirm.
- Stop GG before any `ssgg rgb` test on Windows (kill every `SteelSeries*` process); GG overwrites lighting at ~19 fps.
- Protocol labels: anything not confirmed on hardware stays `[EXPERIMENTAL]` / `[PLACEHOLDER]`. Promotion needs a
  commit naming the device model and test date.
- Run `cargo fmt --all -- --check`, `cargo clippy-ci` and `cargo test --locked` after every code change. `cfg(unix)`
  code does not compile on Windows; check it in WSL (`CARGO_TARGET_DIR` outside `/mnt/c`).

---

## P1. Apex Pro TKL 2023 wired (`0x1628`): finish lighting

**Update 2026-11-10:** items 1 and 4 are done on hardware (owner-confirmed, GG stopped, fw 1.19.7): solid colours,
software brightness (persisted next to the saved frame), per-key wave/breathing/spectrum streaming at 25 fps
(`ssgg rgb effect` runs a foreground loop on direct boards, the daemon renders per key), and `rgb release` (`0x41`,
also sent when the daemon exits). `0x40` and `0x41` are Confirmed in the rules file. Still open: item 3 (Linux
hidraw) and a USBPcap comparison of the effect stream against GG's frames. The history below stays as written.

1. **[HW] Lighting test matrix**, GG stopped, `.\target\debug\ssgg.exe`:
   - `rgb color 00FF00`, `rgb color 0000FF`, `rgb color FFFFFF` (all keys, correct colour?)
   - `rgb off`
   - `rgb brightness 50` then `rgb brightness 100` (does the brightness path scale RGB for this model, or send a
     command the keyboard ignores? GG does software scaling only.)
   - `rgb effect breathing`, `rgb effect spectrum`, `rgb effect wave` (animated effects need a running loop; note
     whether the CLI returns immediately)
   - `rgb perkey ...` (read `PerKeyAction` in `src/cli.rs` for syntax): set W, A, Esc, F1, arrow keys. Esc, F-row and
     nav cluster are in `WIRED_2023_KEYS` for lighting even though they have no profile slot.
   - Capture one run with USBPcap to confirm frames still match the GG layout (filter in `AGENTS.md`).
   Fix whatever fails. If brightness sends a no-op command for `0x1628`, implement it as RGB scaling in the 2023
   direct path (matches GG behaviour).
   Code state (2026-10-21): `rgb perkey` on `0x1628` sends the GG-layout 84-key frame, merged onto the last frame
   `ssgg` itself sent (`per_key_color`/`save_last_frame`/`load_last_frame` in `apex_pro_tkl_2023.rs`) so unlisted
   keys keep their previous colour instead of going black; falls back to black with a warning when no frame was
   saved yet. `[HW] confirmed 2026-10-21`: `rgb perkey set-key W red` lit W red, other keys unaffected by the fix
   (prior behaviour, also confirmed same day: without a saved frame, unlisted keys went dark - this is why,
   see `docs/development/apex-pro-tkl-2023-gg-capture.md`). Branch `feat/backlog-2026-10`: on direct-protocol
   models `rgb brightness` no longer sends `00 22 <level>`; it scales the frame colours in software (as GG does) and
   resends the last saved frame. Untested on hardware. Limit: the level lives in the running process only (see the
   `shortcut:` note on `set_direct_brightness`), so a later `ssgg rgb color` run sends full-brightness colours;
   persisting it needs the daemon to stop pre-scaling through `RgbController` first. Per-key *effects*
   (`set_per_key_effect`, `trigger_key_reactive`, `apply_per_key_effect_with_brightness`) still reach the generic
   `0x23` placeholder and `0x09` apply on direct-protocol models, but only `ssgg validate` calls them; the macro
   `impl_keyboard_with_delegation!` generates them, so overriding needs a macro split. Daemon animation on these
   models still collapses to the first zone colour (`set_zone_colors`); a per-key wave needs a key-position table
   the repo does not have.
2. **Resolved 2026-10-25 (software):** `initialize()` sent `00 09` through the keyboard path that shifted every
   frame by one byte (handoff R1), so the board only ever received an unknown `00 09 ..` command. The shift is
   fixed and APPLY is no longer sent at all (direct models, and `GenericKeyboard`, where several specs call it
   `save_to_flash`). Old note: **Extra output report before each frame.** The existing `initialize()` path sends `00 09 00 ..` as an output report
   before frames. Code comments say `0x09` makes the controller fall back to its stored profile. Check (by USBPcap
   during step 1) whether `0x1628` still sends it; if yes, test with it skipped for `0x1628` and keep whichever
   variant gives a stable frame. Code still sends it from `initialize()` for `0x1628` and `0x1642` (left alone on
   purpose: the confirmed lighting results above were obtained with it); `apply()` already suppresses it.
3. **[HW, Linux] hidraw path.** `send_feature` on Unix uses `info.path` for `0x1628`. Untested. Needs a Linux machine
   with the keyboard; record the result in the capture note.
4. **Status decision (ask the user).** After steps 1-3, ask whether to drop `[EXPERIMENTAL]` for the `0x40` lighting
   frame on `0x1628`. If yes: update `.claude/rules/experimental-protocol.md`, the code labels and the docs in one
   commit naming "Apex Pro TKL 2023 (wired, PID 0x1628)" and the test date.

## P2. Apex Pro TKL 2023 wired: actuation and profile (read-back confirmed 2026-11-10; write gated)

**Update 2026-11-10:** the paragraph below is superseded. `ssgg onboard gen3-read` read all five slots back on
hardware (12,500 bytes, CRC matching, header `00 83 00`), GG itself issues the same reads at startup, and the blob
layout is fully named from the spec (`docs/development/apex-pro-tkl-2023-gg-capture.md`, "Blob layout from the spec",
including the old unknowns at 1080, 1224, 1590 and the second-actuation tables at 1306/1376). The init bytes
are settled by the USBPcap of 2026-11-10: `02 01 <fs>`, `03 01 <fs>` x 25, `B1`, `B2`, `34`, `90` are the profile
rewrite chain. Writing is allowed only through the gated command (backup of all five slots in the same run, decode
and re-encode byte-identical, `--yes`); see the branch `feat/gg-keyboard-parity` for the state of that stage.

0. **Correction 2026-10-24 (spec-derived, `[EXPERIMENTAL]`, not run on hardware):** GG's decrypted device spec for
   this family (`base_apex_2022_wired`, `apex_pro_tkl_2022`) defines live feature reports `00 38 61/62/65/66/67`
   for actuation, release mode, rapid trigger and rapid tap, plus a chunked on-board profile read
   (`00 83 01 <fs-id> <size> <offset>`, fs-id `0x80 + slot`). The "no read-back, `0x2D` only" reading of the
   2026-10-21 trace was superseded on 2026-11-10 (profile read-back confirmed on hardware).
   **Implemented 2026-10-25, owed hardware tests H1/H2 (see P8, "Reconstructed from `HANDOFF.md`"):** `ssgg actuation set|set-value|clear-second|
   release-mode|rapid-trigger|rapid-tap|rapid-tap-pairs` send the `38 6x` frames on `0x1628` (every analog key;
   `--dry-run` prints the bytes; 0.1-4.0 mm from GG's table; `set 0.1` confirmed on hardware 2026-10-25), and `ssgg onboard gen3-read`
   reads one slot read-only and checks the CRC at 12320. The spec also names three of the init frames:
   `b2` is `load_profile`, `34` is `set_profile_volatile`, `38 66`/`38 67` are rapid tap enable/pairs. The spec's
   `device-key-idx-to-hid` matches `WIRED_2023_PROFILE_SLOTS` slot for slot.
2. ~~Actuation calibration conflict~~ resolved 2026-10-25: `(47,42)` is 1.8 mm (GG's table and the board's
   sync reports); `ACTUATION_POINTS` now holds GG's full 40-step table, with 1.0 mm back at `(21,18)`.

## P3. Apex 3 TKL (`0x1622`) RGB not applied (issues #173, #257)

The code already sends `0x21` with selector `0xFF` and `R G B` per zone (OpenRGB 8-zone layout). **2026-10-25:** GG's decrypted spec (`apex_3_tkl`) confirms the frames ssgg sends (`00 21 FF <RGB x8>`,
brightness `00 23 <0..=16>`), and the likely cause of #173/#257 was found: until 2026-10-25 every keyboard output
report went out shifted (`00 00 21 ...`, handoff R1). Fixed; needs the outside test below. Changed on the
branch (untested): `Apex3Tkl` no longer sends the APPLY `0x09` from `initialize()`/`apply()`, which OpenRGB's
8-zone controller never sends (checked against its source 2026-10-21) and which our own notes say reverts direct
lighting on other models. Firmware check 2026-11-14 (static, `[EXPERIMENTAL]`, `firmware-notes.md`): 3.0.4 has no `09`
handler (ignored), `21 <mask> <RGB x8>` sets the zones' enable flags with no further command, `23` accepts `0..=0x10`
only. The frames ssgg sends match; no firmware reason found. Open differences:

1. **[HW, outside tester]** `yann-morin-1998` offered to test on #257. Push a branch, post exact commands
   (`ssgg -d rgb color FF0000`, `ssgg rgb off`, `ssgg rgb brightness 50`) and ask for debug logs. Confirm with the
   user before posting on GitHub.
2. ~~#257 duplicates #173~~ both closed (2026-10-25).

## P4. Apex Pro original (`0x1610`) RGB does nothing on Linux (issue #283)

Reporter (NixOS) sees successful HID writes but no change. `0x1610` uses the generic 1-zone path.

Done 2026-10-15: ssgg sent a 65-byte `0x21` output report; OpenRGB uses a 643-byte feature
report `00 3A N [usage R G B] xN` on interface 1 with no init. `0x1610` now goes through `ApexProTkl2023` with packet
ID `0x3A`, the 112-key table, and Unix hidraw interface 1. Firmware check 2026-11-14 (static, `firmware-notes.md`): `lighting-app.bin` of `0x1610` and `0x1640` differ in two table bytes
and the trailer only (Cortex-M images, not AVR), so the `0x3A` handler is the same code as the one whose frame is hardware-confirmed on `0x1640` (static comparison only), and both
keyboard apps route `3A`/`21`/`22` the same way. Transport is the remaining suspect; the RAM flag that gates the
keyboard app's forwarding stub was not decoded, so a state-dependent refusal is not ruled out.
Answered 2026-12-06 by issue #372 (another reporter, ISO-DE, CachyOS, ssgg 0.2.4, firmware not recorded): solid
colours, wave/spectrum streaming, per-key named keys and daemon restore work on Linux. Fixed after that report: the
ISO keys `#` / `ISO\` in the full-size map, per-key changes after an effect or the daemon (the streamed frame is now
saved as the merge base), hex `test-matrix` codes, the daemon's start-up warning flood and its static-frame resends.
Remaining: the ISO keys, brightness, off and release on `0x1610` are untested; #283 and #372 are closed. Which collection Windows discovery picks for `0x1610` is unknown.

## P5. GitHub close-out (ask before any GitHub write)

- #211 (Arctis Nova Pro Omni `0x2290`): now detect-only (its protocol is unknown; `GenericHeadset`'s guessed `06 xx`
  bytes are no longer sent to it). Needs a capture (`scripts/capture-device.ps1`) before any support. #165 (Apex Pro
  TKL Wireless 2023 `0x1630`): registered in code with tests; the issue is closed.
- #276 (Aerox 9 Wireless `0x1858`, Arctis Nova 7 `0x22A1`, Apex M750 `0x0616`): all three now have `[EXPERIMENTAL]`
  support on the branch (mouse Modern family, Nova 7 family, M750 solid colour). Ask the reporter to test with exact
  commands; none ran on hardware.
- #280: repo link is 404. No longer needed for the checksum; decrypted `.edevice` files would still help with P2.3.
- #277 (Sonar deeplink config import): format researched 2026-10-15, see `database-schemas.md` ("Shared config
  links"). Link = base64 CDN URL to the config JSON. Still unknown: how to create a config in Sonar (body of
  `POST /configs` or the `retrieveFromUrlHash` hash form). Scope after that is known.

## P6. Maintenance (low priority)

- CodeQL default setup fails on every push: its `c-cpp` job finds no sources (the only C file,
  `mock_udev/include/libudev.h`, is deleted in the pending commit). The REST API cannot set a language list that
  includes Rust, so untick C/C++ in Settings > Code security > CodeQL (manual, 2026-10-15).
- ~~Typed `HidCommand`s for the direct frame and `0x4B` init~~ done on the branch (`DirectFrameCommand`,
  `DirectInitCommand` in `hid_reports.rs`; bytes identical to before, covered by the existing frame tests).
  `DirectInitCommand` was removed 2026-12-11: no model sends `0x4B` (GG-spec frames from OpenGG).
- `src/main.rs` split: see the branch history (`refactor: move onboard, performance and diagnostics commands out
  of main.rs`); the active families (`cmd_rgb`, `cmd_profile`, `cmd_headset`, ...) stay in `main.rs`.

## P7. Fork imports not yet taken (analysed 2026-10-21)

Source forks: SarhanSoft/steelseriesgg-rs `linux-parity` (a parallel rewrite from 2026-09-25; nothing cherry-picks,
re-apply by hand) and JaimeMarques/steelseriesgg-rs `fix/audit-safety-and-ui`. Rules for every item: typed
`HidCommand`s (no raw byte arrays), `[EXPERIMENTAL]` labels, no setting write that also saves to the device, any
save behind `--yes` and only on a hardware-confirmed family. Fork headset data derives from HeadsetControl (GPL-3.0)
and OpenRGB (GPL-2.0): take facts, write our own code and test vectors.

- ~~Pollrate rebind and persistence~~ done 2026-12-28, `[EXPERIMENTAL]`, untested on Linux (WSL is unavailable on the dev
  machine; the code is clippy-clean for `x86_64-unknown-linux-gnu`): `ssgg pollrate mouse|keyboard --rebind` unbinds and
  rebinds the SteelSeries (vendor `0x1038`) `usbhid` interfaces, and `--persistent` also writes
  `/etc/modprobe.d/ssgg-usbhid.conf` (`pollrate::rebind_steelseries_interfaces`, `pollrate::modprobe_conf`). The sysfs write
  stays module-wide: it changes every usbhid device bound afterwards, not only SteelSeries ones. The rebind drops the hidraw
  and evdev nodes the daemon and `remap run` hold.
Taken on the branch (all `[EXPERIMENTAL]` and untested when taken; later hardware results are noted per item, the
status per command is in the rules file):
- Input remapper: feature `remap` (`src/input/`, `ssgg remap run|list`). Only key-to-key and key-to-combo, no
  macros/text/launch; escape chord LCtrl+RCtrl+LShift+RShift held 2 s. Never run against a real keyboard.
- Mice, rivalcfg "Modern" family only (24 PIDs: Aerox 3/5/9, Prime Mini/Wireless, Rival 3 Gen 2, Rival 5): DPI, poll
  rate, colour, battery via `ssgg mouse`. No save command for this family. Confirmed on the wired Rival 3 Gen 2 `0x1870`
  (contributor, Linux, 2026-11-16 to 18, fw 1.1.6 read on 11-17): colour on all zones and per zone, DPI as one stage, as
  2 stages with the first active and as 4 with the second active, poll rate 125 and 1000 Hz, the firmware and poll-rate
  queries, the echo. That mouse keeps its DPI stages across a replug without a save; colour and poll rate revert. Every
  other model untested.
  Since 2026-11-24 `ssgg mouse dpi` sends nothing without `--yes`, and the editor's DPI form arms on the first click
  and has the `--yes` box; since 2026-12-04 only on a mouse with `can_keep_dpi_without_save` (the Modern family) or
  an unknown one, not on the Rival 600 `0x1724`, which did not keep DPI 6400, 400 or 3200 across a replug without
  `ssgg mouse save` (the untested `0x172E` keeps the confirmation). With `--yes` the other Modern models still get the
  single-stage `0x2D` frame, though no DPI write is confirmed on them (the rules file asks for a hardware-confirmed
  family as well).
- Headsets: Arctis Nova 7 protocol family (34 PIDs: Nova 7, Arctis 7+, Nova 4, Nova 5 / Nova 3 Wireless, Nova Pro)
  with sidetone, auto-off, mic volume, status via `ssgg headset`. No save `00 09` is ever sent, so settings do not
  stick on Gen 2 (`0x227E`, 2026-10-25: it falls back to the headset's saved level after a power cycle); instead
  `--persistent` keeps them in `[headset]` and the daemon re-applies them on power-on (2026-10-26).
- OpenRGB / fork keyboard families: Apex 9 TKL/Mini (`0x40`, 513 bytes, no init), Gen 1 `0x3A` models (Apex 5,
  Apex 5 2024, Apex 7 TKL, Apex Pro TKL, Apex Pro 2024) on the direct path, Apex M750 solid colour (slot-to-key map unknown).

Still open:
- Other mice families (Prime/Prime+, Old, Rival 3, 310/TEN, wireless-old) and the rest of Sarhan's mouse table.
- Other headset families from Sarhan's `models.rs` (Arctis 1/7/9, Pro Wireless, Nova Pro Wireless, 7+, Nova 3/5):
  its `with_save` appends the save sequence to every write; strip that before using the data.
- ~~Firmware probe~~ done 2026-10-25: `ApexProTkl2023` polls `90 00` once on `0x1614`/`0x1634`/`0x1620` and uses the
  Gen 3 init (and `0x40` on `0x1614`) from 1.19.7, as OpenRGB's `SendInitialization` does. Untested. Removed
  2026-12-11: each board now gets its GG-spec frame from OpenGG, with no probe and no `0x4B` init.
- ~~Apex 3 (`0x161A`)~~ done 2026-10-25 from GG's spec (10 zones, not tri-zone): class `Apex3`. Old Apex `0x1202`
  done 2026-12-14: class `ApexLegacy`, `00 07 00` five-zone frame confirmed on hardware (Linux) with no driver mode
  (handoff R2). 2026-12-28: `0x1204`, `0x1206`, `0x1208` and `0x120A` take the same class and frame, `[EXPERIMENTAL]`, untested
  on those boards. `0x1200` (apex-raw, brightness on `00 05 01` with an undocumented layout) is still not taken.
- Other headset families: 2026-10-25 the Arctis 7+, Nova 4, Nova 5 / Nova 3 Wireless and Nova Pro families were
  added from GG's specs (`headsets::nova7`); `GenericHeadset` stopped sending its guessed `06 xx` bytes.
- Nova 7 Gen 2 (`0x227e`) Save `0x09` (Jaime `nova7_gen2.rs`): Save persists to the headset; not taken.
- Remapper gaps: no LED capability on the virtual device. Hot-plug done 2026-12-28 (`input::linux::run` releases the virtual
  keys, waits for the keyboard and grabs it again; `[EXPERIMENTAL]`, no real unplug tried).
- Desktop window: `ssgg-gui` (feature `desktop`, Tauri 2 shell with tray icon and hide-on-close; our editor and axum API unchanged) wraps the profile editor (`ssgg gui` was removed). Built and started on Windows
  only; the Linux/Wayland run, in-window save and the live panel against hardware are untested.
- OLED system monitor (2026-12-12, from OpenGG `src/stats`, `src/screen/font.rs`): `ssgg oled monitor` and the
  daemon's `oled_monitor = true` draw `CPU nn% nnC` / `RAM nn%` with the Unifont 8x16 glyphs over the existing
  `1F 81` / `00 61` OLED frames. Untested on hardware: it needs one run on the `0x1628` (confirmed OLED write) and one
  on a `0x1640` (the two-line layout and `oled_monitor` were replaced by the 2026-12-20 entry below; the old key
  still loads as `[oled] mode = "monitor"`). `sysinfo` read CPU load as 0 on the Windows 11 dev machine (its performance counters are broken
  there), so the load needs a Linux check too; the Windows CPU temperature is usually absent. Not ported: OpenGG's
  Windows helper (.NET hosting of LibreHardwareMonitor, PawnIO driver, UAC).
- OLED monitor parity (2026-12-20, OpenGG `src/stats/gpu.rs`, `src/screen/icons.rs`): CPU / GPU / RAM / TEMP pages
  with GG's icons 27/28/29/43, `[oled]` config (`mode`, `page`, `interval_secs`, `switch_secs`; `oled_monitor = true`
  migrates), Linux GPU via `nvidia-smi` or DRM sysfs. Untested: GPU readings (no Linux box), any page on hardware.
- Skipped on purpose: Sarhan engine/control API (`src/engine`, good token and Host-check design to copy), PipeWire
  mixer, rebranding; Jaime Electron app, native PipeWire RPC service (unconditional `pipewire`/`libspa`
  deps), Snap and Jaime's .deb packaging (ssgg builds its own deb since 2026-12-20), `apex_gen3.rs` (duplicates `0x1642`), branding.

## P8. Hardware checks owed by the 2026-10-21 branch

Nothing below has run on a device. Ask whoever owns the device; record device, firmware and date; promote a status
only per `.claude/rules/experimental-protocol.md`.

- **[HW, outside]** Apex 3 TKL `0x1622` (#173/#257): `ssgg -d rgb color FF0000`, `rgb off`, `rgb brightness 50` with the
  new no-APPLY behaviour.
- **[HW, outside]** #372 `0x1610` (ISO keys, daemon CPU and log after the fixes), #276 (`0x1858` `ssgg mouse`, `0x22A1` `ssgg headset`, `0x0616` `rgb color`),
  Apex 9 (`0x1634`, `0x1620`), Apex 5 / Apex 7 TKL (`0x161C`, `0x1618`; Apex Pro TKL `0x1614` `0x3A` done 2026-12-02, Gen 3 firmware path open; Apex Pro
  2024 `0x1640` done 2026-11-02, #318), Apex 5 2024 `0x1650` (#339: user-reported frame, replay ssgg's own), other Nova 7 PIDs (`0x227E` done 2026-10-25: status, sidetone, mic volume, auto-off work), other
  Modern-family mice.
- **[HW, Linux]** `ssgg remap run` on a real keyboard, including the escape chord and unplug behaviour.

### Reconstructed from `HANDOFF.md` (2026-11-10)

The 2026-11-10 work order rebuilt what was still owed after the earlier work-order text was deleted. What the repo can still state:

- **R1** (frames shifted one byte, `00 00 <cmd>`): fixed 2026-10-25 in the legacy keyboard output path, which now sends the report as built (`00 <cmd>`). Every hardware result collected through that path before the fix came from shifted frames.
- **R2** (Old Apex `0x1202` / `0x1206` driver mode around lighting): read from GG's device specs, not taken; nothing in `ssgg` sends either frame. 2026-12-14: on `0x1202` (Linux) the `00 07 00` five-zone frame lit the board without driver mode, so `0x1202` is supported (class `ApexLegacy`); `0x1206` untested.
- **H1/H2** (`ssgg actuation ...`): `set 0.1` confirmed on `0x1628` (Windows, fw 1.19.7) 2026-10-25. Open: every other distance, layer `02`, `set-key`, the `38 62` / `38 65` / `38 67` frames, Linux, and persistence across power cycles.
- **R3-R5 and H3-H5**: the original text is gone and could not be recovered. They are named here as unrecoverable rather than guessed at.

## P9. Rapid Tap, Rapid Trigger and Key Guard parity (Apex Pro TKL 2023 `0x1628`, editor only)

Handoff, 2026-12-13. Scope: the Gen3 Keyboard tab of `ssgg-gui` and the profile slot it writes (`gen3-write`, still
`[EXPERIMENTAL]`). Out of scope: the `0x1640` `slot-edit` and the Apex 7 file editor (`app.js`). GG itself changes
these settings by rewriting the slot; it sends no live protection frame, so no live Key Guard frame is wanted.

**Done** (commits `0a8bf71`, `24d7c06`, both on `main`):

- Keyboard tab: a Rapid Tap sub-tab (Enabled switch, first 5 pairs with two keys, a mode and "Report both keys";
  pairs 6-10 stay stored and untouched), Sensitivity hidden unless the selected keys are Rapid Trigger, board captions
  `KG` and `T<n>`, and Changes now lists `rapid_tap`, `rapid_tap_enable`, `protection_dur_ms` and `protection_dist_10`.
- Key Guard is on/off only (owner decision): release mode 3 per key. GG has no control for the guard distance or
  duration, so the editor has none.
- GG's encodings seen in a GG-written slot (slot 0, fw 1.19.7, Windows, 2026-12-13; table in
  `docs/development/apex-pro-tkl-2023-gg-capture.md`): Rapid Tap modes 0 last input, 1 key 1, 2 key 2, 3 neutral;
  Protection Mode = `release_mode` 3; Rapid Trigger = `release_mode` 2 with sensitivity in tenths of a mm
  (0.1 mm wrote 1, 4.0 mm wrote 40). GG left `protection_dist_10` and `protection_dur_ms` alone.
- Selftest 313/313 on source and 314/314 on the minified build (`SSGG_GUI_DIR`); fmt, clippy and tests green.

**Done 2026-12-13** (owner present, `0x1628`, fw 1.19.7, Windows, GG stopped):

- **A1.** `tapProblems` in `tools/profile-gui/keyboard.js` blocks the Write (owner decision) for a half pair, a key in two
  pairs, and a paired key with Key Guard, a second actuation point or a macro binding. Only pairs 1-5 are checked; a
  problem already in the config as read does not block an unrelated edit. The reasons show in the Rapid Tap list, in
  Changes (every sub-tab) and in the Write button title. Selftest 318/318 on source, 319/319 minified.
- **A2.** Felt on hardware: `rapid-trigger 1` with `release-mode 2` was a hair trigger, `40` about 4 mm of travel. So
  `AnalogKeyCommand::validate` refuses 0 and above 40 (`RAPID_TRIGGER_SENSITIVITY`), help and docs say tenths of a mm.
  Values between 1 and 40 were not felt.
- **A3.** Owner checked the Rapid Tap sub-tab, captions, legend, problem list and disabled Write: as expected.
- **A4 (partly).** The write replayed from `ssgg` on slot 4 (Config 5): the editor's Write landed once but with a key-1
  edit the owner made by mistake (A became Q); `gen3-write --slot 4 --yes` then wrote the intended edits (Rapid Tap
  enabled, Key Guard on Q) and an independent `gen3-read` differed from the pre-write blob only in
  `rapid_tap_enable`, `release_mode[16]` and the checksum. Slots 0-3 unchanged; activation `B2 04` and `B2 00` answered.
  **Not done:** the feel test of Rapid Tap A/D and Key Guard on Q (owner stopped the session), so nothing is promoted.
- **A6.** Option leftovers removed (`data-extra`), Changes names the fields and modes, legend lines added, selftest gaps closed.
- **A7.** CI on `main` was green for `24d7c06` (CI, Release, CodeQL) at the time of check; not re-checked after this commit.

**Open**

- **A4 anomaly (code changed 2026-12-28, unconfirmed on hardware).** Two of the three editor Writes showed "config 5 written"
  but changed nothing and left no `gen3-backups/gui-4-*` folder. Reading the write path found no way to report "written"
  without the CLI exiting 0 (which implies the backup folder), so the likeliest cause is a stale status line (`write()`
  returned silently on a cancelled popup and never cleared the bar) or an old `ssgg-gui` process. Now: cancel says "write
  cancelled", the send says "writing config N...", and the written line names the backup folder. Next step: repeat a Write in
  the editor, check that the named folder exists, and check the `ssgg-gui` build date if it does not.
- **A4 feel test.** Slot 4 holds Rapid Tap on (A/D, mode 0) and Key Guard on Q; test by feel, then restore the
  slot from `%USERPROFILE%\gg-capture-artifacts\p9-backup-20261213\slot4.bin` with `ssgg onboard gen3-restore` if wanted.
  The board runs Config 1 again.

- **A5. "Report both keys"** (bit 7 of the mode byte in the codec) is unconfirmed: GG has no control for it (owner saw
  none, 2026-12-13) and the read shows false. Mode `4` in the codec test is unexplained; GG never uses a mode above 3.
  Leave the checkbox in the editor, labelled by the dev hint, unless a source shows what it does.
Do not: mark anything Confirmed in `.claude/rules/experimental-protocol.md` from the slot read (it proves what GG
writes, not what `ssgg` sends); name a model or product ID in editor panel text (`device-capabilities.md`, the
selftest enforces it); touch pairs 6-10.

---

## P10. OpenGG round 4 (branch `feat/opengg-round4`, 2026-12-29)

Ported, all `[EXPERIMENTAL]`, nothing replayed on hardware: the OLED page (mode and stat tabs, monitor preview, pencil,
GG's grey conversion; the daemon follows `config.toml` within ~2 s), `ssgg stats [--json] [--watch]`, Windows GPU
readings (nvidia-smi or PDH, AMD temperature through ADL), and the `0x1640` canary journal (`slot-edit --identity`,
`slot-verify`, `slot-load`). Owed to the owner: an identity write, `slot-verify` and `slot-load` on a `0x1640`; the OLED
page on a board with a screen (mode switch, monitor preview, drawing); `ssgg stats` on a machine with an AMD or Intel
GPU (ADL, PDH). Skipped: gio, login retry loop, `screen raw`.

2026-12-30: the CPU temperature, live clock and load on Windows come from the LibreHardwareMonitor app's web server
(`src/stats/lhm.rs`, `127.0.0.1:8085`, `[EXPERIMENTAL]`), not from a port of OpenGG's `tools/cpu-sensors` helper (a new
crate, COM CLR hosting with `unsafe`, a build-time download, MSI changes and a UAC flow for one reading). Revisit if the
extra app proves a burden. The OLED tab shows whether `ssgg daemon` runs and can start it (`POST /api/daemon/start`);
starting it from the `--tray` autostart entry is not done. The GitHub Pages site is `docs/` (Jekyll legacy build from
`main:/docs`); enabling it in the repository settings is owed.

## Done or dropped (do not redo)

- Device registration (#276): superseded on `feat/backlog-2026-10`, which implements all three devices as
  `[EXPERIMENTAL]` (the Aerox 9 skip is lifted by user decision 2026-10-21). `0x2290` is now the detect-only one.
- Issue #120 audio hang (5 s timeout in `src/audio/pulse.rs`).
- Protocol-docs reconciliation, capability-label cleanup, Windows pollrate "unsupported on this driver" notice,
  SignalRGB research (it drives devices directly via its own plugins; no SteelSeries bytes in public docs).
- Apex Pro TKL 2023 wired: GG capture, 84-key lighting table, 645-byte frame, interface-1 path, profile slot map
  (`WIRED_2023_PROFILE_SLOTS`), GG-engine warning. Committed in `f430380`.
- Old TODO items: clippy-ci / future-incompat errors (resolved, see Baseline); `ssgg_bug_report.json` triage
  (dropped: the file was never provided); issue #6 Arch compile (closed `not_planned`).
- `docs/development/` consolidation (2026-10-15): capture-note "Transport" section matches the 645-byte /
  `info.path` code for `0x1628`; `0x40` and `0x2D` relabelled `[EXPERIMENTAL]` with a link to the capture note;
  `protocol-keyboard.md` merged into `devices.md`; index in `docs/development/README.md`.
- Old Phase 2 task "replace placeholder `KeyAddress` values for the 2023 model": superseded for `0x1628` by the
  HID-usage table from the GG capture.

## Reference projects

- Apex RGB: OpenRGB `SteelSeriesApex8ZoneController`
  (https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/master/Controllers/SteelSeriesController/SteelSeriesApex8ZoneController/SteelSeriesApex8ZoneController.h),
  https://github.com/AstroSnail/apexctl, https://github.com/FrankGrimm/apex7tkl_linux,
  https://github.com/not-jan/apex-tux
- Sonar / audio: https://github.com/PrzemekkkYT/GGSonarRev, https://github.com/wex/sonar-rev,
  https://github.com/Mark7888/steelseries-sonar-py, https://codeberg.org/Birbwell/linuxmix,
  https://github.com/Dymstro/nova-chatmix-linux
- Forks (see P7): https://github.com/SarhanSoft/steelseriesgg-rs, https://github.com/JaimeMarques/steelseriesgg-rs
- Research only: https://github.com/flozz/rivalcfg, https://github.com/llMBQll/OmniLED,
  https://github.com/Sharper-Flow/Open-G-Hub
