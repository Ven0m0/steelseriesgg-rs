# Apex Pro (2024) `0x1640`: on-board profile slot edit

`[EXPERIMENTAL]`. Ported from the OpenGG fork (commit 73a99390: `apex_pro/gen3/editor.rs`, `schema_f.rs`,
`protocol/macho/transfer.rs`, `key_tables.rs`). OpenGG wrote these edits on a `0x1640` (fw 4.16.8, Windows): base
remap 2026-12-05, actuation 2026-12-07, Rapid Trigger 2026-12-08. META bindings and the second actuation point come
from its GG captures only. Nothing here has been replayed from `ssgg`. Status per frame:
`.claude/rules/experimental-protocol.md`.

## Transfer

The legacy transfer of the Apex 7 (`src/devices/keyboards/legacy_transfer.rs`), with the `0x1640` values from its
`OnboardGeometry` row in `models.rs`:

| Value | Apex 7 `0x1612` | Apex Pro (2024) `0x1640` |
|---|---|---|
| Slot read | `90 00`, 2-byte schema probe (`0x000B`), 12 pulls | `90 00`, no probe, 40 pulls (the whole 40,960-byte region) |
| `88` answer wait | 40 x 50 ms | 100 x 50 ms |
| After `EB <slot+1>` | next frame | wait up to 5000 ms for any input report, then 250 ms |
| Write source | payload padded with zeros | the region as read, tail (bytes past 12,560) kept |
| Deploy | after every write | only with `--activate`, after a verified write |

Shared: file id `0x0201 + slot`, 1024-byte pulls drained by two 512-byte `83` reads, 122 write frames (`88`,
40 x (two 512-byte `03 00` writes at buffer offsets 0 and 512, then a `05` push answered `05 01`), `EB`), 5 ms after
every frame, stop on any answer status other than `01`. The transfer runs on the handle discovery opened (the
`0xFFC0` control page, else interface 1), the same one lighting uses; OpenGG's capture shows `wIndex 1`.

## Profile layout (schema `0x000F`)

Code: `src/devices/keyboards/apex_pro_2024_profile.rs`.

| Offset | Content |
|---|---|
| 0 | schema word `0x000F` (`u16 LE`) |
| 42 | META map, bit `hid % 8` of byte `42 + hid / 8`, set for keys with a META action |
| 85 + 5 x slot | base binding (`51 <hid> 00 00 00` = a normal key) |
| 725 + 5 x i | dual action of analog index i (not edited) |
| 1085 + 5 x slot | META binding (`00 ..` none, `51 <hid>`, `61 <media>`) |
| 2375 + i / 2445 + i | first actuation point: fire / reset |
| 2517 + i / 2587 + i | second actuation point: fire / reset, `ff ff` = off |
| 2657 + i | release mode: `00` off, `02` Rapid Trigger |
| 0x310C | checksum `u32 LE`: `profile_checksum` (STM32 CRC-32 over little-endian words) of bytes `0..0x310C` |

`slot` is the index in `SLOTS_1610`; the analog index i is `slot - 48`. Each analog table has 70 entries, for slots
48 to 117: 68 keys in slots 48..115, and slots 116 and 117 (indexes 68 and 69) are empty. The
actuation step table (0.1 to 4.0 mm) is the `0x1640` one from the captures; it differs from the `0x1628` table from
1.1 mm on. The firmware loads a slot whose schema and checksum match without further checks; on a mismatch it falls
back to its default config.

## What the planner admits

- base remap: only an entry `51 xx 00 00 00` of a normal key (`04..73`, `E0..E7`) to another normal key; byte +1;
- META: an empty, normal-key or media-key entry (`b5 b6 cd e2 e9 ea`), plus the key's bit; `off` clears only the
  function byte, as GG does;
- first actuation point of an analog key, except LWin (GG never stores it);
- second actuation point (LWin included), or `off` unless the key has a dual binding;
- release mode `00` <-> `02` (LWin included).

Every other changed byte, a key asked twice, or a plan that changes nothing is refused. Dual actions, reset-only
edits, Rapid Trigger sensitivity, rapid tap and protection mode are not edited.

## Guards (`ssgg onboard slot-edit`, `slot-restore`)

Refused while a SteelSeries process runs, on firmware other than 4.16.8, without `can_edit_profile_slot`, and when
`--slot` equals `--active`. The running config is not detected: the user names it, and a wrong `--active` defeats the
guard (the boot slot is also unknown). The slot is read twice; both reads must match, be 40,960 bytes, schema
`0x000F` and carry a valid checksum. The read is saved to `<data dir>/slot-backups/<pid>-slot<N>-<unix seconds>.bin` (`-before-restore` added when `slot-restore` saves the slot it overwrites)
(`$XDG_DATA_HOME/ssgg` on Linux) before anything is written, and the restore command is printed. A write needs
`--yes`; after it ssgg waits 1000 ms (OpenGG saw a torn read straight after the commit) and reads back up to 6 times,
250 ms apart, until two reads in a row equal the written image. On failure it prints the exact `slot-restore`
command.

## Canary journal (`slot-edit --identity`, `slot-verify`, `slot-load`) `[EXPERIMENTAL]`

OpenGG reports an identity canary (the slot rewritten as read) and an RShift to PrtSc canary verified and deployed on
a `0x1640` (fw 4.16.8, code comment, 2026-12-05); none of it has been replayed from `ssgg`. `--identity` makes the
first test write change nothing. Every read and write of these commands re-checks the product ID and the firmware, not
only the open. Before a `--yes` write the `--active` slot is read twice (refused when the reads differ) and kept.
A journal directory is created before the first frame: `<data dir>/slot-journal/<UTC stamp>-slot<N>/` with
`original.bin`, `image.bin`, `active.bin`, `readback-N.bin` and `record.json` (`format` `ssgg-slot-journal/1`,
`product_id`, `firmware`, `slot`, `active`, `change`, `changed_offsets`, `events`, `verified`). There is no hash: the
proof compares bytes with the saved files.

- `ssgg onboard slot-verify --journal DIR` reads the slot twice and, when it equals `image.bin`, sets `verified`. It
  writes nothing to the keyboard.
- `ssgg onboard slot-load --journal DIR --slot N --yes` reads slot N twice and sends `89` only when N is the written
  slot, `verified` and still equal to `image.bin`, or the running slot and still equal to `active.bin`.
- `slot-edit --activate` goes through the same proof after its own verified write.

## Diff a GG capture

`scripts/gg_capture.py` (ported from OpenGG's `tools/gg-capture`) reads a USBPcap capture of GG writing to a `0x1640`,
rebuilds every profile file GG sends (`88` open, `03` buffer, `05` push, `EB` commit), checks its checksum and names each
changed byte by its schema `0x000F` field and key. It never talks to a keyboard and needs `tshark`.

```
python -I scripts/gg_capture.py CAPTURE.pcapng [--backup SLOTn.bin] [--all-frames]
python -I scripts/gg_capture.py --self-test
```

Make a capture with one change, made and undone, so the two profile writes differ by exactly that change:

1. Quit `ssgg` and the GG tray; either would talk to the keyboard.
2. Start USBPcap on the keyboard's hub, wait 3 s, make one change in GG, wait 10 s.
3. Undo it in GG, wait 10 s, stop and save the capture.

`--self-test` checks the key table and the checksum only; the tshark path has not run on a capture from this repo.
