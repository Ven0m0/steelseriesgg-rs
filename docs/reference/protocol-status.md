---
title: Protocol status
description: Which device commands are confirmed on hardware and which are experimental.
---

Each protocol command is in one of three states, and a status is raised only after testing on real hardware.

| Status | Meaning | Label |
|--------|---------|-------|
| Confirmed | Tested on real hardware | none |
| Experimental | Reverse-engineered, untested | `[EXPERIMENTAL]` |
| Placeholder | Code exists, the actual command is unknown | `[PLACEHOLDER]` |

The per-command table (command code, device, firmware, test date and what was observed) is kept with the source, so it
cannot drift from the code:
[`.claude/rules/experimental-protocol.md`](https://github.com/Ven0m0/steelseriesgg-rs/blob/main/.claude/rules/experimental-protocol.md).

How the protocol was worked out is in the [development notes]({{ '/development/' | relative_url }}). Where a document
and the code disagree, the code wins, for example
[`hid_reports.rs`](https://github.com/Ven0m0/steelseriesgg-rs/blob/main/src/devices/hid_reports.rs).
