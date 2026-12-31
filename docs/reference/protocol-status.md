---
title: Test status
description: What tested and experimental mean, and where the full test records are.
---

SteelSeries does not publish how its devices talk to the computer. Everything steelseriesgg-rs sends was worked out
by recording what SteelSeries GG sends, by reading GG's own device descriptions, or taken from other open-source
projects. So each feature on each device has one of three states:

| State | What it means for you |
|-------|-----------------------|
| **Tested** | Someone ran it from `ssgg` on that exact device and it did what it should. |
| **Experimental** | It should work, but nobody has tried it on the device yet. `ssgg` and these pages mark it `EXPERIMENTAL`. |
| **Placeholder** | The code is there, but the right command for the device is not known yet. |

A feature only becomes Tested after a test on real hardware. Commands that change something stored inside a device
(a profile, saved mouse settings) change nothing unless you add `--yes`, and the profile writes save a backup first.

Want a feature tested on your device? See [Help test a device]({{ '/guides/troubleshooting.html' | relative_url }}#help-test-a-device).

## The full records

For each command there is a record of the device, firmware, system and date of every test, and what was seen. It is
kept next to the source code so it stays in step with it:
[`experimental-protocol.md`]({{ site.github_url }}/blob/main/.claude/rules/experimental-protocol.md) (technical).
How each protocol was worked out is in the [development notes]({{ '/development/' | relative_url }}).
