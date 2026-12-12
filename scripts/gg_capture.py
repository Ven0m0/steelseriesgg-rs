"""What SteelSeries GG wrote to an Apex Pro 2024 (1038:1640), from a USBPcap capture, field by field.

Reverse-engineering aid for the on-board profile (schema 0x000F): it rebuilds every profile file GG sends
(open 88 / buffer 03 / push 05 / commit EB), checks its CRC, and names each byte that changed using GG's own
schema F layout (OpenGG's `schema_f.rs`). The binding tables, actuation arrays, META map, payload length and
checksum offset match the constants of `src/devices/keyboards/apex_pro_2024_profile.rs`; the other spans (name, colours,
rapid tap, protection, macros, guid) have no constant there and are as OpenGG has them.
Read-only: it never talks to a keyboard.

Ported from OpenGG (Lampadina17/OpenGG, branch `opengg`, `tools/gg-capture/gg_capture.py`, MIT).

    python -I scripts/gg_capture.py CAPTURE.pcapng [--backup SLOT.bin] [--all-frames]
    python -I scripts/gg_capture.py --self-test

Changes are shown between consecutive profile writes of the capture (change, then undo, gives the change
twice) and, with --backup, between the backup slot and the first write. Other host frames (anything that is not
part of a file transfer) are listed: a feature GG applies live, over HID, shows up there.

Needs tshark (Wireshark) for a capture. The key table (`SLOTS_1610`) is read from
`src/devices/keyboards/apex_pro_2024_profile.rs`. `--self-test` needs neither a capture nor tshark.
"""
import argparse
import hashlib
import re
import shutil
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
TSHARK = shutil.which("tshark") or r"C:\Program Files\Wireshark\tshark.exe"
PROFILE_LEN = 12560
CRC_OFFSET = 0x310C

# GG's schema F layout (base_apex_pro.lisp, as apex_pro/gen3/schema_f.rs decodes it).
ANALOG_START, ANALOG_COUNT = 48, 70
KEY_TABLES = [  # name, offset, entries, entry length, slot of entry 0 (None: no key)
    ("base binding", 85, 128, 5, 0),
    ("dual binding", 725, 70, 5, ANALOG_START),
    ("wheel binding", 1075, 2, 5, None),
    ("meta binding", 1085, 128, 5, 0),
    ("wheel meta binding", 1725, 2, 5, None),
]
ANALOG_ARRAYS = [  # name, offset (70 one-byte entries, analog index order)
    ("actuation H (fires)", 2375),
    ("actuation L (resets)", 2445),
    ("second actuation H", 2517),
    ("second actuation L", 2587),
    ("release mode", 2657),
    ("rapid trigger sensitivity", 2727),
    ("protection sensitivity", 2801),
]
SPANS = [  # name, offset, length
    ("schema", 0, 2),
    ("name", 2, 25),
    ("oled illumination options", 27, 6),
    ("lock key colour", 33, 3),
    ("meta key colour", 36, 3),
    ("disabled win key colour", 39, 3),
    ("meta mapped elements", 42, 32),
    ("lock key hid codes", 74, 3),
    ("win key hid code", 77, 1),
    ("meta key background dimmer", 78, 1),
    ("idle mode dimmer", 79, 1),
    ("idle timeout ms", 80, 4),
    ("meta toggle hid", 84, 1),
    ("oled image", 1735, 640),
    ("per-key actuation flag", 2515, 1),
    ("global actuation level", 2516, 1),
    ("protection duration", 2797, 4),
    ("protection enabled bitmask", 2871, 16),
    ("rapid tap", 2887, 51),
    ("macros", 2938, 9600),
    ("guid", 12538, 16),
    ("crc padding", 12554, 2),
    ("CRC", CRC_OFFSET, 4),
]


def slots():
    text = (REPO / "src/devices/keyboards/apex_pro_2024_profile.rs").read_text(encoding="utf-8")
    body = text[text.index("pub const SLOTS_1610: [u8; 128] = ["):]
    body = body[body.index("= [") + 3:body.index("];")]
    return [int(value, 16) for value in re.findall(r"0x[0-9A-Fa-f]{2}", body)]


SLOTS = slots()


def hid_name(hid):
    return f"HID 0x{hid:02X}" if hid is not None else "no key"


def field_of(offset):
    """The schema F field a byte belongs to, with the key it concerns."""
    for name, at, count, size, first in KEY_TABLES:
        if at <= offset < at + count * size:
            entry, byte = divmod(offset - at, size)
            hid = None if first is None else SLOTS[first + entry] if first + entry < len(SLOTS) else None
            hid = None if hid == 0xFF else hid
            part = "function" if byte == 0 else f"code {byte}"
            return f"{name} [{entry}] {hid_name(hid)} {part}", (name, entry)
    for name, at in ANALOG_ARRAYS:
        if at <= offset < at + ANALOG_COUNT:
            index = offset - at
            hid = SLOTS[ANALOG_START + index]
            return f"{name} [{index}] {hid_name(None if hid == 0xFF else hid)}", (name, None)
    for name, at, length in SPANS:
        if at <= offset < at + length:
            return f"{name} +{offset - at}", (name, 0)
    return "unmapped", ("unmapped", offset)


def stm32_crc(data):
    crc = 0xFFFFFFFF
    for i in range(0, len(data), 4):
        crc ^= int.from_bytes(data[i:i + 4], "little")
        for _ in range(32):
            crc = ((crc << 1) ^ 0x04C11DB7) & 0xFFFFFFFF if crc & 0x80000000 else (crc << 1) & 0xFFFFFFFF
    return crc


def host_frames(path):
    """Every host-to-device frame with data: (frame, time, bus, address, bytes)."""
    out = subprocess.run(
        [TSHARK, "-r", str(path), "-Y", "usb.src == \"host\"", "-T", "fields", "-E", "separator=|",
         "-e", "frame.number", "-e", "frame.time_relative", "-e", "usb.bus_id", "-e", "usb.device_address",
         "-e", "usb.data_fragment", "-e", "usb.capdata", "-e", "usbhid.data"],
        capture_output=True, text=True, check=True).stdout
    for line in out.splitlines():
        f = line.split("|")
        data = (f[4] or f[5] or f[6]).replace(":", "")
        if data:
            yield int(f[0]), float(f[1]), f[2], f[3], bytes.fromhex(data)


def the_keyboard(frames):
    """The device the profile files went to: the one with the most 03 buffer writes."""
    counts = {}
    for _, _, bus, address, data in frames:
        if data[:2] == b"\x03\x00":
            counts[(bus, address)] = counts.get((bus, address), 0) + 1
    if not counts:
        buses = sorted({bus for _, _, bus, _, _ in frames})
        sys.exit(
            "no buffer writes (03 00 ...) in the capture. It holds USB bus(es) "
            f"{', '.join(buses) or 'none'}: if the keyboard is not on one of them, capture again on the right "
            "USBPcap interface (USBPcapN captures bus N; the Apex Pro has been on bus 2). Otherwise GG wrote no "
            "profile while the capture ran.")
    return max(counts, key=counts.get)


def transfers(frames):
    files, current, buffer = [], None, bytearray(1024)
    other = []
    for number, time, _, _, data in frames:
        op = data[0]
        if op == 0x88 and data[1] == 0x00:
            current = {"fs": int.from_bytes(data[2:4], "little"), "frame": number, "time": time, "image": bytearray()}
            files.append(current)
        elif op == 0x03 and current is not None:
            at, size = int.from_bytes(data[2:4], "little"), int.from_bytes(data[4:6], "little")
            buffer[at:at + size] = data[6:6 + size]
        elif op == 0x05 and current is not None:
            at, size = int.from_bytes(data[4:8], "little"), int.from_bytes(data[8:10], "little")
            image = current["image"]
            if len(image) < at + size:
                image.extend(bytes(at + size - len(image)))
            image[at:at + size] = buffer[:size]
        elif op == 0xEB and current is not None:
            current["commit"] = data[1]
        else:
            other.append((number, time, data))
    return files, other


def describe(file):
    image = bytes(file["image"])
    crc = "-"
    if len(image) >= CRC_OFFSET + 4:
        stored = int.from_bytes(image[CRC_OFFSET:CRC_OFFSET + 4], "little")
        crc = "OK" if stored == stm32_crc(image[:CRC_OFFSET]) else f"BAD (stored {stored:08x})"
    kind = {0x02: "profile", 0x03: "lighting"}.get(file["fs"] >> 8, "file")
    commit = file.get("commit")
    return (f"{kind} file 0x{file['fs']:04x} (config {(file['fs'] & 0xFF)}) at frame {file['frame']} "
            f"t={file['time']:.2f}s: {len(image)} bytes, schema 0x{int.from_bytes(image[:2], 'little'):04x}, "
            f"CRC {crc}, commit {'slot %d' % commit if commit else 'none'}, sha256 {hashlib.sha256(image).hexdigest()[:16]}")


def diff(before, after, title):
    length = min(len(before), len(after), PROFILE_LEN)
    changed = [i for i in range(length) if before[i] != after[i]]
    print(f"\n{title}: {len(changed)} bytes differ")
    groups = {}
    for offset in changed:
        label, key = field_of(offset)
        groups.setdefault(key, []).append((offset, label))
    for key, items in groups.items():
        for offset, label in items[:12]:
            print(f"  0x{offset:04x} ({offset:5d})  {before[offset]:02x} -> {after[offset]:02x}   {label}")
        if len(items) > 12:
            print(f"  ... {len(items) - 12} more in {key[0]}")
        # A whole 5-byte binding entry, before and after, when one byte of it changed.
        table = next((t for t in KEY_TABLES if t[0] == key[0]), None)
        if table and key[1] is not None:
            at = table[1] + key[1] * table[3]
            print(f"      entry {before[at:at + 5].hex(' ')}  ->  {after[at:at + 5].hex(' ')}")


def self_test():
    """The key table has 128 slots and the CRC matches known values; no pcap or tshark involved."""
    assert len(SLOTS) == 128, len(SLOTS)
    assert SLOTS[ANALOG_START:ANALOG_START + ANALOG_COUNT].count(0xFF) < ANALOG_COUNT
    # STM32 hardware CRC of one zero word (CRC-32/MPEG-2 of four zero bytes).
    assert stm32_crc(bytes(4)) == 0xC704DD7B, hex(stm32_crc(bytes(4)))

    def bytewise(data):  # the Rust `profile_checksum` form: each word's bytes MSB first, one byte at a time
        crc = 0xFFFFFFFF
        for i in range(0, len(data), 4):
            for byte in reversed(data[i:i + 4]):
                crc ^= byte << 24
                for _ in range(8):
                    crc = ((crc << 1) ^ 0x04C11DB7) & 0xFFFFFFFF if crc & 0x80000000 else (crc << 1) & 0xFFFFFFFF
        return crc

    # A region built the way the Rust tests build one: schema, every key bound to itself, 1.8 mm points, sealed.
    region = bytearray(PROFILE_LEN)
    region[:2] = (0x000F).to_bytes(2, "little")
    for slot, hid in enumerate(SLOTS):
        if hid != 0xFF:
            region[85 + 5 * slot:90 + 5 * slot] = bytes([0x51, hid, 0, 0, 0])
    for index in range(ANALOG_COUNT):
        region[2375 + index], region[2445 + index] = 46, 42
        region[2517 + index] = region[2587 + index] = 0xFF
    crc = stm32_crc(bytes(region[:CRC_OFFSET]))
    assert crc == bytewise(bytes(region[:CRC_OFFSET]))
    region[CRC_OFFSET:CRC_OFFSET + 4] = crc.to_bytes(4, "little")
    assert int.from_bytes(region[CRC_OFFSET:CRC_OFFSET + 4], "little") == stm32_crc(bytes(region[:CRC_OFFSET]))
    label, _ = field_of(85 + 5 * 1 + 1)  # base binding entry 1 (slot 1 = HID 0x3F), key code byte
    assert "base binding [1] HID 0x3F" in label, label
    label, _ = field_of(2375 + 3)
    assert label.startswith("actuation H (fires) [3]"), label
    print("self-test ok: 128 key slots, CRC vectors, field names")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("capture", type=Path, nargs="?")
    parser.add_argument("--self-test", action="store_true", help="check the key table and the CRC, then exit")
    parser.add_argument("--backup", type=Path, help="a slotN.bin of an OpenGG backup to diff the first write against")
    parser.add_argument("--all-frames", action="store_true", help="list every non-transfer frame, not only the first 40")
    args = parser.parse_args()
    if args.self_test:
        self_test()
        return
    if args.capture is None:
        parser.error("a capture file is required unless --self-test is given")

    frames = list(host_frames(args.capture))
    bus, address = the_keyboard(frames)
    frames = [f for f in frames if (f[2], f[3]) == (bus, address)]
    print(f"keyboard at bus {bus} address {address}: {len(frames)} host frames with data")
    files, other = transfers(frames)
    for file in files:
        print("  " + describe(file))

    profiles = [f for f in files if f["fs"] >> 8 == 0x02]
    if args.backup and profiles:
        diff(args.backup.read_bytes(), profiles[0]["image"], f"backup {args.backup.name} -> first profile write")
    for a, b in zip(profiles, profiles[1:]):
        diff(a["image"], b["image"], f"profile write @{a['frame']} (0x{a['fs']:04x}) -> @{b['frame']} (0x{b['fs']:04x})")

    print(f"\nhost frames outside file transfers: {len(other)}")
    runs = []
    for number, time, data in other:
        key = data[:2].hex(" ")
        if runs and runs[-1][0] == key and not args.all_frames:
            runs[-1][1] += 1
        else:
            runs.append([key, 1, number, time, data])
    for key, count, number, time, data in runs if args.all_frames else runs[:40]:
        print(f"  frame {number:6d} t={time:8.2f}s  {data[:16].hex(' ')}{'  x%d' % count if count > 1 else ''}")
    if not args.all_frames and len(runs) > 40:
        print(f"  ... {len(runs) - 40} more runs (--all-frames)")


if __name__ == "__main__":
    main()
