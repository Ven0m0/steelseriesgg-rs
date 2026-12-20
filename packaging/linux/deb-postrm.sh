#!/bin/sh
# Load the SteelSeries udev rule shipped (or removed) by the package, so a plugged device gets its permissions now.
set -e
if command -v udevadm >/dev/null 2>&1; then
    udevadm control --reload-rules || true
    udevadm trigger --subsystem-match=hidraw --subsystem-match=usb || true
fi
