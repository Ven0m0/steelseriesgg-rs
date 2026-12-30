---
title: Profiles and the profile editor
description: Save device settings and edit keyboard profiles in the desktop app.
---

## Profiles

Save current configuration:
```bash
ssgg profile save my-profile
```

Load a profile:
```bash
ssgg profile load my-profile
```

List profiles:
```bash
ssgg profile list
```

## Profile editor

`ssgg-gui` opens the editor in a native window (WebView2 on Windows, WebKitGTK on Linux). Closing the window hides
it to the tray icon; "Quit" in the tray menu ends it. `ssgg-gui --tray` starts hidden, which is what the autostart
entry passes; turn autostart on from the Settings page. Only one instance runs at a time. Its device panels run the
same code as the CLI below, so a stopped GG and the udev rule matter the same way.
