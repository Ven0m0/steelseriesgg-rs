---
title: Troubleshooting
description: Device diagnostics and the usual causes of a device that does not answer.
---

## Device diagnostics and testing

View HID device logs:
```bash
ssgg hid-logs
```

Run device self-test:
```bash
ssgg test-device
```

Verify device performance metrics:
```bash
ssgg verify-performance
```

Run HID report fuzzing (development tool):
```bash
ssgg fuzz --yes
```
