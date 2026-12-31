---
title: Stored keyboard profiles
description: Read, back up and change the profiles saved inside the keyboard.
---

Some keyboards keep up to five profiles in their own memory, so your key settings stay the same on any computer.
steelseriesgg-rs can read them, save a backup and, carefully, write a changed profile back.

> **Writing is still experimental.** Reading is tested. Writing has been tried on real hardware only a few times. A
> failed write can leave a profile empty until you restore the backup. Quit SteelSeries GG first; on Windows `ssgg`
> refuses to write while it runs.

The easiest way is the **Keyboard** page of the desktop app: it reads the profiles, shows the settings of each key,
and has a **Write** button. The commands below do the same from a terminal.

## Apex Pro TKL 2023

```bash
ssgg onboard gen3-read --slot 0 --bin slot0.bin               # read profile 0 into a file
ssgg onboard gen3-decode slot0.bin                            # show what is in it
ssgg onboard gen3-write --slot 4 --from <file> --yes          # write a profile back
ssgg onboard gen3-restore --from <backup folder> --slot 4 --yes # put a backup back
```

Before it writes anything, `gen3-write` reads and saves all five profiles and checks that it understands the one it
is about to replace exactly. Without `--yes` nothing is written. The backups go to a `gen3-backups` folder in the
`ssgg` config folder.

## Apex Pro (2024)

This keyboard can only change a profile it is not running right now. Tell `ssgg` which profile is active with
`--active`, because it cannot find that out itself. Without `--yes` it reads the profile, saves a backup and shows
what it would change.

```bash
ssgg onboard slot-edit --slot 5 --active 1 --remap CAPSLOCK=ESCAPE --actuation A=1.2 --rapid-trigger W=on --yes
ssgg onboard slot-restore --slot 5 --active 1 --from <backup.bin> --yes
```

`--remap` changes what a key does, `--actuation` how deep it has to be pressed (in mm), `--rapid-trigger` turns Rapid
Trigger on or off for a key. This needs the keyboard's firmware 4.16.8 and has not been tried from `ssgg` on real
hardware yet.
