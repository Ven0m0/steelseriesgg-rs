---
title: On-board profiles
description: Reading and writing the profiles stored in the keyboard.
---

## On-board profiles, Apex Pro TKL 2023 (EXPERIMENTAL write)

Read the five on-board slots (read-back confirmed on `0x1628`, Windows), decode them and, after a backup, write one
back. The write is gated: every slot must be read and saved in the same run, the slot must re-encode byte-identically
and `--yes` is required. Stop GG first.
```bash
ssgg onboard gen3-read --slot 0 --bin slot0.bin
ssgg onboard gen3-decode <blob>
ssgg onboard gen3-write --slot 4 --from <blob-or-json> --yes
```

## On-board profile slot, Apex Pro (2024) (EXPERIMENTAL)

Rewrite a stored config that the keyboard is not running (firmware 4.16.8 only, GG closed). `--active` is the config
the keyboard runs now; ssgg cannot detect it. Without `--yes` it reads, backs up and prints the plan only:
```bash
ssgg onboard slot-edit --slot 5 --active 1 --remap CAPSLOCK=ESCAPE --actuation A=1.2 --rapid-trigger W=on --yes
ssgg onboard slot-restore --slot 5 --active 1 --from <backup.bin> --yes
```
