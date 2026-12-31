---
title: Troubleshooting
description: What to check when a device is not found, does not react, or changes back.
---

## `ssgg devices` finds nothing

- **Linux**: the device rule is missing. Install it as shown in [Get started](getting-started.md#linux-allow-access-to-your-devices),
  then unplug the device and plug it back in.
- Check the cable and try another USB port.

## My settings change back after a second

SteelSeries GG is still running and keeps sending its own settings. Quit it. On Windows, end every process whose
name starts with `SteelSeries` in Task Manager; `ssgg rgb` prints a warning while GG's engine runs.

## An effect stops when I close the terminal

On most newer keyboards the computer draws each frame of the animation. Run the [daemon](configuration.md#the-daemon)
to keep it going in the background.

## My device is listed but a command says it is not supported

That feature has not been worked out for your model yet. [Supported devices](../reference/supported-devices.md) shows
what works on which device.

## Collect information for a bug report

```bash
ssgg bug-report      # one report about your system and devices
ssgg test-device     # check that the device answers
ssgg hid-logs        # what was sent to the devices
ssgg --debug devices # any command with --debug prints more detail
```

Open an issue on [GitHub]({{ site.github_url }}/issues) and attach the report.

## Help test a device

Most devices have never been tested by someone who owns them. If yours is marked "not tested", try the commands for
it and tell us in an issue what happened, with the model name and `ssgg devices` output. If it does not work at all,
a recording of what SteelSeries GG sends to it helps us add it: see
[Adding hardware]({{ '/development/adding-hardware.html' | relative_url }}) (Windows).
