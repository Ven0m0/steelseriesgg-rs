//! Apex Pro TKL 2023 specific implementations.

use super::apex_pro_tkl_2023_profile::{HallTable, PROFILE_LEN, actuation_raw_in, checksum_matches, profile_chunks};
use super::key_action::{
    MAPPING_KEYS, MappingLayer, default_key_mappings, key_mapping_read_request, key_mapping_reports, macro_data,
    macro_read_requests, merge_key_mappings, parse_device_query, parse_key_mapping_reply, verify_key_mappings,
};
use super::model_caps::{MINI_LIGHTING_KEYS, ModelCaps, TKL_2024_LIGHTING_KEYS, model_caps};
use super::models::{DirectFrame, OledImage, Screen, ScreenFamily, keyboard_model};
use super::{GenericKeyboard, Keyboard};
use crate::devices::hid_reports::{
    AnalogKeyCommand, Apex2022DisplayCommand, CommandCode, DeviceQueryCommand, DirectFrameCommand,
    GameSenseOledCommand, Gen3ProfileReadCommand, HallLayer, HidCommand, HidDeviceType, HidReportBuilder,
    KEYBOARD_REPORT_SIZE, KeyBinding, LoadProfileCommand, MacroReadCommand, MetaToggleCommand,
    OnboardFirmwareVersionCommand, PROFILE_CHUNK_REPORT_SIZE, ProfileCommitCommand, ProfileEraseCommand, RapidTapPair,
    RegionWriteCommand, ScreenReleaseCommand, SetProfileVolatileCommand, WirelessOledCommand,
};
use crate::devices::key_mapping::{KeyAddress, KeyId, KeyMapping};
use crate::devices::zone_mapping::{ZoneEffect, ZoneMapping};
use crate::devices::{Device, DeviceInfo, DeviceType};
use crate::rgb::{Color, PerKeyEffect};
use crate::{Error, Result};
use async_trait::async_trait;
use std::ops::{Deref, DerefMut};

/// Report length of OpenRGB's Gen 1 `0x3A` frame (report-ID byte included). The original Apex Pro (PID 0x1610) takes
/// it with the 112-key table, no init; confirmed there for solid colours, 25 fps effects and per-key colours (ISO-DE,
/// Linux, 2026-12-06, issue #372).
const APEX_2023_PACKET_LENGTH: usize = 643;

/// [EXPERIMENTAL] Report length of the Apex 9 TKL / Apex 9 Mini direct frame (OpenRGB's
/// `direct_packet_length_map`, via a community fork). Holds `(513 - 3) / 4 = 127` entries.
const APEX_9_PACKET_LENGTH: usize = 513;

/// TKL key HID codes (from OpenRGB SteelSeriesApexController.cpp).
const TKL_KEYS: &[u8] = &[
    0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16,
    0x17, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x1D, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29,
    0x2A, 0x2B, 0x2C, 0x2D, 0x2E, 0x2F, 0x30, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3D,
    0x3E, 0x3F, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x4B, 0x4C, 0x4D, 0x4E, 0x4F, 0x50,
    0x51, 0x52, 0x64, 0xE0, 0xE1, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xF0, 0x31, 0x87, 0x88, 0x89, 0x8A, 0x8B, 0x53,
    0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x5B, 0x5C, 0x5D, 0x5E, 0x5F, 0x60, 0x61, 0x62, 0x63,
    // The SteelSeries logo LED. Omitting it leaves the logo lit in the previous
    // profile colour while the rest of the board follows direct mode.
    0xFB,
];

/// [EXPERIMENTAL] Key table SteelSeries GG sends to the wired Apex Pro TKL 2023 (PID 0x1628).
/// Read from a USBPcap capture of GG (2026-10-14, firmware 1.19.7); order is GG's, count byte was
/// always 0x54. See docs/development/apex-pro-tkl-2023-gg-capture.md.
pub(crate) const WIRED_2023_KEYS: &[u8] = &[
    0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16,
    0x17, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x1D, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x29, 0x2A,
    0x2B, 0x2C, 0x2D, 0x2E, 0x2F, 0x30, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F,
    0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x49, 0x4A, 0x4B, 0x4C, 0x4D, 0x4E, 0x4F, 0x50, 0x51, 0x52, 0xE0, 0xE1, 0xE2,
    0xE3, 0xE4, 0xE5, 0xE7, 0xF0, 0x28, 0x31, 0xE6,
];

/// [EXPERIMENTAL] Report-ID byte plus the 644 bytes GG puts on the wire for the wired 2023 model.
const WIRED_2023_PACKET_LENGTH: usize = 645;

/// [EXPERIMENTAL] Report length of the wireless boards' direct frame, through the receiver and over the cable (GG 125
/// spec via OpenGG ffa4ae08, 2026-12-09).
const WIRELESS_PACKET_LENGTH: usize = 642;

/// [EXPERIMENTAL] OpenRGB's Gen 1 frame (`0x3A`, 643 bytes, 112 keys, no init): original Apex Pro, Apex Pro TKL
/// `0x1614` (confirmed, see the rules file), and from a community fork's table the Apex 5, Apex 7 TKL and Apex Pro
/// (2024). The Apex 7 `0x1612` and Apex 7 (2024) `0x1652` take it per GG's 125 spec via OpenGG ffa4ae08
/// (2026-12-09), untested.
pub(crate) const GEN1_FRAME: DirectFrame = DirectFrame {
    packet_id: CommandCode::ApexGen1Direct,
    length: APEX_2023_PACKET_LENGTH,
    keys: TKL_KEYS,
};
/// The ISO-only keys `#'` (`0x32`) and `<>|` (`0x64`), which the spec's US layout leaves out.
const ISO_KEYS: [u8; 2] = [0x32, 0x64];

/// The 2024 TKL spec layout plus `ISO_KEYS`. A frame names keys by HID usage and the board ignores usages it lacks
/// (an ISO-DE `0x1642` with `0x31` in the frame, 2026-12-12), so one table covers US and ISO boards.
const TKL_2024_DIRECT_KEYS: [u8; 87] = {
    let mut keys = [0u8; 87];
    let mut i = 0;
    while i < TKL_2024_LIGHTING_KEYS.len() {
        keys[i] = TKL_2024_LIGHTING_KEYS[i];
        i += 1;
    }
    keys[85] = ISO_KEYS[0];
    keys[86] = ISO_KEYS[1];
    keys
};

/// [EXPERIMENTAL] Wired Apex Pro TKL (2024) `0x1642` and its Cyber / Steel siblings: `0x40` in 645 bytes with the
/// spec's 85-key layout plus the ISO keys, no init (GG 125 spec via OpenGG ffa4ae08, 2026-12-09). Solid colour
/// confirmed on an ISO-DE `0x1642` (Linux, 2026-12-12), every key lit; the US layout without `ISO_KEYS` left `#'`
/// and `<>|` dark.
pub(crate) const GEN3_FRAME: DirectFrame = DirectFrame {
    packet_id: CommandCode::Apex2023Direct,
    length: WIRED_2023_PACKET_LENGTH,
    keys: &TKL_2024_DIRECT_KEYS,
};

/// [EXPERIMENTAL] The wireless boards' frame: `0x61` through the 2.4 GHz receiver, `0x21` over the cable, 642 bytes
/// (GG 125 spec via OpenGG ffa4ae08, 2026-12-09). Untested.
const fn wireless(through_receiver: bool, keys: &'static [u8]) -> DirectFrame {
    DirectFrame {
        packet_id: if through_receiver {
            CommandCode::Apex2023DirectWireless
        } else {
            CommandCode::RgbControl
        },
        length: WIRELESS_PACKET_LENGTH,
        keys,
    }
}
/// [EXPERIMENTAL] Apex Pro TKL (2023) Wireless, receiver `0x1630` and cable `0x1632`: the wired 2023 key table.
pub(crate) const WIRELESS_2023_RECEIVER_FRAME: DirectFrame = wireless(true, WIRED_2023_KEYS);
pub(crate) const WIRELESS_2023_CABLE_FRAME: DirectFrame = wireless(false, WIRED_2023_KEYS);
/// [EXPERIMENTAL] Apex Pro TKL Wireless (2024), receiver `0x1644` and cable `0x1646`: the 2024 TKL layout.
pub(crate) const WIRELESS_2024_RECEIVER_FRAME: DirectFrame = wireless(true, &TKL_2024_LIGHTING_KEYS);
pub(crate) const WIRELESS_2024_CABLE_FRAME: DirectFrame = wireless(false, &TKL_2024_LIGHTING_KEYS);
/// [EXPERIMENTAL] Apex Pro Mini Wireless, receiver `0x1624` and cable `0x1626`: the Mini layout (US keys only).
pub(crate) const MINI_WIRELESS_RECEIVER_FRAME: DirectFrame = wireless(true, &MINI_LIGHTING_KEYS);
pub(crate) const MINI_WIRELESS_CABLE_FRAME: DirectFrame = wireless(false, &MINI_LIGHTING_KEYS);

/// [EXPERIMENTAL] Apex 9 TKL `0x1634`: `0x40` in 513 bytes with the wired 2023 key table (count byte `0x54`), no init
/// and no firmware poll (GG 125 spec via OpenGG ffa4ae08, 2026-12-09). Untested.
pub(crate) const APEX_9_FRAME: DirectFrame = DirectFrame {
    packet_id: CommandCode::Apex2023Direct,
    length: APEX_9_PACKET_LENGTH,
    keys: WIRED_2023_KEYS,
};
/// [EXPERIMENTAL] Wired Apex Pro TKL 2023 (`0x1628`): GG's key table and frame size, and no `0x4B` init,
/// which the GG capture never showed.
pub(crate) const WIRED_2023_FRAME: DirectFrame = DirectFrame {
    packet_id: CommandCode::Apex2023Direct,
    length: WIRED_2023_PACKET_LENGTH,
    keys: WIRED_2023_KEYS,
};

/// [EXPERIMENTAL] Apex Pro Mini (`0x161E`) and Apex Pro Mini (2024) (`0x1648`): the `0x40` direct frame in the
/// board's 513-byte feature report, the prism-sync layout of the Mini as key table (GG specs `apex_pro_mini`,
/// `apex_pro_mini_2024`, 2026-11-11), no `0x4B` init as for `0x1628`. Also the Apex 9 Mini (`0x1620`), whose spec
/// uses the same layout. US layout only: ISO, UK and JP boards would light a nonexistent `0x31` and leave `0x32` /
/// `0x64` dark (the `F2` layout query is refused on 513-byte boards, so the layout is not detected). Untested on
/// hardware.
pub(crate) const MINI_FRAME: DirectFrame = DirectFrame {
    packet_id: CommandCode::Apex2023Direct,
    length: APEX_9_PACKET_LENGTH,
    keys: &MINI_LIGHTING_KEYS,
};

/// [EXPERIMENTAL] Slot order of the per-key tables in GG's 12,500-byte profile blob for the wired
/// Apex Pro TKL 2023 (PID 0x1628): index = slot, value = HID usage. Physical rows, left to right.
///
/// Source: GG USBPcap captures and GG's engine database (2026-10-14, firmware 1.19.7).
/// - Captured with a single-key edit: slots 1, 16, 24, 27, 29, 37, 41, 42, 44, 53, 55, 56, 57, 58, 60, 63-67.
/// - Matched as a set against GG's stored config: ISO/JIS keys (13, 40, 43, 54, 59, 61, 62; identity within
///   the set follows the JIS/ISO layout) and Tab/Caps (14, 28).
/// - Remaining slots follow the row order; slot 0 (grave) is the only key left for it.
/// - GG's decrypted device spec (`apex_pro_tkl_2022` `device-key-idx-to-hid`, first 70 entries minus its two
///   blanks) lists the same 68 usages in the same order, an independent check of every slot (2026-10-25).
///
/// The checksum at offset 12320 is solved (`apex_pro_tkl_2023_profile`). Writing the blob is implemented and gated
/// (`ssgg onboard gen3-write --yes`, `can_write_profile`), but the write chain (`02 01`, `03 01`, `B1`) has not been
/// sent from `ssgg` on hardware (`[EXPERIMENTAL]`); the read-back (`read_gen3_profile`) is confirmed (2026-11-10).
pub const WIRED_2023_PROFILE_SLOTS: [u8; 68] = [
    // ` 1 2 3 4 5 6 7 8 9 0 - = Yen
    0x35, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2D, 0x2E, 0x89,
    // Tab Q W E R T Y U I O P [ ] \
    0x2B, 0x14, 0x1A, 0x08, 0x15, 0x17, 0x1C, 0x18, 0x0C, 0x12, 0x13, 0x2F, 0x30, 0x31,
    // Caps A S D F G H J K L ; ' ISO-# Enter
    0x39, 0x04, 0x16, 0x07, 0x09, 0x0A, 0x0B, 0x0D, 0x0E, 0x0F, 0x33, 0x34, 0x32, 0x28,
    // LShift ISO-\ Z X C V B N M , . / Ro RShift
    0xE1, 0x64, 0x1D, 0x1B, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0x87, 0xE5,
    // LCtrl LGui LAlt Muhenkan Space Henkan Kana RAlt RGui Fn RCtrl Backspace
    0xE0, 0xE3, 0xE2, 0x8B, 0x2C, 0x8A, 0x88, 0xE6, 0xE7, 0xF0, 0xE4, 0x2A,
];

/// [EXPERIMENTAL] Profile-blob offset of the actuation-point table (GG `hall_thresholds.h`).
/// Each per-key table has 70 slots; slots 68-69 are unused.
pub const PROFILE_ACTUATION_OFFSET: usize = 1084;
/// [EXPERIMENTAL] Reset point (GG `hall_thresholds.l`).
pub const PROFILE_RESET_OFFSET: usize = 1154;
/// [EXPERIMENTAL] Release mode (GG `release_mode`): 0 off, 2 Rapid Trigger, 3 Key Guard.
pub const PROFILE_RELEASE_MODE_OFFSET: usize = 1446;
/// [EXPERIMENTAL] Rapid Trigger sensitivity (GG `rapid_trigger_sensitivity`).
pub const PROFILE_RT_SENSITIVITY_OFFSET: usize = 1516;

/// [EXPERIMENTAL] Slot of an analog key in the wired 2023 profile tables, or `None` for keys
/// without one (Esc, F-row, navigation cluster).
pub fn profile_slot(usage: u8) -> Option<usize> {
    WIRED_2023_PROFILE_SLOTS.iter().position(|&u| u == usage)
}

/// [EXPERIMENTAL] One live analog-key setting for every analog key of the wired board (`0x1628`), sent as
/// an [`AnalogKeyCommand`]. Spec-derived (GG `apex_pro_tkl_2022`, 2026-10-24), untested on hardware; whether
/// a setting survives a power cycle is unknown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnalogSetting {
    /// Actuation of one layer at a distance in tenths of a mm (1..=40), or `None` for all-zero thresholds
    /// (the second layer read all zero on the owner's board, which GG showed as no second actuation).
    Actuation { layer: HallLayer, tenths_mm: Option<u8> },
    /// Per-key thresholds of one layer as `(hid, h, l)`, exactly the 68 analog keys; see [`key_actuation_setting`].
    Thresholds { layer: HallLayer, keys: Vec<(u8, u8, u8)> },
    /// Release mode (0, 2, 3 or 4) of every analog key.
    ReleaseMode(u8),
    /// Rapid-trigger sensitivity of every analog key in tenths of a mm, 1 to 40.
    RapidTriggerSensitivity(u8),
    /// Rapid tap on or off.
    RapidTap(bool),
    /// The full rapid-tap pair list; it replaces whatever pairs the board held.
    RapidTapPairs(Vec<RapidTapPair>),
}

/// The analog keys in GG's frame order: `device-analog-hid-codes`, the profile slots sorted by HID usage.
fn analog_keys() -> [u8; 68] {
    let mut keys = WIRED_2023_PROFILE_SLOTS;
    keys.sort_unstable();
    keys
}

/// [EXPERIMENTAL] The report an [`AnalogSetting`] puts on the wire for the wired board, report-ID byte first,
/// and whether it is a feature report. `table` turns distances into raw hall pairs: the board's
/// [`ModelCaps::actuation_points`].
///
/// # Errors
///
/// Returns an error for a distance outside 0.1-4.0 mm, a bad mode, or a rapid-tap key without an analog switch.
pub fn analog_report(setting: &AnalogSetting, table: &HallTable) -> Result<(Vec<u8>, bool)> {
    let keys = analog_keys();
    let frame: Option<HallFrame>;
    let pairs: Vec<(u8, u8)>;
    let command = match setting {
        AnalogSetting::Actuation { .. } | AnalogSetting::Thresholds { .. } => {
            frame = hall_frame(setting, table)?;
            let (layer, triples) = frame.as_ref().ok_or_else(|| {
                crate::Error::InvalidConfig("an actuation setting without a threshold frame".to_string())
            })?;
            AnalogKeyCommand::HallThresholds {
                layer: *layer,
                keys: triples,
            }
        }
        AnalogSetting::ReleaseMode(value) | AnalogSetting::RapidTriggerSensitivity(value) => {
            pairs = keys.iter().map(|&hid| (hid, *value)).collect();
            if matches!(setting, AnalogSetting::ReleaseMode(_)) {
                AnalogKeyCommand::ReleaseMode(&pairs)
            } else {
                AnalogKeyCommand::RapidTriggerSensitivity(&pairs)
            }
        }
        AnalogSetting::RapidTap(on) => AnalogKeyCommand::RapidTapEnable(*on),
        AnalogSetting::RapidTapPairs(list) => {
            if let Some(hid) = list
                .iter()
                .flat_map(|p| [p.hid_1, p.hid_2])
                .find(|hid| profile_slot(*hid).is_none())
            {
                return Err(crate::Error::InvalidConfig(format!(
                    "HID usage {hid:#04x} has no analog switch on this board"
                )));
            }
            AnalogKeyCommand::RapidTapPairs(list)
        }
    };
    let mut buf = vec![0u8; command.report_len()];
    let size = HidReportBuilder::new(HidDeviceType::Keyboard).build_report(command, &mut buf)?;
    buf.truncate(size);
    Ok((buf, command.is_feature()))
}

/// One layer's `(hid, h, l)` threshold entries.
type HallFrame = (HallLayer, Vec<(u8, u8, u8)>);

/// The full `(hid, h, l)` frame an actuation setting sends, in GG's key order; `None` for other settings.
fn hall_frame(setting: &AnalogSetting, table: &HallTable) -> Result<Option<HallFrame>> {
    match setting {
        AnalogSetting::Actuation { layer, tenths_mm } => {
            let (h, l) = tenths_mm.map_or(Ok((0, 0)), |tenths| actuation_raw_in(table, tenths))?;
            Ok(Some((*layer, analog_keys().iter().map(|&hid| (hid, h, l)).collect())))
        }
        AnalogSetting::Thresholds { layer, keys } => {
            let mut hids: Vec<u8> = keys.iter().map(|k| k.0).collect();
            hids.sort_unstable();
            if hids != analog_keys() {
                return Err(crate::Error::InvalidConfig(
                    "a threshold frame must list each of the 68 analog keys exactly once".to_string(),
                ));
            }
            let mut sorted = keys.clone();
            sorted.sort_unstable_by_key(|k| k.0);
            Ok(Some((*layer, sorted)))
        }
        _ => Ok(None),
    }
}

/// The last-sent frames: what ssgg last sent these boards, kept in a directory because they have no
/// read-back, so it is the only base a per-key change can be merged onto (a frame carries every key).
/// shortcut: only knows what ssgg sent; GG or on-board changes since then are invisible, upgrade if a
/// read-back is confirmed on hardware (`read_gen3_profile` for the thresholds).
struct SentFrames(std::path::PathBuf);

impl SentFrames {
    /// The store in ssgg's config directory; `None` when the platform has none.
    fn in_config() -> Option<Self> {
        crate::config::Config::config_dir().map(Self)
    }

    /// The requested (unscaled by brightness) `(usage, colour)` entries of the last direct frame sent to
    /// `product_id`; empty when none was saved.
    fn colours(&self, product_id: u16) -> Vec<(u8, Color)> {
        self.load(&Self::colours_name(product_id))
            .map(|bytes| parse_last_frame(&bytes))
            .unwrap_or_default()
    }

    fn save_colours(&self, product_id: u16, entries: &[(u8, Color)]) {
        let bytes: Vec<u8> = entries.iter().flat_map(|(u, c)| [*u, c.r, c.g, c.b]).collect();
        self.save(&Self::colours_name(product_id), &bytes);
    }

    /// The last `(hid, h, l)` threshold frame sent for `layer` of `product_id`; `None` unless it holds exactly the
    /// 68 analog keys. Per board: the raw values follow each board's hall table.
    fn thresholds(&self, product_id: u16, layer: HallLayer) -> Option<Vec<(u8, u8, u8)>> {
        let bytes = self.load(&Self::thresholds_name(product_id, layer))?;
        let frame: Vec<_> = bytes.as_chunks::<3>().0.iter().map(|e| (e[0], e[1], e[2])).collect();
        (frame.len() == analog_keys().len()).then_some(frame)
    }

    fn save_thresholds(&self, product_id: u16, layer: HallLayer, frame: &[(u8, u8, u8)]) {
        let bytes: Vec<u8> = frame.iter().flat_map(|&(hid, h, l)| [hid, h, l]).collect();
        self.save(&Self::thresholds_name(product_id, layer), &bytes);
    }

    /// The software brightness (0-100) last set for `product_id`; 100 when none was saved.
    fn brightness(&self, product_id: u16) -> u8 {
        self.load(&Self::brightness_name(product_id))
            .and_then(|bytes| bytes.first().copied())
            .map_or(100, |level| level.min(100))
    }

    fn save_brightness(&self, product_id: u16, level: u8) {
        self.save(&Self::brightness_name(product_id), &[level]);
    }

    fn colours_name(product_id: u16) -> String {
        format!("direct-frame-{product_id:04x}.bin")
    }

    fn brightness_name(product_id: u16) -> String {
        format!("direct-brightness-{product_id:04x}.bin")
    }

    fn thresholds_name(product_id: u16, layer: HallLayer) -> String {
        format!("actuation-{product_id:04x}-layer{:02x}.bin", layer as u8)
    }

    fn load(&self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.0.join(name)).ok()
    }

    /// Best effort: a failed save only costs the next per-key change its merge base (or the next run its
    /// brightness), so it is logged and not propagated.
    fn save(&self, name: &str, bytes: &[u8]) {
        let path = self.0.join(name);
        let saved = std::fs::create_dir_all(&self.0)
            .map_err(crate::Error::from)
            .and_then(|()| crate::fs_utils::secure_write(&path, bytes));
        if let Err(e) = saved {
            tracing::warn!("Could not save {}: {e}", path.display());
        }
    }
}

/// Apply per-key changes `(hid, tenths of a mm)` to a saved frame, keeping every other key as it was.
fn merge_actuation(
    base: &[(u8, u8, u8)],
    layer: HallLayer,
    changes: &[(u8, u8)],
    table: &HallTable,
) -> Result<AnalogSetting> {
    let mut keys = base.to_vec();
    for &(hid, tenths_mm) in changes {
        let (h, l) = actuation_raw_in(table, tenths_mm)?;
        let entry = keys.iter_mut().find(|k| k.0 == hid).ok_or_else(|| {
            crate::Error::InvalidConfig(format!("HID usage {hid:#04x} has no analog switch on this board"))
        })?;
        *entry = (hid, h, l);
    }
    let setting = AnalogSetting::Thresholds { layer, keys };
    hall_frame(&setting, table)?;
    Ok(setting)
}

/// [EXPERIMENTAL] A per-key actuation change for the wired board, merged onto the last threshold frame ssgg
/// sent for `layer`. The board has no confirmed read-back, so with no saved frame this refuses rather than
/// guess the other 67 keys: send `ssgg actuation set <mm>` (all keys) first.
///
/// # Errors
///
/// Returns an error when no frame was saved, a key has no analog switch, or a distance is outside 0.1-4.0 mm.
pub fn key_actuation_setting(
    product_id: u16,
    layer: HallLayer,
    changes: &[(u8, u8)],
    table: &HallTable,
) -> Result<AnalogSetting> {
    key_actuation_setting_in(SentFrames::in_config().as_ref(), product_id, layer, changes, table)
}

/// [EXPERIMENTAL] A per-key actuation frame for the wired board built from `changes` alone, which must name every
/// analog key exactly once, so no saved frame is needed.
///
/// # Errors
///
/// Returns an error when `changes` do not name each analog key once, or a distance is outside 0.1-4.0 mm.
pub fn full_actuation_setting(layer: HallLayer, changes: &[(u8, u8)], table: &HallTable) -> Result<AnalogSetting> {
    let mut hids: Vec<u8> = changes.iter().map(|c| c.0).collect();
    hids.sort_unstable();
    if hids != analog_keys() {
        return Err(crate::Error::InvalidConfig(
            "a full actuation frame must name each of the 68 analog keys once".to_string(),
        ));
    }
    let blank: Vec<(u8, u8, u8)> = analog_keys().iter().map(|&hid| (hid, 0, 0)).collect();
    merge_actuation(&blank, layer, changes, table)
}

/// [`key_actuation_setting`] against a given store, so tests need not touch the user's config directory.
fn key_actuation_setting_in(
    sent: Option<&SentFrames>,
    product_id: u16,
    layer: HallLayer,
    changes: &[(u8, u8)],
    table: &HallTable,
) -> Result<AnalogSetting> {
    let base = sent
        .and_then(|sent| sent.thresholds(product_id, layer))
        .ok_or_else(|| {
            crate::Error::InvalidConfig(format!(
                "no saved {layer:?}-layer actuation frame: set every key once with `ssgg actuation set <mm>{}` \
                 so ssgg knows the other keys' values",
                if layer == HallLayer::Second { " --second" } else { "" }
            ))
        })?;
    merge_actuation(&base, layer, changes, table)
}

/// How long GG waits for the input report behind a Gen3 erase, commit or load frame (the spec's read-chunk HIDIO).
const GEN3_REPLY_TIMEOUT_MS: u64 = 5000;

/// A step of the Gen3 write chain and the input report that answered it (`None` when none came).
pub type Gen3Reply = (&'static str, Option<Vec<u8>>);

/// What a Gen3 on-board profile read collected: the firmware poll answer, the 3-byte header of
/// every chunk reply (meaning unknown, recorded for the hardware check), and the reassembled profile blob.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gen3ProfileRead {
    pub firmware: Option<String>,
    pub headers: Vec<Vec<u8>>,
    pub data: Vec<u8>,
}

impl Gen3ProfileRead {
    /// Whether the blob's stored checksum at offset 12320 matches its contents.
    pub fn checksum_ok(&self) -> bool {
        checksum_matches(&self.data)
    }
}

/// [EXPERIMENTAL] The chunk requests of a slot read, in order: `PROFILE_LEN / 500` = 25 chunks.
///
/// # Errors
///
/// Returns an error for a slot outside 0-4.
pub fn gen3_read_requests(slot: u8) -> Result<Vec<Gen3ProfileReadCommand>> {
    if slot >= Gen3ProfileReadCommand::SLOTS {
        return Err(crate::Error::InvalidConfig(format!(
            "profile slot {slot} out of range 0-{}",
            Gen3ProfileReadCommand::SLOTS - 1
        )));
    }
    let chunk = usize::from(Gen3ProfileReadCommand::CHUNK_LEN);
    Ok((0..PROFILE_LEN.div_ceil(chunk))
        .map(|i| Gen3ProfileReadCommand {
            fs_id: Gen3ProfileReadCommand::FIRST_PROFILE_FS + slot,
            size: Gen3ProfileReadCommand::CHUNK_LEN,
            offset: (i * chunk) as u32,
        })
        .collect())
}

/// Check the answer to an erase, commit or load frame: `command` echoed, then status byte 0, with or without
/// hidapi's leading report-ID byte (GG's captures: erase `02 00`, commit `b1 00 03 01`, load `b2 00 03 00`).
fn check_gen3_reply(step: &'static str, command: u8, reply: Option<Vec<u8>>) -> Result<Gen3Reply> {
    let Some(bytes) = reply else {
        return Err(crate::Error::DeviceCommunication(format!(
            "no input report within {GEN3_REPLY_TIMEOUT_MS} ms after {step}"
        )));
    };
    let body = match bytes.as_slice() {
        [0x00, rest @ ..] if rest.first() == Some(&command) => rest,
        all => all,
    };
    match body {
        [echo, 0x00, ..] if *echo == command => Ok((step, Some(bytes))),
        _ => Err(crate::Error::DeviceCommunication(format!(
            "unexpected answer after {step}: {:02x?}, expected {command:02x} 00 ...",
            &bytes[..bytes.len().min(8)]
        ))),
    }
}

/// GG's captured chunk replies all start `00 83 00` (report ID, command echo, status 0).
fn is_gen3_chunk_reply(reply: &[u8]) -> bool {
    reply.get(1) == Some(&(CommandCode::OnboardBufferRead as u8)) && reply.get(2) == Some(&0)
}

/// Split chunk replies (report-ID byte first, as hidapi returns them) into their headers and the blob.
fn assemble_gen3_replies(replies: &[Vec<u8>]) -> Result<(Vec<Vec<u8>>, Vec<u8>)> {
    let head = Gen3ProfileReadCommand::REPLY_HEADER_LEN;
    let chunk = usize::from(Gen3ProfileReadCommand::CHUNK_LEN);
    let mut headers = Vec::with_capacity(replies.len());
    let mut data = Vec::with_capacity(PROFILE_LEN);
    for (i, reply) in replies.iter().enumerate() {
        let body = reply.get(head..head + chunk).ok_or_else(|| {
            crate::Error::DeviceCommunication(format!(
                "profile read chunk {i}: reply of {} bytes, needs {}",
                reply.len(),
                head + chunk
            ))
        })?;
        if !is_gen3_chunk_reply(reply) {
            let hint = if reply[1] != CommandCode::OnboardBufferRead as u8 {
                "; another program answered in between (SteelSeries GG streams 0x40 lighting frames), close it and read again"
            } else {
                ""
            };
            return Err(crate::Error::DeviceCommunication(format!(
                "profile read chunk {i}: reply header {:02x} {:02x} {:02x}, expected 00 83 00{hint}",
                reply[0], reply[1], reply[2]
            )));
        }
        headers.push(reply[..head].to_vec());
        data.extend_from_slice(body);
    }
    data.truncate(PROFILE_LEN);
    Ok((headers, data))
}

/// A command built into a report (report-ID byte first) of `len` bytes.
fn command_report(command: impl HidCommand, len: usize) -> Result<Vec<u8>> {
    let mut buf = vec![0u8; len];
    let size = HidReportBuilder::new(HidDeviceType::Keyboard).build_report(command, &mut buf)?;
    buf.truncate(size);
    Ok(buf)
}

/// The id in a layout or region answer, `None` when `reply` is not that answer, `Err` when its error byte is set.
/// Treating a non-zero error byte as a failure is an assumption: the spec declares the byte's values as `0 1`
/// without saying which is which.
fn device_query_answer(reply: &[u8], query: DeviceQueryCommand) -> Option<Result<u8>> {
    let (error, id) = parse_device_query(reply, query)?;
    Some(if error == 0 {
        Ok(id)
    } else {
        Err(Error::DeviceCommunication(format!(
            "{query:?} query answered with error byte {error:#04x}"
        )))
    })
}

/// The 13 ms pause the board needs between consecutive commands.
fn command_gap() {
    std::thread::sleep(std::time::Duration::from_millis(Gen3ProfileReadCommand::COMMAND_GAP_MS));
}

/// A `90 00` firmware answer, told apart by its shape as OpenRGB's `GetVersion` does.
#[derive(Debug, Clone, PartialEq, Eq)]
enum FirmwareReply {
    /// `[report ID] 90 <err> <ASCII>`: Gen 2+ firmware echoes the command (`0x1628`, 1.19.7).
    Echoed(String),
    /// NUL-padded ASCII with no echo: Gen 1 firmware (Apex Pro TKL `0x1614` answered `4.8.1`, Linux, 2026-12-02;
    /// Apex 7 `0x1612` `4.16.8`).
    Bare(String),
}

impl FirmwareReply {
    fn version(&self) -> &str {
        match self {
            Self::Echoed(v) | Self::Bare(v) => v,
        }
    }
}

/// Parse a `90` answer. hidapi may or may not keep the report-ID byte, so an echoed answer is located by its
/// command byte and a bare one may start behind a `00`. GG treats a version starting with `@` (0x40) as an
/// error answer.
fn parse_firmware_reply(reply: &[u8]) -> Option<FirmwareReply> {
    let bare = reply.strip_prefix(&[0x00]).unwrap_or(reply);
    if bare.first().is_some_and(u8::is_ascii_digit) {
        return super::apex_7_profile::parse_firmware_version(bare).map(FirmwareReply::Bare);
    }
    let at = reply
        .iter()
        .position(|&b| b == CommandCode::OnboardFirmwareVersion as u8)?;
    super::apex_7_profile::parse_firmware_version(reply.get(at + 2..)?)
        .filter(|v| !v.starts_with('@'))
        .map(FirmwareReply::Echoed)
}

/// Colour of `usage` in a per-key request (last entry wins), else its colour in `previous`, else black.
fn per_key_color(key_colors: &[(u8, Color)], previous: &[(u8, Color)], usage: u8) -> Color {
    [key_colors, previous]
        .into_iter()
        .find_map(|list| list.iter().rev().find(|(k, _)| *k == usage))
        .map_or(Color::BLACK, |(_, c)| *c)
}

/// `[usage][R][G][B]` entries, as `SentFrames` keeps a direct frame.
fn parse_last_frame(bytes: &[u8]) -> Vec<(u8, Color)> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|e| (e[0], Color::new(e[1], e[2], e[3])))
        .collect()
}

/// Apex Pro TKL 2023 implementation; also drives the other models that take direct-mode lighting
/// frames as feature reports (Gen 3, and `[EXPERIMENTAL]` the original Apex Pro).
pub struct ApexProTkl2023 {
    inner: GenericKeyboard,
    /// Software brightness (0-100) applied to every direct frame; see `set_direct_brightness`.
    brightness: u8,
    sent: Option<SentFrames>,
}

impl ApexProTkl2023 {
    /// Create from a generic keyboard; the software brightness is the level last saved for this model.
    pub fn new(keyboard: GenericKeyboard) -> Self {
        if keyboard_model(keyboard.info().product_id).is_some_and(|model| model.us_key_table_without_layout_query) {
            tracing::warn!(
                "{} direct lighting supports US layouts only; layout detection is unavailable. \
                 ISO/UK/JP layouts may leave keys unlit or address nonexistent keys",
                keyboard.info().name
            );
        }
        let sent = SentFrames::in_config();
        let brightness = sent.as_ref().map_or(100, |s| s.brightness(keyboard.info().product_id));
        Self {
            inner: keyboard,
            brightness,
            sent,
        }
    }

    /// Create for wireless model without a hidapi device handle.
    /// Uses raw hidraw feature reports only.
    pub fn new_wireless_raw(info: DeviceInfo) -> Self {
        Self::new(GenericKeyboard::new_without_device(info))
    }

    /// Whether this device uses the new 2023 per-key direct protocol.
    fn uses_new_protocol(&self) -> bool {
        self.direct_packet_id().is_some()
    }

    /// The direct frame of this model's [`KeyboardModel`](super::models::KeyboardModel) row; `None` when the model
    /// has no direct frame.
    fn model_frame(&self) -> Option<DirectFrame> {
        keyboard_model(self.inner.info().product_id)?.direct
    }

    /// The frame to build. Models without a direct frame never send one (every sender checks
    /// `uses_new_protocol`); the Gen 3 fallback only keeps the helpers total.
    fn frame(&self) -> DirectFrame {
        self.model_frame().unwrap_or(GEN3_FRAME)
    }

    fn direct_keys(&self) -> &'static [u8] {
        self.frame().keys
    }

    fn direct_packet_length(&self) -> usize {
        self.frame().length
    }

    /// Direct-mode packet ID, or `None` if the model has no direct frame. The wireless boards take `0x61` through
    /// the receiver and `0x21` over the cable, per GG's 125 spec (via OpenGG ffa4ae08, 2026-12-09); a community
    /// fork's code comment reported `0x61` over the cable on `0x1646`, with no test record. Untested here.
    fn direct_packet_id(&self) -> Option<CommandCode> {
        self.model_frame().map(|f| f.packet_id)
    }

    /// Send one direct-mode feature report covering every key in `direct_keys()`, and save it as the base of
    /// later per-key changes.
    fn send_direct_frame(&mut self, color_for: impl Fn(u8) -> Color) -> Result<()> {
        let entries = self.write_direct_frame(color_for, None)?;
        self.save_last_frame(&entries);
        Ok(())
    }

    /// Send one direct-mode feature report covering every key in `direct_keys()`; returns its unscaled entries.
    fn write_direct_frame(
        &mut self,
        color_for: impl Fn(u8) -> Color,
        brightness: Option<f32>,
    ) -> Result<Vec<(u8, Color)>> {
        let entries = self.direct_entries(color_for);
        let buf = match brightness {
            Some(level) => self.frame_for_brightness(&entries, level)?,
            None => self.frame_for(&entries)?,
        };
        self.inner.send_feature(&buf, buf.len())?;
        Ok(entries)
    }

    /// Remember the requested (unscaled) entries of a frame that reached the board, so repeated
    /// brightness changes do not compound.
    fn save_last_frame(&self, entries: &[(u8, Color)]) {
        if let Some(sent) = &self.sent {
            sent.save_colours(self.inner.info().product_id, entries);
        }
    }

    fn load_last_frame(&self) -> Vec<(u8, Color)> {
        self.sent
            .as_ref()
            .map(|sent| sent.colours(self.inner.info().product_id))
            .unwrap_or_default()
    }

    /// One entry per key in `direct_keys()`, in table order.
    fn direct_entries(&self, color_for: impl Fn(u8) -> Color) -> Vec<(u8, Color)> {
        self.direct_keys()
            .iter()
            .map(|&usage| (usage, color_for(usage)))
            .collect()
    }

    /// Frame for `entries` with the software brightness applied.
    fn frame_for(&self, entries: &[(u8, Color)]) -> Result<Vec<u8>> {
        self.frame_for_brightness(entries, f32::from(self.brightness) / 100.0)
    }

    /// Apply one brightness source without changing the saved CLI level or the unscaled entries.
    fn frame_for_brightness(&self, entries: &[(u8, Color)], brightness: f32) -> Result<Vec<u8>> {
        let factor = brightness.clamp(0.0, 1.0);
        let shown: Vec<(u8, Color)> = entries.iter().map(|(u, c)| (*u, c.scale(factor))).collect();
        let command = DirectFrameCommand {
            packet: self.frame().packet_id,
            report_len: self.direct_packet_length(),
            entries: &shown,
        };
        let mut buf = vec![0u8; command.report_len];
        let size = HidReportBuilder::new(HidDeviceType::Keyboard).build_report(command, &mut buf)?;
        buf.truncate(size);
        Ok(buf)
    }

    /// [EXPERIMENTAL] No brightness command is known for the direct models (GG scales colours in
    /// software), so save the level next to the last frame and resend that frame at it; later frames, in
    /// this run and later ones, are scaled too.
    fn set_direct_brightness(&mut self, level: u8) -> Result<()> {
        self.keep_direct_brightness(level);
        let previous = self.load_last_frame();
        if previous.is_empty() {
            tracing::warn!("No saved frame to dim; the level applies to the next frame");
            return Ok(());
        }
        self.send_direct_frame(|usage| per_key_color(&[], &previous, usage))
    }

    /// Save the software brightness for later frames, in this run and later ones, without sending a frame.
    fn keep_direct_brightness(&mut self, level: u8) {
        self.brightness = level.min(100);
        if let Some(sent) = &self.sent {
            sent.save_brightness(self.inner.info().product_id, self.brightness);
        }
    }

    /// Send per-key direct RGB using the new 643-byte feature report protocol.
    fn send_direct_rgb_new_protocol(&mut self, color: Color) -> Result<()> {
        self.send_direct_frame(|_| color)
    }

    /// [EXPERIMENTAL] Per-key colours as one direct frame. A frame replaces every key and the board has
    /// no known read-back, so unlisted keys keep the colour of the last frame ssgg sent (black if none).
    fn send_direct_key_colors(&mut self, key_colors: &[(u8, Color)]) -> Result<()> {
        for (usage, _) in key_colors.iter().filter(|(u, _)| !self.direct_keys().contains(u)) {
            tracing::warn!("HID usage {usage:#04x} is not addressable in direct mode; skipped");
        }
        if !key_colors.iter().any(|(usage, _)| self.direct_keys().contains(usage)) {
            return Err(crate::Error::DeviceCommunication(
                "None of the requested keys is addressable in direct mode".to_string(),
            ));
        }
        let previous = self.load_last_frame();
        if previous.is_empty() {
            tracing::warn!("No saved frame; keys not named are sent black");
        }
        self.send_direct_frame(|usage| per_key_color(key_colors, &previous, usage))
    }

    /// Sends the spec's live hall thresholds for every analog key (0.1-4.0 mm, value in 0.1 mm steps) where
    /// `can_set_actuation_live` holds; every other board refuses before anything is sent.
    pub fn set_actuation_point(&mut self, value: u8) -> Result<()> {
        self.send_analog_setting(&AnalogSetting::Actuation {
            layer: HallLayer::Primary,
            tenths_mm: Some(value),
        })?;
        self.inner.update_cached_actuation_point(value);
        Ok(())
    }

    /// The capability row of this keyboard when `allowed` holds for it; otherwise an error that says `what` is
    /// refused and `why`, before anything is sent. Models without a row are always refused.
    fn require_caps(&self, what: &str, allowed: impl Fn(&ModelCaps) -> bool, why: &str) -> Result<&'static ModelCaps> {
        let product_id = self.inner.info().product_id;
        match model_caps(product_id) {
            Some(caps) if allowed(caps) => Ok(caps),
            Some(_) => Err(crate::Error::DeviceCommunication(format!(
                "{what} is not supported on {product_id:#06x}: {why} [EXPERIMENTAL]"
            ))),
            None => Err(crate::Error::DeviceCommunication(format!(
                "{what} is not supported on {product_id:#06x}: no capability row for this model [EXPERIMENTAL]"
            ))),
        }
    }

    /// The boards whose typed commands (mapping, macro, query) are sized for the 645-byte feature report.
    fn require_645_byte_commands(&self, what: &str) -> Result<&'static ModelCaps> {
        self.require_caps(
            what,
            ModelCaps::can_take_645_byte_commands,
            "its feature report is not the 645 bytes this command is sized for",
        )
    }

    /// A key-mapping layer of this board; the layer's key list has to be the board's own.
    fn require_mapping(&self, what: &str, layer: MappingLayer) -> Result<()> {
        self.require_caps(
            what,
            |caps| {
                caps.can_take_645_byte_commands()
                    && caps.mapping_keys == MAPPING_KEYS
                    && (layer != MappingLayer::Second
                        || (caps.can_use_second_actuation_layer && caps.analog_keys == layer.keys()))
            },
            "its feature report size, key list or second actuation layer is not the 0x1628's",
        )
        .map(drop)
    }

    /// Send a report (report-ID byte first) as a feature report or as an output report, bytes as given.
    /// Not `send_raw`: that path prepends a second report-ID byte and drops repeated reports.
    fn send_report(&mut self, report: &[u8], feature: bool) -> Result<()> {
        if feature {
            self.inner.send_feature(report, report.len())
        } else {
            self.inner.write_profile_packet(report)
        }
    }

    /// [EXPERIMENTAL] Send one live analog-key setting, see [`AnalogSetting`]. Wired board only. Returns the
    /// board's `38 ...` answer if one arrives (rapid tap was captured answering `38 00 66`); what other
    /// answers mean is unknown, so it is only reported.
    pub fn send_analog_setting(&mut self, setting: &AnalogSetting) -> Result<Option<Vec<u8>>> {
        let caps = self.require_caps(
            "a live analog-key setting",
            |caps| caps.can_set_actuation_live && caps.actuation_points.is_some(),
            "its raw hall-threshold table is unknown, or it has no analog keys",
        )?;
        let table = caps
            .actuation_points
            .ok_or_else(|| crate::Error::DeviceCommunication("no hall-threshold table for this board".to_string()))?;
        let (report, feature) = analog_report(setting, table)?;
        self.send_report(&report, feature)?;
        if let (Some((layer, frame)), Some(sent)) = (hall_frame(setting, table)?, &self.sent) {
            sent.save_thresholds(caps.product_id, layer, &frame);
        }
        Ok(self.analog_reply())
    }

    /// First `0x38` input report within about 300 ms. A failed read only loses the diagnostic: the setting
    /// was already sent.
    fn analog_reply(&self) -> Option<Vec<u8>> {
        for _ in 0..3 {
            match self.inner.read_profile_input_packet(KEYBOARD_REPORT_SIZE, 100) {
                Ok(Some(reply)) if reply.first() == Some(&(CommandCode::AnalogKeys as u8)) => return Some(reply),
                Ok(Some(_)) => {}
                Ok(None) => return None,
                Err(e) => {
                    tracing::debug!("No analog-key answer read: {e}");
                    return None;
                }
            }
        }
        None
    }

    /// [EXPERIMENTAL] Send one display command (leave direct mode, OLED write or reset). The OLED commands go out in
    /// the frames of the keyboard's [`Screen`](super::models::Screen) row, the picture in its layout; only the
    /// `0x1628` screen is confirmed.
    pub fn send_display_command(&mut self, command: Apex2022DisplayCommand<'_>) -> Result<()> {
        let product_id = self.inner.info().product_id;
        let screen = keyboard_model(product_id).and_then(|model| model.screen);
        let refused = |why: &str| {
            Err(crate::Error::DeviceCommunication(format!(
                "this OLED command is not supported on {product_id:#06x}: {why} [EXPERIMENTAL]"
            )))
        };
        match (command, screen) {
            (Apex2022DisplayCommand::ClearDirect, _) => {
                self.require_caps(
                    "the direct-mode release",
                    |caps| caps.can_restore_onboard_lighting,
                    "its `clear_direct_write` output report has not been confirmed on hardware",
                )?;
                self.send_display_frame(command, command.is_feature())
            }
            (_, None) => refused("it has no OLED, or its OLED frames are unknown"),
            (Apex2022DisplayCommand::OnboardImage(_), Some(screen)) => {
                if !screen.can_store_image_onboard() {
                    return refused("its on-board OLED image frame is unknown");
                }
                self.send_display_frame(command, command.is_feature())
            }
            (Apex2022DisplayCommand::OledReset, Some(screen)) => match screen.family {
                ScreenFamily::DirectWrite => self.send_display_frame(command, command.is_feature()),
                ScreenFamily::GameSense => self.send_display_frame(ScreenReleaseCommand, false),
                ScreenFamily::Wireless { through_receiver } => {
                    self.send_display_frame(WirelessOledCommand::Release { through_receiver }, true)
                }
            },
            (Apex2022DisplayCommand::Oled(image), Some(screen)) => self.send_screen_image(screen, image),
        }
    }

    /// The picture in the frame and layout of `screen`.
    fn send_screen_image(&mut self, screen: Screen, image: &[u8; 640]) -> Result<()> {
        let packed;
        let image = match screen.layout {
            OledImage::RowMajor => image,
            OledImage::ColumnPacked => {
                packed = super::oled::column_packed(image);
                &packed
            }
        };
        match screen.family {
            ScreenFamily::DirectWrite => self.send_display_frame(Apex2022DisplayCommand::Oled(image), true),
            ScreenFamily::GameSense => self.send_display_frame(GameSenseOledCommand(image), true),
            ScreenFamily::Wireless { through_receiver } => self.send_display_frame(
                WirelessOledCommand::Image {
                    through_receiver,
                    image,
                },
                true,
            ),
        }
    }

    fn send_display_frame(&mut self, command: impl HidCommand, feature: bool) -> Result<()> {
        let mut buf = vec![0u8; PROFILE_CHUNK_REPORT_SIZE];
        let size = HidReportBuilder::new(HidDeviceType::Keyboard).build_report(command, &mut buf)?;
        self.send_report(&buf[..size], feature)
    }

    /// Read one on-board profile slot (0-4) with the spec's `83 01` chunk read. Read only: nothing here writes
    /// to the board. Confirmed on `0x1628` (firmware 1.19.7, 2026-11-10): all five slots, CRC matching.
    pub fn read_gen3_profile(&mut self, slot: u8) -> Result<Gen3ProfileRead> {
        self.require_caps(
            "the Gen3 on-board profile read",
            |caps| caps.can_read_profile,
            "its on-board profile is not the 0x1628's 12,500-byte blob",
        )?;
        let requests = gen3_read_requests(slot)?;
        let gap = std::time::Duration::from_millis(Gen3ProfileReadCommand::COMMAND_GAP_MS);
        let firmware = self.poll_firmware_version();
        let builder = HidReportBuilder::new(HidDeviceType::Keyboard);
        let mut replies = Vec::with_capacity(requests.len());
        for request in requests {
            std::thread::sleep(gap);
            let mut buf = vec![0u8; PROFILE_CHUNK_REPORT_SIZE];
            let size = builder.build_report(request, &mut buf)?;
            // A frame from another program (GG streams `0x40`) between our set and get replaces the answer: ask again.
            let mut reply = Vec::new();
            for _ in 0..3 {
                self.inner.send_feature(&buf[..size], size)?;
                std::thread::sleep(gap);
                reply = self
                    .inner
                    .read_profile_feature_packet(0x00, PROFILE_CHUNK_REPORT_SIZE)?;
                if is_gen3_chunk_reply(&reply) {
                    break;
                }
                std::thread::sleep(gap);
            }
            replies.push(reply);
        }
        let (headers, data) = assemble_gen3_replies(&replies)?;
        Ok(Gen3ProfileRead {
            firmware,
            headers,
            data,
        })
    }

    /// Send one output-report command of the Gen3 write chain.
    fn send_gen3_command(&mut self, command: impl HidCommand) -> Result<()> {
        let mut buf = vec![0u8; PROFILE_CHUNK_REPORT_SIZE];
        let size = HidReportBuilder::new(HidDeviceType::Keyboard).build_report(command, &mut buf)?;
        self.send_report(&buf[..size], false)
    }

    /// Discard input reports still queued, so a stale one cannot pass for the answer awaited next.
    fn drain_input_reports(&self) -> Result<()> {
        for _ in 0..32 {
            if self.inner.read_profile_input_packet(KEYBOARD_REPORT_SIZE, 0)?.is_none() {
                break;
            }
        }
        Ok(())
    }

    /// Wait for the input report GG waits for after `step` (5000 ms) and check it echoes `command` with status
    /// 0. No answer or another answer is an error because the chain must not go on blind.
    fn gen3_chain_reply(&self, step: &'static str, command: u8) -> Result<Gen3Reply> {
        let reply = self
            .inner
            .read_profile_input_packet(KEYBOARD_REPORT_SIZE, GEN3_REPLY_TIMEOUT_MS)?;
        check_gen3_reply(step, command, reply)
    }

    /// [EXPERIMENTAL] Write one on-board profile slot (0-4) the way GG does (USBPcap, 2026-11-10): erase
    /// (`02 01 <fs id>`, wait for an input report), 25 feature-report chunks `03 01 <fs id> ...` 13 ms apart, commit
    /// (`B1 <slot>`, wait for an input report). **Replaces the slot's stored profile**, and a failure after the
    /// erase leaves it erased or half written (the error says so): callers keep a backup first. Each answer must
    /// echo its command with status 0, and no chunk follows an erase that was not answered so. Wired board only.
    /// Not yet replayed from `ssgg` on hardware. The answers are returned for the log.
    pub fn write_gen3_profile(&mut self, slot: u8, blob: &[u8; PROFILE_LEN]) -> Result<Vec<Gen3Reply>> {
        self.require_caps(
            "the Gen3 on-board profile write",
            |caps| caps.can_write_profile,
            "not built for this board",
        )?;
        let erase = ProfileEraseCommand { slot };
        erase.validate()?;
        self.drain_input_reports()?;
        self.send_gen3_command(erase)?;
        // From here the slot may be erased: every failure says so.
        self.write_gen3_chain(slot, blob).map_err(|e| {
            crate::Error::DeviceCommunication(format!(
                "slot {slot} may be erased or half written after the erase was sent: {e}"
            ))
        })
    }

    /// The part of [`Self::write_gen3_profile`] that follows the erase frame.
    fn write_gen3_chain(&mut self, slot: u8, blob: &[u8; PROFILE_LEN]) -> Result<Vec<Gen3Reply>> {
        let gap = std::time::Duration::from_millis(Gen3ProfileReadCommand::COMMAND_GAP_MS);
        let builder = HidReportBuilder::new(HidDeviceType::Keyboard);
        let mut replies = Vec::with_capacity(2);
        replies.push(self.gen3_chain_reply("profile erase (02 01)", CommandCode::ProfileErase as u8)?);
        for chunk in profile_chunks(blob, Gen3ProfileReadCommand::FIRST_PROFILE_FS + slot) {
            std::thread::sleep(gap);
            let mut buf = vec![0u8; PROFILE_CHUNK_REPORT_SIZE];
            let size = builder.build_report(chunk, &mut buf)?;
            self.send_report(&buf[..size], true)?;
        }
        std::thread::sleep(gap);
        self.drain_input_reports()?;
        self.send_gen3_command(ProfileCommitCommand { slot })?;
        replies.push(self.gen3_chain_reply("profile commit (B1)", CommandCode::ProfileCommit as u8)?);
        Ok(replies)
    }

    /// [EXPERIMENTAL] Make the board run on-board profile `slot` (0-4): `B2 <slot>` (wait for an input report that
    /// echoes `B2` with status 0), then `34 00`, as GG does to activate. **Changes what the keyboard runs now.**
    /// Wired board only. Not yet replayed from `ssgg` on hardware.
    pub fn activate_gen3_profile(&mut self, slot: u8) -> Result<Vec<Gen3Reply>> {
        self.require_caps(
            "the Gen3 on-board profile activation",
            |caps| caps.can_switch_profile,
            "not built for this board",
        )?;
        let load = LoadProfileCommand { slot };
        load.validate()?;
        self.drain_input_reports()?;
        self.send_gen3_command(load)?;
        let reply = self.gen3_chain_reply("profile load (B2)", CommandCode::LoadProfile as u8)?;
        std::thread::sleep(std::time::Duration::from_millis(Gen3ProfileReadCommand::COMMAND_GAP_MS));
        self.send_gen3_command(SetProfileVolatileCommand { volatile: false })?;
        Ok(vec![reply])
    }

    /// `[EXPERIMENTAL]` The bindings of one layer (`B6` request, then a feature-report read). Wired board only.
    /// Spec-only: GG did not send `B6` on this board in the 2026-11-10 capture; untested from `ssgg`.
    pub fn read_key_mappings(&mut self, layer: MappingLayer) -> Result<Vec<KeyBinding>> {
        self.require_mapping("the key-mapping read", layer)?;
        self.send_report(&key_mapping_read_request(layer)?, true)?;
        command_gap();
        let reply = self
            .inner
            .read_profile_feature_packet(0x00, PROFILE_CHUNK_REPORT_SIZE)?;
        parse_key_mapping_reply(&reply, &layer.keys())
    }

    /// `[EXPERIMENTAL]` Write a whole layer: every `36` chunk, 13 ms apart. Whether it survives a power cycle is unknown.
    /// Wired board only.
    pub fn write_key_mappings(&mut self, layer: MappingLayer, entries: &[KeyBinding]) -> Result<()> {
        self.require_mapping("the key-mapping write", layer)?;
        self.require_caps(
            "the key-mapping write",
            |caps| caps.can_write_key_mappings,
            "key-mapping writes are only wired for the 0x1628",
        )?;
        for report in key_mapping_reports(layer, entries)? {
            self.send_report(&report, true)?;
            command_gap();
        }
        Ok(())
    }

    /// `[EXPERIMENTAL]` Read a layer, apply `changes`, write it back, then read it again and compare. A failed
    /// first read sends nothing; a read-back that differs from what was sent is an error naming the first key.
    pub fn set_key_mappings(&mut self, layer: MappingLayer, changes: &[KeyBinding]) -> Result<()> {
        let current = self.read_key_mappings(layer).map_err(|e| {
            Error::DeviceCommunication(format!("reading the {layer} layer failed, nothing was sent: {e}"))
        })?;
        let merged = merge_key_mappings(layer, &current, changes)?;
        self.write_key_mappings(layer, &merged)?;
        let read_back = self.read_key_mappings(layer).map_err(|e| {
            Error::DeviceCommunication(format!("the {layer} layer was written but the read-back failed: {e}"))
        })?;
        verify_key_mappings(layer, &merged, &read_back)
    }

    /// `[EXPERIMENTAL]` Write the reset state of a layer (base: every key its own usage; others: unbound).
    pub fn reset_key_mappings(&mut self, layer: MappingLayer) -> Result<()> {
        self.write_key_mappings(layer, &default_key_mappings(layer))
    }

    /// `[EXPERIMENTAL]` Assign the SteelSeries (meta) key to a HID usage (`00 35 <hid>`). Wired board only.
    pub fn meta_key(&mut self, hid: u8) -> Result<()> {
        self.require_caps(
            "the meta-key assignment",
            |caps| caps.can_set_meta_key,
            "not built for this board",
        )?;
        self.send_report(&command_report(MetaToggleCommand { hid }, KEYBOARD_REPORT_SIZE)?, false)
    }

    /// `[EXPERIMENTAL]` Physical layout id (`F2`). GG sends this at startup on this board.
    pub fn device_layout(&mut self) -> Result<u8> {
        self.query_device(DeviceQueryCommand::Layout)
    }

    /// `[EXPERIMENTAL]` Region id (`F5`). GG sends this at startup on this board.
    pub fn device_region(&mut self) -> Result<u8> {
        self.query_device(DeviceQueryCommand::Region)
    }

    /// `[EXPERIMENTAL]` **Writes flash**: set the region id (`00 75 <region>`). Wired board only.
    pub fn write_region(&mut self, region: u8) -> Result<()> {
        self.require_caps(
            "the region write",
            |caps| caps.can_write_region,
            "not built for this board",
        )?;
        self.send_report(
            &command_report(RegionWriteCommand { region }, KEYBOARD_REPORT_SIZE)?,
            false,
        )
    }

    /// `[EXPERIMENTAL]` The 9600 bytes of on-board macro data (16 `B7` chunk reads). Read only. Wired board only.
    pub fn read_macro_data(&mut self) -> Result<Vec<u8>> {
        self.require_caps(
            "the macro data read",
            |caps| caps.can_take_645_byte_commands() && caps.macro_data_size == MacroReadCommand::DATA_LEN,
            "its feature report or macro data size is not the 0x1628's",
        )?;
        let mut replies = Vec::new();
        for request in macro_read_requests() {
            command_gap();
            self.send_report(&command_report(request, PROFILE_CHUNK_REPORT_SIZE)?, true)?;
            command_gap();
            replies.push(
                self.inner
                    .read_profile_feature_packet(0x00, PROFILE_CHUNK_REPORT_SIZE)?,
            );
        }
        macro_data(&replies)
    }

    /// Send a layout or region query (output report) and take the first input report that carries its answer.
    fn query_device(&mut self, query: DeviceQueryCommand) -> Result<u8> {
        self.require_645_byte_commands("the layout/region query")?;
        self.send_report(&command_report(query, KEYBOARD_REPORT_SIZE)?, false)?;
        for _ in 0..5 {
            let Some(reply) = self.inner.read_profile_input_packet(KEYBOARD_REPORT_SIZE, 500)? else {
                break;
            };
            if let Some(answer) = device_query_answer(&reply, query) {
                return answer;
            }
        }
        Err(Error::DeviceCommunication(format!("no answer to the {query:?} query")))
    }

    /// The `90 00` firmware poll (GG `fw_version`); informational, so a failure is logged and gives `None`.
    pub fn poll_firmware_version(&self) -> Option<String> {
        self.poll_firmware_reply().map(|reply| reply.version().to_owned())
    }

    fn poll_firmware_reply(&self) -> Option<FirmwareReply> {
        let mut buf = [0u8; KEYBOARD_REPORT_SIZE];
        let poll = HidReportBuilder::new(HidDeviceType::Keyboard)
            .build_report(OnboardFirmwareVersionCommand::KEYBOARD, &mut buf)
            .and_then(|size| self.inner.write_profile_packet(&buf[..size]))
            .and_then(|()| self.inner.read_profile_input_packet(KEYBOARD_REPORT_SIZE, 200));
        match poll {
            Ok(reply) => reply.as_deref().and_then(parse_firmware_reply),
            Err(e) => {
                tracing::warn!("firmware poll failed: {e}");
                None
            }
        }
    }

    /// Set actuation point in millimeters.
    /// Precision is limited to 0.1mm increments.
    pub fn set_actuation_point_mm(&mut self, mm: f32) -> Result<()> {
        self.set_actuation_point(((mm * 10.0).round() as u8).min(40))
    }
}

// Delegate Device trait
impl Device for ApexProTkl2023 {
    fn info(&self) -> &DeviceInfo {
        self.inner.info()
    }

    fn device_type(&self) -> DeviceType {
        self.inner.device_type()
    }

    fn initialize(&mut self) -> Result<()> {
        // Direct-protocol models get no APPLY (0x09): it reverts direct lighting, GG's 0x1628 capture never sends
        // it, and before the report-ID fix it reached the board shifted (as `00 09`), so the confirmed 0x1628
        // lighting results ran without it.
        if self.uses_new_protocol() {
            return Ok(());
        }
        self.inner.initialize()
    }

    fn close(&mut self) -> Result<()> {
        self.inner.close()
    }

    fn is_connected(&self) -> bool {
        self.inner.is_connected()
    }

    fn send_raw(&mut self, data: &[u8]) -> Result<()> {
        self.inner.send_raw(data)
    }

    fn receive_raw(&mut self, buf: &mut [u8]) -> Result<usize> {
        self.inner.receive_raw(buf)
    }
}

// Delegate Keyboard trait
crate::impl_keyboard_with_delegation!(ApexProTkl2023, {
    async fn set_color(&mut self, color: Color) -> Result<()> {
        if self.uses_new_protocol() {
            return self.send_direct_rgb_new_protocol(color);
        }
        self.inner.set_color(color).await
    }

    async fn set_zone_colors(&mut self, colors: &[Color]) -> Result<()> {
        if self.uses_new_protocol() {
            // For zone colors, just use the first color for all keys via direct protocol
            let color = colors.first().copied().unwrap_or(Color::BLACK);
            return self.send_direct_rgb_new_protocol(color);
        }
        self.inner.set_zone_colors(colors).await
    }

    async fn apply(&mut self) -> Result<()> {
        // Direct mode is live-streamed. The APPLY/save command (0x09) makes the
        // controller fall back to its stored profile, discarding the colours we
        // just sent, so the board visibly ignores every RGB command.
        if self.uses_new_protocol() {
            return Ok(());
        }
        self.inner.apply().await
    }

    async fn set_brightness(&mut self, brightness: u8) -> Result<()> {
        if self.uses_new_protocol() {
            return self.set_direct_brightness(brightness);
        }
        self.inner.set_brightness(brightness).await
    }

    async fn set_brightness_without_redraw(&mut self, brightness: u8) -> Result<()> {
        if self.uses_new_protocol() {
            self.keep_direct_brightness(brightness);
            return Ok(());
        }
        self.inner.set_brightness(brightness).await
    }

    fn direct_brightness(&self) -> Option<u8> {
        self.uses_new_protocol().then_some(self.brightness)
    }

    async fn set_key_color(&mut self, key_id: KeyId, color: Color) -> Result<()> {
        self.set_key_colors(&[(key_id, color)]).await
    }

    async fn set_key_colors(&mut self, key_colors: &[(KeyId, Color)]) -> Result<()> {
        if !self.uses_new_protocol() {
            return self.inner.set_key_colors(key_colors).await;
        }
        let mapping = self.inner.get_key_mapping().ok_or_else(|| {
            crate::Error::DeviceCommunication("Per-key RGB not supported - no key mapping available".to_string())
        })?;
        let mut usages = Vec::with_capacity(key_colors.len());
        for (key_id, color) in key_colors {
            match mapping.get_key_address(*key_id) {
                Some(address) => usages.push((address.hid_code, *color)),
                None => tracing::warn!("Key {key_id:?} not found in key mapping"),
            }
        }
        self.send_direct_key_colors(&usages)
    }

    async fn set_key_color_direct(&mut self, address: KeyAddress, color: Color) -> Result<()> {
        self.set_key_colors_direct(&[(address, color)]).await
    }

    async fn set_key_colors_direct(&mut self, key_colors: &[(KeyAddress, Color)]) -> Result<()> {
        if !self.uses_new_protocol() {
            return self.inner.set_key_colors_direct(key_colors).await;
        }
        let usages: Vec<(u8, Color)> = key_colors.iter().map(|(a, c)| (a.hid_code, *c)).collect();
        self.send_direct_key_colors(&usages)
    }

    async fn set_key_region(&mut self, start_hid: u8, count: u8, color: Color) -> Result<()> {
        if !self.uses_new_protocol() {
            return self.inner.set_key_region(start_hid, count, color).await;
        }
        let usages: Vec<(u8, Color)> = (0..count).map(|i| (start_hid.wrapping_add(i), color)).collect();
        self.send_direct_key_colors(&usages)
    }

    fn direct_frame_keys(&self) -> Option<&'static [u8]> {
        self.uses_new_protocol().then(|| self.frame().keys)
    }

    async fn stream_direct_frame(&mut self, colors: &[(u8, Color)], brightness: Option<f32>) -> Result<()> {
        if !self.uses_new_protocol() {
            return Err(crate::Error::DeviceCommunication(
                "direct-mode frames are not supported by this keyboard".to_string(),
            ));
        }
        self.write_direct_frame(|usage| per_key_color(colors, &[], usage), brightness)
            .map(drop)
    }

    fn remember_direct_frame(&mut self, colors: &[(u8, Color)]) {
        if self.uses_new_protocol() {
            self.save_last_frame(&self.direct_entries(|usage| per_key_color(colors, &[], usage)));
        }
    }

    fn saved_direct_frame(&self) -> Option<Vec<(u8, Color)>> {
        let frame = self.load_last_frame();
        (self.uses_new_protocol() && !frame.is_empty()).then_some(frame)
    }

    fn read_actuation_point(&mut self) -> Result<u8> {
        self.inner.read_actuation_point()
    }

    fn set_actuation_point(&mut self, value: u8) -> Result<()> {
        self.set_actuation_point(value)
    }

    fn set_actuation_point_mm(&mut self, mm: f32) -> Result<()> {
        self.set_actuation_point_mm(mm)
    }

    fn send_analog_setting(&mut self, setting: &AnalogSetting) -> Result<Option<Vec<u8>>> {
        self.send_analog_setting(setting)
    }

    fn send_display_command(&mut self, command: Apex2022DisplayCommand<'_>) -> Result<()> {
        self.send_display_command(command)
    }

    fn read_gen3_profile(&mut self, slot: u8) -> Result<Gen3ProfileRead> {
        self.read_gen3_profile(slot)
    }

    fn write_gen3_profile(&mut self, slot: u8, blob: &[u8; PROFILE_LEN]) -> Result<Vec<Gen3Reply>> {
        self.write_gen3_profile(slot, blob)
    }

    fn activate_gen3_profile(&mut self, slot: u8) -> Result<Vec<Gen3Reply>> {
        self.activate_gen3_profile(slot)
    }

    fn firmware_version(&mut self) -> Result<Option<String>> {
        self.require_645_byte_commands("the firmware poll")?;
        Ok(self.poll_firmware_version())
    }

    fn profile_slot_firmware(&mut self) -> Result<Option<String>> {
        ApexProTkl2023::profile_slot_firmware(self)
    }

    fn read_profile_slot(&mut self, slot: u8) -> Result<Vec<u8>> {
        ApexProTkl2023::read_profile_slot(self, slot)
    }

    fn write_profile_slot(&mut self, slot: u8, region: &[u8]) -> Result<super::onboard::WriteStats> {
        ApexProTkl2023::write_profile_slot(self, slot, region)
    }

    fn deploy_profile_slot(&mut self, slot: u8) -> Result<()> {
        ApexProTkl2023::deploy_profile_slot(self, slot)
    }

    fn read_key_mappings(&mut self, layer: MappingLayer) -> Result<Vec<KeyBinding>> {
        self.read_key_mappings(layer)
    }

    fn set_key_mappings(&mut self, layer: MappingLayer, changes: &[KeyBinding]) -> Result<()> {
        self.set_key_mappings(layer, changes)
    }

    fn reset_key_mappings(&mut self, layer: MappingLayer) -> Result<()> {
        self.reset_key_mappings(layer)
    }

    fn meta_key(&mut self, hid: u8) -> Result<()> {
        self.meta_key(hid)
    }

    fn device_layout(&mut self) -> Result<u8> {
        self.device_layout()
    }

    fn device_region(&mut self) -> Result<u8> {
        self.device_region()
    }

    fn write_region(&mut self, region: u8) -> Result<()> {
        self.write_region(region)
    }

    fn read_macro_data(&mut self) -> Result<Vec<u8>> {
        self.read_macro_data()
    }
});

// Deref allows access to Device trait methods like send_raw/receive_raw
impl Deref for ApexProTkl2023 {
    type Target = GenericKeyboard;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl DerefMut for ApexProTkl2023 {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::keyboards::apex_pro_tkl_2023_profile::{
        ACTUATION_POINTS, TKL_2024_ACTUATION_POINTS, actuation_raw,
    };
    use crate::devices::product_ids;

    /// GG's `38 61` frame for every key of the `0x1642` at 3.0 mm, as captured (2026-12-12): ssgg's frame for the
    /// same setting matches it on every key the ISO-DE board has (GG left the six it lacks at its default).
    #[test]
    fn the_0x1642_frame_matches_ggs_capture() {
        let caps = model_caps(product_ids::APEX_PRO_TKL_2024).unwrap();
        let table = caps.actuation_points.unwrap();
        let setting = AnalogSetting::Actuation {
            layer: HallLayer::Primary,
            tenths_mm: Some(30),
        };
        let (report, feature) = analog_report(&setting, table).unwrap();
        assert!(feature);
        assert_eq!(report.len(), 645);
        assert_eq!(&report[..5], &[0x00, 0x38, 0x61, 0x44, 0x00]);
        let absent = [0x31, 0x87, 0x88, 0x89, 0x8A, 0x8B];
        for (i, &hid) in analog_keys().iter().enumerate() {
            assert_eq!(report[5 + 3 * i], hid);
            if !absent.contains(&hid) {
                assert_eq!((report[6 + 3 * i], report[7 + 3 * i]), (124, 113), "{hid:#04x}");
            }
        }
        for (tenths, pair) in [(10, (17, 15)), (18, (40, 37)), (25, (79, 72)), (40, (219, 213))] {
            assert_eq!(TKL_2024_ACTUATION_POINTS[tenths - 1], pair, "{tenths}");
        }
        assert_ne!(TKL_2024_ACTUATION_POINTS, ACTUATION_POINTS);
    }

    fn keyboard_for(product_id: u16) -> ApexProTkl2023 {
        let info = DeviceInfo {
            name: std::borrow::Cow::Borrowed("Test Apex Pro TKL"),
            device_type: DeviceType::Keyboard,
            vendor_id: crate::STEELSERIES_VENDOR_ID,
            product_id,
            interface_number: 3,
            usage_page: 0xFFC0,
            usage: 0x01,
            serial_number: None,
            manufacturer: Some("SteelSeries".to_string()),
            path: "/test/device/path".to_string(),
        };
        // Tests never read or write the user's saved frames and brightness.
        let mut keyboard = ApexProTkl2023::new_wireless_raw(info);
        keyboard.brightness = 100;
        keyboard.sent = None;
        keyboard
    }

    #[test]
    fn layout_and_region_answers_need_a_clear_error_byte() {
        assert_eq!(
            device_query_answer(&[0x00, 0xF2, 0, 1], DeviceQueryCommand::Layout)
                .unwrap()
                .unwrap(),
            1
        );
        assert_eq!(
            device_query_answer(&[0xF5, 0, 13], DeviceQueryCommand::Region)
                .unwrap()
                .unwrap(),
            13
        );
        assert!(
            device_query_answer(&[0x00, 0xF2, 1, 0], DeviceQueryCommand::Layout)
                .unwrap()
                .is_err()
        );
        assert!(device_query_answer(&[0x00, 0xF5, 0, 3], DeviceQueryCommand::Layout).is_none());
    }

    #[test]
    fn key_mapping_commands_are_refused_before_anything_is_sent_on_other_models() {
        let mut keyboard = keyboard_for(product_ids::APEX_PRO_TKL_2023_WIRELESS);
        assert!(keyboard.read_key_mappings(MappingLayer::Base).is_err());
        assert!(keyboard.set_key_mappings(MappingLayer::Base, &[]).is_err());
        assert!(keyboard.reset_key_mappings(MappingLayer::Meta).is_err());
        assert!(keyboard.meta_key(0xF0).is_err());
        assert!(keyboard.device_layout().is_err());
        assert!(keyboard.write_region(1).is_err());
        assert!(keyboard.read_macro_data().is_err());
    }

    #[test]
    fn tkl_key_grid_holds_exactly_the_wired_2023_keys_the_iso_keys_and_0xfb() {
        let mut grid: Vec<u8> = crate::devices::key_mapping::TKL_KEY_GRID
            .iter()
            .flatten()
            .copied()
            .filter(|&u| u != 0)
            .collect();
        let mut keys = WIRED_2023_KEYS.to_vec();
        keys.extend(ISO_KEYS);
        keys.push(0xFB);
        grid.sort_unstable();
        keys.sort_unstable();
        assert_eq!(grid, keys);
    }

    /// A wave reaches the ISO keys with their neighbours, not at the board's centre (ISO-DE `0x1642`, 2026-12-12).
    #[test]
    fn the_iso_keys_have_their_own_grid_positions() {
        use crate::devices::key_mapping::tkl_key_position;
        assert_eq!(tkl_key_position(0x32), Some((12.0 / 17.0, 3.0 / 5.0)));
        assert_eq!(tkl_key_position(0x64), Some((1.0 / 17.0, 4.0 / 5.0)));
        // Play/pause on the 2024 TKLs, right above Page Up (0x1642, 2026-12-12).
        assert_eq!(tkl_key_position(0xFB), Some((1.0, 0.0)));
    }

    #[test]
    fn wired_2023_effect_frame_colours_each_key_by_position() {
        let keyboard = keyboard_for(product_ids::APEX_PRO_TKL_2023);
        let effect = crate::rgb::Effect::Wave {
            colors: vec![Color::RED, Color::BLUE],
            speed: 0.0,
            direction: crate::rgb::WaveDirection::LeftToRight,
        };
        let rendered = crate::rgb::EffectEngine::new(effect, 0).compute_keys(keyboard.direct_frame_keys().unwrap());
        let frame = keyboard
            .frame_for(&keyboard.direct_entries(|usage| per_key_color(&rendered, &[], usage)))
            .unwrap();

        assert_eq!(&frame[..3], &[0x00, 0x40, 0x54]);
        let entries = frame[3..3 + WIRED_2023_KEYS.len() * 4].as_chunks::<4>().0;
        for (entry, (usage, colour)) in entries.iter().zip(&rendered) {
            assert_eq!(entry[0], *usage);
            assert_eq!(&entry[1..], &[colour.r, colour.g, colour.b], "usage {usage:#04x}");
        }
        let colour_of = |usage: u8| entries.iter().find(|e| e[0] == usage).map(|e| [e[1], e[2], e[3]]);
        // Left column red; F7 (column 8 of 17) near the end of the red-to-blue blend.
        assert_eq!(colour_of(0x29), Some([255, 0, 0]));
        assert_eq!(colour_of(0xE0), Some([255, 0, 0]));
        let f7 = colour_of(0x40).unwrap();
        assert!(f7[2] > 200 && f7[0] < 50, "F7 {f7:?}");
    }

    #[test]
    fn direct_brightness_persists_per_product_id() {
        let dir = tempfile::tempdir().unwrap();
        let store = SentFrames(dir.path().join("ssgg"));
        assert_eq!(store.brightness(product_ids::APEX_PRO_TKL_2023), 100);

        let mut keyboard = keyboard_for(product_ids::APEX_PRO_TKL_2023);
        keyboard.sent = Some(SentFrames(dir.path().join("ssgg")));
        // No saved frame, so nothing is sent; the level is still saved.
        keyboard.set_direct_brightness(30).unwrap();
        assert_eq!(store.brightness(product_ids::APEX_PRO_TKL_2023), 30);
        assert_eq!(store.brightness(product_ids::APEX_PRO_TKL_2024), 100);

        store.save_brightness(product_ids::APEX_PRO_TKL_2024, 250);
        assert_eq!(store.brightness(product_ids::APEX_PRO_TKL_2024), 100);
    }

    #[test]
    fn gen3_models_use_the_direct_protocol() {
        for pid in [
            product_ids::APEX_PRO_TKL_2024,
            product_ids::APEX_PRO_TKL_WIRELESS_2024_DONGLE,
            product_ids::APEX_PRO_TKL_WIRELESS_2024,
        ] {
            assert!(
                keyboard_for(pid).uses_new_protocol(),
                "PID {pid:#06x} should use the direct protocol"
            );
        }
    }

    #[test]
    fn packet_ids_follow_gg_specs() {
        // [EXPERIMENTAL] GG 125 spec via OpenGG ffa4ae08: 0x61 through the receiver, 0x21 over the cable.
        assert_eq!(
            keyboard_for(product_ids::APEX_PRO_TKL_WIRELESS_2024_DONGLE).direct_packet_id(),
            Some(CommandCode::Apex2023DirectWireless)
        );
        assert_eq!(
            keyboard_for(product_ids::APEX_PRO_TKL_WIRELESS_2024).direct_packet_id(),
            Some(CommandCode::RgbControl)
        );
        assert_eq!(
            keyboard_for(product_ids::APEX_PRO_TKL_2024).direct_packet_id(),
            Some(CommandCode::Apex2023Direct)
        );
    }

    #[test]
    fn wired_2023_uses_the_gg_captured_layout() {
        // [EXPERIMENTAL] layout read from a GG USBPcap capture, not yet confirmed on hardware.
        let keyboard = keyboard_for(product_ids::APEX_PRO_TKL_2023);
        assert!(keyboard.uses_new_protocol());
        assert_eq!(keyboard.direct_packet_id(), Some(CommandCode::Apex2023Direct));
        assert_eq!(keyboard.direct_keys().len(), 84);
        assert_eq!(keyboard.direct_packet_length(), 645);
        assert!(3 + keyboard.direct_keys().len() * 4 <= WIRED_2023_PACKET_LENGTH);
    }

    #[test]
    fn wired_2023_per_key_frame_lights_only_requested_keys() {
        let keyboard = keyboard_for(product_ids::APEX_PRO_TKL_2023);
        let requested = [(0x1A, Color::RED), (0x29, Color::BLUE)]; // W, Esc
        let frame = keyboard
            .frame_for(&keyboard.direct_entries(|usage| per_key_color(&requested, &[], usage)))
            .unwrap();

        assert_eq!(frame.len(), WIRED_2023_PACKET_LENGTH);
        assert_eq!(&frame[..3], &[0x00, 0x40, 0x54]);
        for (i, entry) in frame[3..3 + WIRED_2023_KEYS.len() * 4]
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
        {
            assert_eq!(entry[0], WIRED_2023_KEYS[i]);
            let expected = match entry[0] {
                0x1A => [255, 0, 0],
                0x29 => [0, 0, 255],
                _ => [0, 0, 0],
            };
            assert_eq!(&entry[1..], &expected, "usage {:#04x}", entry[0]);
        }
        assert!(frame[3 + WIRED_2023_KEYS.len() * 4..].iter().all(|&b| b == 0));
    }

    #[test]
    fn per_key_request_keeps_previous_colours_for_unlisted_keys() {
        let previous = parse_last_frame(&[0x1A, 1, 2, 3, 0x04, 9, 9, 9]);
        let requested = [(0x04, Color::RED)];

        assert_eq!(per_key_color(&requested, &previous, 0x04), Color::RED);
        assert_eq!(per_key_color(&requested, &previous, 0x1A), Color::new(1, 2, 3));
        assert_eq!(per_key_color(&requested, &previous, 0x05), Color::BLACK);
    }

    #[test]
    fn last_sent_colours_round_trip_per_product_id() {
        let dir = tempfile::tempdir().unwrap();
        let mut keyboard = keyboard_for(product_ids::APEX_PRO_TKL_2023);
        keyboard.sent = Some(SentFrames(dir.path().join("ssgg")));
        assert!(keyboard.load_last_frame().is_empty());

        let entries = [(0x1A, Color::RED), (0x04, Color::new(1, 2, 3))];
        keyboard.save_last_frame(&entries);
        assert_eq!(keyboard.load_last_frame(), entries);

        let mut other = keyboard_for(product_ids::APEX_PRO_TKL_2024);
        other.sent = Some(SentFrames(dir.path().join("ssgg")));
        assert!(other.load_last_frame().is_empty());
    }

    #[test]
    fn remembered_stream_frame_is_the_per_key_base() {
        let dir = tempfile::tempdir().unwrap();
        let mut keyboard = keyboard_for(product_ids::APEX_PRO);
        keyboard.sent = Some(SentFrames(dir.path().join("ssgg")));
        keyboard.save_last_frame(&[(0x04, Color::BLACK)]);

        keyboard.remember_direct_frame(&[(0x04, Color::RED), (0x1A, Color::BLUE)]);
        let saved = keyboard.load_last_frame();
        assert_eq!(saved.len(), keyboard.direct_keys().len(), "one entry per frame key");
        assert_eq!(per_key_color(&[], &saved, 0x04), Color::RED);
        assert_eq!(per_key_color(&[], &saved, 0x1A), Color::BLUE);
        assert_eq!(per_key_color(&[], &saved, 0x05), Color::BLACK);
    }

    #[test]
    fn key_actuation_merges_onto_the_last_sent_layer_only() {
        let dir = tempfile::tempdir().unwrap();
        let sent = SentFrames(dir.path().join("ssgg"));
        assert!(
            key_actuation_setting_in(
                Some(&sent),
                product_ids::APEX_PRO_TKL_2023,
                HallLayer::Primary,
                &[(0x1A, 10)],
                &ACTUATION_POINTS
            )
            .is_err()
        );

        let all = AnalogSetting::Actuation {
            layer: HallLayer::Primary,
            tenths_mm: Some(40),
        };
        let (layer, frame) = hall_frame(&all, &ACTUATION_POINTS).unwrap().unwrap();
        sent.save_thresholds(product_ids::APEX_PRO_TKL_2023, layer, &frame);
        // Raw values follow each board's table, so another board never merges onto this frame.
        assert!(
            key_actuation_setting_in(
                Some(&sent),
                product_ids::APEX_PRO_TKL_2024,
                HallLayer::Primary,
                &[(0x1A, 10)],
                &TKL_2024_ACTUATION_POINTS
            )
            .is_err()
        );

        let AnalogSetting::Thresholds { keys, .. } = key_actuation_setting_in(
            Some(&sent),
            product_ids::APEX_PRO_TKL_2023,
            HallLayer::Primary,
            &[(0x1A, 10)],
            &ACTUATION_POINTS,
        )
        .unwrap() else {
            panic!("a per-key change is a threshold frame");
        };
        let (h1, l1) = actuation_raw(10).unwrap();
        let (h40, l40) = actuation_raw(40).unwrap();
        assert_eq!(keys.len(), 68);
        assert!(keys.iter().all(|&(hid, h, l)| if hid == 0x1A {
            (h, l) == (h1, l1)
        } else {
            (h, l) == (h40, l40)
        }));
        assert!(
            key_actuation_setting_in(
                Some(&sent),
                product_ids::APEX_PRO_TKL_2023,
                HallLayer::Second,
                &[(0x1A, 10)],
                &ACTUATION_POINTS
            )
            .is_err()
        );
    }

    #[test]
    fn wired_2023_key_table_has_no_duplicates() {
        let mut seen = std::collections::HashSet::new();
        assert!(WIRED_2023_KEYS.iter().all(|k| seen.insert(*k)));
    }

    #[test]
    fn a_full_actuation_frame_needs_no_saved_frame_and_every_key() {
        let changes: Vec<(u8, u8)> = WIRED_2023_PROFILE_SLOTS.iter().map(|&hid| (hid, 15)).collect();
        let setting = full_actuation_setting(HallLayer::Primary, &changes, &ACTUATION_POINTS).unwrap();
        let (h, l) = actuation_raw(15).unwrap();
        let AnalogSetting::Thresholds { keys, .. } = setting else {
            panic!("a full change is a threshold frame");
        };
        assert_eq!(keys.len(), 68);
        assert!(keys.iter().all(|k| (k.1, k.2) == (h, l)));
        let mut with_stranger = changes.clone();
        with_stranger.push((0xE8, 15));
        assert!(full_actuation_setting(HallLayer::Primary, &with_stranger, &ACTUATION_POINTS).is_err());
        assert!(
            full_actuation_setting(HallLayer::Primary, &changes[1..], &ACTUATION_POINTS).is_err(),
            "a partial frame is refused"
        );
    }

    #[test]
    fn profile_slots_cover_exactly_ggs_analog_keys() {
        // `hall_thresholds.keys[].hid` from GG's stored config for this model, sorted by HID.
        let mut gg_analog_keys: Vec<u8> = (0x04..=0x39).filter(|&u| u != 0x29).collect();
        gg_analog_keys.extend([
            0x64, 0x87, 0x88, 0x89, 0x8A, 0x8B, 0xE0, 0xE1, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xF0,
        ]);
        let mut slots = WIRED_2023_PROFILE_SLOTS.to_vec();
        slots.sort_unstable();
        assert_eq!(slots, gg_analog_keys);
    }

    #[test]
    fn profile_slots_match_captured_single_key_edits() {
        let captured = [
            (0x1E, 1),  // 1
            (0x1A, 16), // W
            (0x13, 24), // P
            (0x31, 27), // backslash
            (0x04, 29), // A
            (0x0F, 37), // L
            (0x28, 41), // Enter
            (0xE1, 42), // LShift
            (0x1D, 44), // Z
            (0x38, 53), // slash
            (0xE5, 55), // RShift
            (0xE0, 56), // LCtrl
            (0xE3, 57), // LGui
            (0xE2, 58), // LAlt
            (0x2C, 60), // Space
            (0xE6, 63), // RAlt
            (0xE7, 64), // RGui / Menu
            (0xF0, 65), // Fn
            (0xE4, 66), // RCtrl
            (0x2A, 67), // Backspace
        ];
        for (usage, slot) in captured {
            assert_eq!(profile_slot(usage), Some(slot), "usage {usage:#04x}");
        }
    }

    #[test]
    fn analog_frames_cover_the_68_keys_in_hid_order() {
        let (report, feature) = analog_report(
            &AnalogSetting::Actuation {
                layer: HallLayer::Primary,
                tenths_mm: Some(20),
            },
            &ACTUATION_POINTS,
        )
        .unwrap();
        assert!(feature);
        assert_eq!(report.len(), 645);
        assert_eq!(&report[..8], &[0x00, 0x38, 0x61, 68, 0x00, 0x04, 0x39, 0x34]);
        let hids: Vec<u8> = report[5..5 + 68 * 3].iter().step_by(3).copied().collect();
        assert!(
            hids.windows(2).all(|w| w[0] < w[1]),
            "sorted, as GG's device-analog-hid-codes"
        );
        assert_eq!(hids.last(), Some(&0xF0));
        assert!(report[5 + 68 * 3..].iter().all(|&b| b == 0));

        let (cleared, _) = analog_report(
            &AnalogSetting::Actuation {
                layer: HallLayer::Second,
                tenths_mm: None,
            },
            &ACTUATION_POINTS,
        )
        .unwrap();
        assert_eq!(&cleared[..8], &[0x00, 0x38, 0x61, 68, 0x02, 0x04, 0, 0]);

        let (rt, _) = analog_report(&AnalogSetting::RapidTriggerSensitivity(2), &ACTUATION_POINTS).unwrap();
        assert_eq!(&rt[..6], &[0x00, 0x38, 0x65, 68, 0x04, 2]);
        assert_eq!(rt[4 + 68 * 2 - 1], 2);
    }

    #[test]
    fn per_key_actuation_changes_only_the_named_keys() {
        let base: Vec<(u8, u8, u8)> = analog_keys().iter().map(|&hid| (hid, 0x2F, 0x2A)).collect();
        let merged = merge_actuation(&base, HallLayer::Primary, &[(0x1A, 20), (0x04, 30)], &ACTUATION_POINTS).unwrap();
        let (report, _) = analog_report(&merged, &ACTUATION_POINTS).unwrap();
        let entries: Vec<&[u8]> = report[5..5 + 68 * 3].chunks(3).collect();
        for entry in &entries {
            let expected: &[u8] = match entry[0] {
                0x1A => &[0x1A, 0x39, 0x34],
                0x04 => &[0x04, 0x86, 0x7B],
                hid => &[hid, 0x2F, 0x2A],
            };
            assert_eq!(*entry, expected);
        }
        assert!(
            merge_actuation(&base, HallLayer::Primary, &[(0x29, 20)], &ACTUATION_POINTS).is_err(),
            "Esc is not analog"
        );
        assert!(
            merge_actuation(&base, HallLayer::Primary, &[(0x1A, 41)], &ACTUATION_POINTS).is_err(),
            "4.1 mm is past the travel"
        );
        assert!(
            merge_actuation(&base[..67], HallLayer::Primary, &[(0x1A, 20)], &ACTUATION_POINTS).is_err(),
            "base must be complete"
        );
    }

    #[test]
    fn analog_settings_refuse_unknown_points_and_non_analog_keys() {
        let at = |tenths| AnalogSetting::Actuation {
            layer: HallLayer::Primary,
            tenths_mm: Some(tenths),
        };
        assert!(analog_report(&at(0), &ACTUATION_POINTS).is_err());
        assert!(analog_report(&at(41), &ACTUATION_POINTS).is_err());
        assert!(analog_report(&AnalogSetting::ReleaseMode(1), &ACTUATION_POINTS).is_err());
        let pair = |hid_2| RapidTapPair {
            hid_1: 0x04,
            hid_2,
            mode: 0,
            report_both: false,
        };
        assert!(
            analog_report(&AnalogSetting::RapidTapPairs(vec![pair(0x29)]), &ACTUATION_POINTS).is_err(),
            "Esc is not analog"
        );
        assert!(analog_report(&AnalogSetting::RapidTapPairs(vec![pair(0x07)]), &ACTUATION_POINTS).is_ok());
    }

    #[test]
    fn non_wired_models_refuse_spec_commands() {
        let mut keyboard = keyboard_for(product_ids::APEX_PRO_TKL_2024);
        assert!(keyboard.send_analog_setting(&AnalogSetting::RapidTap(true)).is_err());
        assert!(keyboard.write_gen3_profile(0, &[0; PROFILE_LEN]).is_err());
        assert!(keyboard.activate_gen3_profile(0).is_err());
        assert!(keyboard.meta_key(0xF0).is_err());
        assert!(keyboard.write_region(1).is_err());
    }

    /// The text of the refusal of `result`, or a failure if the call was allowed.
    fn refusal<T>(result: Result<T>) -> String {
        match result {
            Ok(_) => panic!("the call was allowed"),
            Err(e) => e.to_string(),
        }
    }

    #[test]
    fn the_2024_pro_tkl_boards_get_mappings_and_macros_and_only_the_0x1642_live_analog() {
        for pid in [
            product_ids::APEX_PRO_TKL_2024,
            product_ids::APEX_PRO_TKL_2024_CYBER,
            product_ids::APEX_PRO_TKL_2024_STEEL,
        ] {
            let keyboard = keyboard_for(pid);
            for layer in [MappingLayer::Base, MappingLayer::Meta, MappingLayer::Second] {
                keyboard.require_mapping("mapping", layer).unwrap();
            }
            keyboard.require_645_byte_commands("query").unwrap();
            let live = keyboard.require_caps("analog", |c| c.can_set_actuation_live, "table");
            if pid == product_ids::APEX_PRO_TKL_2024 {
                live.unwrap();
            } else {
                let live = refusal(live);
                assert!(live.contains("not supported on"), "{pid:#06x}: {live}");
            }
        }
        let wired = keyboard_for(product_ids::APEX_PRO_TKL_2023);
        wired
            .require_caps("analog", |c| c.can_set_actuation_live, "table")
            .unwrap();
    }

    /// The OLED commands pass the gate exactly where the model row has a screen, and the on-board image only on the
    /// confirmed `0x1628` screen. A passing command fails later here only because the test keyboard has no device.
    #[test]
    fn oled_commands_follow_the_screen_row() {
        use super::super::models::{KEYBOARD_MODELS, KeyboardClass};
        let image = [0u8; 640];
        for model in KEYBOARD_MODELS
            .iter()
            .filter(|m| m.class == KeyboardClass::ApexProTkl2023)
        {
            let pid = model.product_id;
            let mut keyboard = keyboard_for(pid);
            let gated = |result: Result<()>| result.is_err_and(|e| e.to_string().contains("not supported on"));
            let has_screen = model.screen.is_some();
            assert_eq!(
                gated(keyboard.send_display_command(Apex2022DisplayCommand::Oled(&image))),
                !has_screen,
                "{pid:#06x}"
            );
            assert_eq!(
                gated(keyboard.send_display_command(Apex2022DisplayCommand::OledReset)),
                !has_screen,
                "{pid:#06x}"
            );
            assert_eq!(
                gated(keyboard.send_display_command(Apex2022DisplayCommand::OnboardImage(&image))),
                pid != product_ids::APEX_PRO_TKL_2023,
                "{pid:#06x}"
            );
        }
    }

    #[test]
    fn the_513_byte_boards_are_refused_every_645_byte_command() {
        for pid in [
            product_ids::APEX_PRO_MINI,
            product_ids::APEX_PRO_MINI_2024,
            product_ids::APEX_9_TKL,
            product_ids::APEX_9_MINI,
        ] {
            let mut keyboard = keyboard_for(pid);
            for layer in [MappingLayer::Base, MappingLayer::Meta, MappingLayer::Second] {
                let text = refusal(keyboard.read_key_mappings(layer));
                assert!(text.contains("not supported on"), "{pid:#06x}: {text}");
                assert!(keyboard.write_key_mappings(layer, &[]).is_err(), "{pid:#06x}");
            }
            assert!(keyboard.read_macro_data().is_err(), "{pid:#06x}");
            assert!(keyboard.device_layout().is_err(), "{pid:#06x}");
            assert!(keyboard.read_gen3_profile(0).is_err(), "{pid:#06x}");
            assert!(keyboard.send_analog_setting(&AnalogSetting::RapidTap(true)).is_err());
            for command in [
                Apex2022DisplayCommand::OledReset,
                Apex2022DisplayCommand::Oled(&[0; 640]),
            ] {
                let text = refusal(keyboard.send_display_command(command));
                assert!(text.contains("not supported on"), "{pid:#06x}: {text}");
            }
        }
    }

    #[test]
    fn actuation_is_refused_before_io_without_live_actuation() {
        use crate::devices::keyboards::model_caps::MODEL_CAPS;
        let pids = MODEL_CAPS
            .iter()
            .filter(|caps| !caps.can_set_actuation_live)
            .map(|caps| caps.product_id)
            .chain([product_ids::APEX_PRO]);
        for pid in pids {
            let mut keyboard = keyboard_for(pid);
            let text = refusal(keyboard.set_actuation_point(20));
            assert!(text.contains("not supported on"), "{pid:#06x}: {text}");
            let text = refusal(keyboard.set_actuation_point_mm(2.0));
            assert!(text.contains("not supported on"), "{pid:#06x}: {text}");
        }
    }

    #[test]
    fn the_direct_mode_release_is_refused_before_io_on_unconfirmed_boards() {
        use crate::devices::keyboards::model_caps::MODEL_CAPS;
        for caps in MODEL_CAPS {
            let mut keyboard = keyboard_for(caps.product_id);
            if caps.product_id == product_ids::APEX_PRO_TKL_2023 {
                keyboard
                    .require_caps("release", |c| c.can_restore_onboard_lighting, "unconfirmed")
                    .unwrap();
            } else {
                let text = refusal(keyboard.send_display_command(Apex2022DisplayCommand::ClearDirect));
                assert!(text.contains("not supported on"), "{:#06x}: {text}", caps.product_id);
            }
        }
        let mut no_row = keyboard_for(product_ids::APEX_PRO_TKL_WIRELESS_2024_DONGLE);
        let text = refusal(no_row.send_display_command(Apex2022DisplayCommand::ClearDirect));
        assert!(text.contains("no capability row"), "{text}");
        assert!(!text.contains("645"), "{text}");
    }

    #[test]
    fn mapping_writes_are_wired_for_the_0x1628_only_while_reads_stay_allowed() {
        for pid in [
            product_ids::APEX_PRO_TKL_2024,
            product_ids::APEX_PRO_TKL_2024_CYBER,
            product_ids::APEX_PRO_TKL_2024_STEEL,
        ] {
            let mut keyboard = keyboard_for(pid);
            for layer in [MappingLayer::Base, MappingLayer::Meta, MappingLayer::Second] {
                keyboard.require_mapping("mapping", layer).unwrap();
                let text = refusal(keyboard.write_key_mappings(layer, &[]));
                assert!(text.contains("only wired for the 0x1628"), "{pid:#06x}: {text}");
            }
            assert!(keyboard.reset_key_mappings(MappingLayer::Base).is_err(), "{pid:#06x}");
        }
    }

    /// Every capability row's frame lights exactly the keys of its `spec_lighting_keys` column (on the 2024 TKLs
    /// followed by `ISO_KEYS`), and its count byte says so (GG 125 spec via OpenGG ffa4ae08).
    #[test]
    fn the_frame_sent_is_the_spec_layout_on_every_capability_row() {
        use crate::devices::keyboards::model_caps::MODEL_CAPS;
        for caps in MODEL_CAPS {
            let keyboard = keyboard_for(caps.product_id);
            let mut expected = caps.spec_lighting_keys.to_vec();
            if keyboard.frame().keys == TKL_2024_DIRECT_KEYS.as_slice() {
                expected.extend(ISO_KEYS);
            }
            assert_eq!(keyboard.direct_keys(), expected, "{:#06x}", caps.product_id);
            let frame = keyboard.frame_for(&keyboard.direct_entries(|_| Color::RED)).unwrap();
            assert_eq!(usize::from(frame[2]), expected.len(), "{:#06x}", caps.product_id);
        }
    }

    #[test]
    fn the_second_mapping_layer_needs_a_second_actuation_layer() {
        let apex_9 = keyboard_for(product_ids::APEX_9_TKL);
        assert!(apex_9.require_mapping("mapping", MappingLayer::Second).is_err());
        let pro_tkl = keyboard_for(product_ids::APEX_PRO_TKL_2024);
        assert!(pro_tkl.require_mapping("mapping", MappingLayer::Second).is_ok());
    }

    #[test]
    fn mini_direct_frame_is_513_bytes_with_the_mini_layout() {
        for pid in [
            product_ids::APEX_PRO_MINI,
            product_ids::APEX_PRO_MINI_2024,
            product_ids::APEX_9_MINI,
        ] {
            let keyboard = keyboard_for(pid);
            assert_eq!(keyboard.direct_packet_length(), 513);
            assert_eq!(keyboard.direct_keys(), MINI_LIGHTING_KEYS);
            let requested = [(0x1A, Color::RED)]; // W
            let frame = keyboard
                .frame_for(&keyboard.direct_entries(|usage| per_key_color(&requested, &[], usage)))
                .unwrap();
            assert_eq!(frame.len(), 513, "{pid:#06x}");
            assert_eq!(&frame[..3], &[0x00, 0x40, 61]);
            let entries = frame[3..3 + MINI_LIGHTING_KEYS.len() * 4].as_chunks::<4>().0;
            for (entry, &usage) in entries.iter().zip(MINI_LIGHTING_KEYS.iter()) {
                let expected = if usage == 0x1A { [255, 0, 0] } else { [0, 0, 0] };
                assert_eq!(entry[0], usage);
                assert_eq!(&entry[1..], &expected, "usage {usage:#04x}");
            }
            assert!(frame[3 + MINI_LIGHTING_KEYS.len() * 4..].iter().all(|&b| b == 0));
        }
    }

    #[test]
    fn every_caps_row_has_a_direct_frame_that_fits_its_feature_report() {
        use crate::devices::keyboards::model_caps::MODEL_CAPS;
        for caps in MODEL_CAPS {
            let keyboard = keyboard_for(caps.product_id);
            assert!(keyboard.uses_new_protocol(), "{:#06x}", caps.product_id);
            assert!(
                keyboard.direct_packet_length() <= caps.feature_report_size,
                "{:#06x}",
                caps.product_id
            );
            assert!(
                3 + keyboard.direct_keys().len() * 4 <= keyboard.direct_packet_length(),
                "{:#06x}",
                caps.product_id
            );
        }
    }

    #[test]
    fn gen3_read_requests_walk_the_blob_in_500_byte_chunks() {
        let requests = gen3_read_requests(4).unwrap();
        assert_eq!(requests.len(), 25);
        assert!(requests.iter().all(|r| r.fs_id == 0x84 && r.size == 500));
        assert_eq!(requests[24].offset, 12_000);
        assert!(gen3_read_requests(5).is_err());
    }

    #[test]
    fn gen3_replies_reassemble_behind_the_header() {
        let replies: Vec<Vec<u8>> = (0..25u8)
            .map(|i| {
                let mut reply = vec![0x00, 0x83, 0x00];
                reply.extend(std::iter::repeat_n(i, 500));
                reply.extend([0xEE; 142]);
                reply
            })
            .collect();
        let (headers, data) = assemble_gen3_replies(&replies).unwrap();
        assert_eq!(data.len(), PROFILE_LEN);
        assert_eq!((data[0], data[499], data[500], data[PROFILE_LEN - 1]), (0, 0, 1, 24));
        assert!(headers.iter().all(|h| h == &[0x00, 0x83, 0x00]));

        let short = vec![vec![0u8; 400]];
        assert!(assemble_gen3_replies(&short).is_err());

        for (at, value) in [(1, 0x84), (2, 0x01)] {
            let mut bad = replies.clone();
            bad[3][at] = value;
            let err = assemble_gen3_replies(&bad).unwrap_err().to_string();
            assert!(err.contains("chunk 3"), "{err}");
            assert_eq!(err.contains("another program"), at == 1, "{err}");
        }
    }

    #[test]
    fn gen3_chunk_reply_predicate() {
        assert!(is_gen3_chunk_reply(&[0x00, 0x83, 0x00, 0x01]));
        assert!(!is_gen3_chunk_reply(&[0x00, 0x40, 0x00, 0x01]));
        assert!(!is_gen3_chunk_reply(&[0x00, 0x83, 0x01]));
        assert!(!is_gen3_chunk_reply(&[0x00, 0x83]));
        assert!(!is_gen3_chunk_reply(&[]));
    }

    #[test]
    fn gen3_chain_replies_must_echo_the_command_with_status_zero() {
        // GG's captured answers; hidapi may or may not put the report ID in front.
        for (command, reply) in [
            (0x02, vec![0x02, 0x00]),
            (0x02, vec![0x00, 0x02, 0x00]),
            (0xB1, vec![0xB1, 0x00, 0x03, 0x01]),
            (0xB2, vec![0x00, 0xB2, 0x00, 0x03, 0x00]),
        ] {
            assert!(
                check_gen3_reply("step", command, Some(reply.clone())).is_ok(),
                "{reply:02x?}"
            );
        }
        for (command, reply) in [
            (0x02, vec![0x02, 0x01]),
            (0x02, vec![0xB1, 0x00]),
            (0xB1, vec![0x00, 0xB1, 0x05]),
            (0xB2, vec![0x00, 0x00]),
            (0xB2, vec![0xB2]),
            (0xB2, vec![]),
        ] {
            assert!(
                check_gen3_reply("step", command, Some(reply.clone())).is_err(),
                "{reply:02x?}"
            );
        }
        assert!(check_gen3_reply("step", 0x02, None).is_err(), "no answer");
    }

    #[test]
    fn echoed_firmware_answer_is_found_with_or_without_the_report_id() {
        let mut reply = vec![0x00, 0x90, 0x00];
        reply.extend(b"1.19.7");
        reply.resize(65, 0);
        let echoed = Some(FirmwareReply::Echoed("1.19.7".to_owned()));
        assert_eq!(parse_firmware_reply(&reply), echoed);
        assert_eq!(parse_firmware_reply(&reply[1..]), echoed);
        assert_eq!(
            parse_firmware_reply(&[0x90, 0x00, b'@', b'1']),
            None,
            "GG's error answer"
        );
        assert_eq!(parse_firmware_reply(&[0x00; 8]), None);
    }

    #[test]
    fn original_pro_tkl_names_only_keys_its_frame_addresses() {
        let tkl = keyboard_for(product_ids::APEX_PRO_TKL);
        let mapping = crate::devices::key_mapping::KeyMappingDatabase::new();
        let mapping = mapping.get_mapping(product_ids::APEX_PRO_TKL).expect("0x1614 mapping");
        for &key in mapping.get_all_keys() {
            let usage = mapping.get_key_address(key).map(|a| a.hid_code);
            assert!(
                usage.is_some_and(|u| tkl.direct_keys().contains(&u)),
                "{key:?} = {usage:#04x?}"
            );
        }
    }

    #[test]
    fn bare_gen1_firmware_answer_is_parsed() {
        // The Apex Pro TKL 0x1614's answer on Linux, 2026-12-02 (no report-ID byte, no 90 echo).
        let mut reply = b"4.8.1".to_vec();
        reply.resize(64, 0);
        let bare = Some(FirmwareReply::Bare("4.8.1".to_owned()));
        assert_eq!(parse_firmware_reply(&reply), bare);
        reply.insert(0, 0x00);
        assert_eq!(parse_firmware_reply(&reply), bare, "with the report-ID byte");
    }

    #[test]
    fn keys_without_analog_switches_have_no_profile_slot() {
        assert_eq!(profile_slot(0x29), None); // Esc
        assert_eq!(profile_slot(0x3A), None); // F1
        assert_eq!(profile_slot(0x4F), None); // Right arrow
    }

    #[test]
    fn original_apex_pro_uses_openrgb_gen1_frame() {
        let keyboard = keyboard_for(product_ids::APEX_PRO);
        assert_eq!(keyboard.direct_packet_id(), Some(CommandCode::ApexGen1Direct));
        let frame = keyboard.frame_for(&keyboard.direct_entries(|_| Color::RED)).unwrap();
        assert_eq!(frame.len(), APEX_2023_PACKET_LENGTH);
        assert_eq!(&frame[..7], &[0x00, 0x3A, 112, 0x04, 0xFF, 0x00, 0x00]);
    }

    #[test]
    fn controller_brightness_overrides_cached_direct_brightness_without_compounding() {
        let mut keyboard = keyboard_for(product_ids::APEX_PRO_TKL_2023);
        keyboard.brightness = 20;
        let mut controller = crate::rgb::RgbController::new(0);
        controller.set_effect(crate::rgb::Effect::Static {
            color: Color::new(200, 100, 40),
        });
        for (brightness, expected) in [(0.5, [100, 50, 20]), (0.0, [0, 0, 0]), (1.0, [200, 100, 40])] {
            controller.set_brightness(brightness);
            let entries = controller.compute_key_colors(keyboard.direct_keys());
            let first = keyboard
                .frame_for_brightness(&entries, controller.brightness())
                .unwrap();
            let second = keyboard
                .frame_for_brightness(&entries, controller.brightness())
                .unwrap();
            assert_eq!(&first[4..7], &expected);
            assert_eq!(first, second);
            assert_eq!(keyboard.brightness, 20, "streaming must not change the saved CLI level");
        }
    }

    #[test]
    fn brightness_scales_the_frame_without_compounding() {
        let mut keyboard = keyboard_for(product_ids::APEX_PRO_TKL_2023);
        let entries = keyboard.direct_entries(|_| Color::new(200, 100, 50));

        keyboard.brightness = 50;
        let first = keyboard.frame_for(&entries).unwrap();
        let second = keyboard.frame_for(&entries).unwrap();

        assert_eq!(&first[3..7], &[0x04, 100, 50, 25]);
        assert_eq!(first, second, "scaling must not feed back into the entries");
        assert_eq!(entries[0], (0x04, Color::new(200, 100, 50)));

        keyboard.brightness = 100;
        assert_eq!(&keyboard.frame_for(&entries).unwrap()[3..7], &[0x04, 200, 100, 50]);

        keyboard.brightness = 0;
        assert_eq!(&keyboard.frame_for(&entries).unwrap()[3..7], &[0x04, 0, 0, 0]);
    }

    #[test]
    fn wired_2024_tkls_use_the_645_byte_frame_with_the_spec_layout() {
        for pid in [
            product_ids::APEX_PRO_TKL_2024,
            product_ids::APEX_PRO_TKL_2024_CYBER,
            product_ids::APEX_PRO_TKL_2024_STEEL,
        ] {
            let keyboard = keyboard_for(pid);
            assert_eq!(keyboard.direct_keys()[..85], TKL_2024_LIGHTING_KEYS, "{pid:#06x}");
            assert_eq!(keyboard.direct_keys()[85..], ISO_KEYS, "{pid:#06x}");
            let frame = keyboard.frame_for(&keyboard.direct_entries(|_| Color::RED)).unwrap();
            assert_eq!(frame.len(), 645, "{pid:#06x}");
            assert_eq!(&frame[..7], &[0x00, 0x40, 87, 0x29, 0xFF, 0x00, 0x00], "{pid:#06x}");
            assert!(frame[3 + 87 * 4..].iter().all(|&b| b == 0));
        }
    }

    #[test]
    fn apex_9_tkl_uses_the_0x40_frame_in_513_bytes_with_the_wired_2023_keys() {
        let keyboard = keyboard_for(product_ids::APEX_9_TKL);
        assert_eq!(keyboard.direct_packet_id(), Some(CommandCode::Apex2023Direct));
        assert_eq!(keyboard.direct_keys(), WIRED_2023_KEYS);

        let frame = keyboard.frame_for(&keyboard.direct_entries(|_| Color::RED)).unwrap();
        assert_eq!(frame.len(), 513);
        assert_eq!(&frame[..7], &[0x00, 0x40, 0x54, 0x04, 0xFF, 0x00, 0x00]);
        assert!(frame[3 + 84 * 4..].iter().all(|&b| b == 0));
    }

    #[test]
    fn wireless_boards_send_0x61_through_the_receiver_and_0x21_over_the_cable() {
        for (pid, packet, keys) in [
            (product_ids::APEX_PRO_TKL_2023_WIRELESS_2, 0x61, WIRED_2023_KEYS),
            (product_ids::APEX_PRO_TKL_2023_WIRELESS, 0x21, WIRED_2023_KEYS),
            (
                product_ids::APEX_PRO_TKL_WIRELESS_2024_DONGLE,
                0x61,
                &TKL_2024_LIGHTING_KEYS[..],
            ),
            (
                product_ids::APEX_PRO_TKL_WIRELESS_2024,
                0x21,
                &TKL_2024_LIGHTING_KEYS[..],
            ),
            (
                product_ids::APEX_PRO_MINI_WIRELESS_DONGLE,
                0x61,
                &MINI_LIGHTING_KEYS[..],
            ),
            (product_ids::APEX_PRO_MINI_WIRELESS, 0x21, &MINI_LIGHTING_KEYS[..]),
        ] {
            let keyboard = keyboard_for(pid);
            assert_eq!(keyboard.direct_keys(), keys, "{pid:#06x}");
            let frame = keyboard.frame_for(&keyboard.direct_entries(|_| Color::RED)).unwrap();
            assert_eq!(frame.len(), 642, "{pid:#06x}");
            assert_eq!(usize::from(frame[2]), keys.len(), "{pid:#06x}");
            assert_eq!(&frame[..2], &[0x00, packet], "{pid:#06x}");
            assert_eq!(&frame[3..7], &[keys[0], 0xFF, 0x00, 0x00], "{pid:#06x}");
            assert!(frame[3 + keys.len() * 4..].iter().all(|&b| b == 0), "{pid:#06x}");
        }
    }

    #[test]
    fn gen1_models_use_the_0x3a_frame() {
        for pid in [
            product_ids::APEX_5,
            product_ids::APEX_5_2024,
            product_ids::APEX_7_TKL,
            product_ids::APEX_PRO_TKL,
            product_ids::APEX_PRO_2024,
            product_ids::APEX_7,
            product_ids::APEX_7_2024,
        ] {
            let keyboard = keyboard_for(pid);
            assert_eq!(
                keyboard.direct_packet_id(),
                Some(CommandCode::ApexGen1Direct),
                "{pid:#06x}"
            );
            let frame = keyboard.frame_for(&keyboard.direct_entries(|_| Color::RED)).unwrap();
            assert_eq!(frame.len(), APEX_2023_PACKET_LENGTH, "{pid:#06x}");
            assert_eq!(&frame[..7], &[0x00, 0x3A, 112, 0x04, 0xFF, 0x00, 0x00], "{pid:#06x}");
        }
    }

    /// Pins, for every keyboard PID, the class it is built as, its registry name and type, and the direct frame
    /// it sends: `(packet id, report length, key count)`, or `None` without a direct frame. No frame is preceded by
    /// an init report and none depends on a firmware poll.
    #[test]
    fn every_keyboard_pid_keeps_its_class_name_and_direct_frame() {
        use crate::devices::discovery::{KeyboardClass as K, keyboard_class};
        use crate::devices::{device_name_from_product_id, device_type_from_product_id};
        use CommandCode::{
            Apex2023Direct as D40, Apex2023DirectWireless as D61, ApexGen1Direct as D3A, RgbControl as D21,
        };

        type Frame = Option<(CommandCode, usize, usize)>;
        const GEN1: Frame = Some((D3A, 643, 112));
        const GEN3: Frame = Some((D40, 645, 87));
        const APEX_9: Frame = Some((D40, 513, 84));
        const WIRED_2023: Frame = Some((D40, 645, 84));
        const MINI: Frame = Some((D40, 513, 61));
        let rows: &[(u16, K, &str, Frame)] = &[
            (0x1202, K::ApexLegacy, "Apex", None),
            (0x1204, K::ApexLegacy, "Apex (Guild Wars 2)", None),
            (0x1206, K::ApexLegacy, "Apex 350", None),
            (0x1208, K::ApexLegacy, "Apex 300", None),
            (0x120A, K::ApexLegacy, "HP Omen Apex 350", None),
            (0x1610, K::ApexProTkl2023, "Apex Pro", GEN1),
            (0x1612, K::Apex7, "Apex 7", GEN1),
            (0x1614, K::ApexProTkl2023, "Apex Pro TKL", GEN1),
            (0x1616, K::Apex3, "Apex 150", None),
            (0x1618, K::ApexProTkl2023, "Apex 7 TKL", GEN1),
            (0x161A, K::Apex3, "Apex 3", None),
            (0x161C, K::ApexProTkl2023, "Apex 5", GEN1),
            (0x161E, K::ApexProTkl2023, "Apex Pro Mini", MINI),
            (0x1620, K::ApexProTkl2023, "Apex 9 Mini", MINI),
            (0x1622, K::Apex3Tkl, "Apex 3 TKL", None),
            (
                0x1624,
                K::ApexProTkl2023,
                "Apex Pro Mini Wireless (Dongle)",
                Some((D61, 642, 61)),
            ),
            (
                0x1626,
                K::ApexProTkl2023,
                "Apex Pro Mini Wireless",
                Some((D21, 642, 61)),
            ),
            (0x1628, K::ApexProTkl2023, "Apex Pro TKL (2023)", WIRED_2023),
            (
                0x1630,
                K::ApexProTkl2023,
                "Apex Pro TKL (2023) Wireless",
                Some((D61, 642, 84)),
            ),
            (
                0x1632,
                K::ApexProTkl2023,
                "Apex Pro TKL (2023) Wireless",
                Some((D21, 642, 84)),
            ),
            (0x1634, K::ApexProTkl2023, "Apex 9 TKL", APEX_9),
            (0x1640, K::ApexProTkl2023, "Apex Pro (2024)", GEN1),
            (0x1642, K::ApexProTkl2023, "Apex Pro TKL (2024)", GEN3),
            (
                0x1644,
                K::ApexProTkl2023,
                "Apex Pro TKL Wireless (2024) (Dongle)",
                Some((D61, 642, 85)),
            ),
            (
                0x1646,
                K::ApexProTkl2023,
                "Apex Pro TKL Wireless (2024)",
                Some((D21, 642, 85)),
            ),
            (0x1648, K::ApexProTkl2023, "Apex Pro Mini (2024)", MINI),
            (0x1650, K::ApexProTkl2023, "Apex 5 (2024)", GEN1),
            (0x1652, K::ApexProTkl2023, "Apex 7 (2024)", GEN1),
            (0x1660, K::ApexProTkl2023, "Apex Pro TKL (2024) Cyber", GEN3),
            (0x1662, K::ApexProTkl2023, "Apex Pro TKL (2024) Steel", GEN3),
            (0x0616, K::ApexM750, "Apex M750", None),
        ];
        for &(pid, class, name, expected) in rows {
            assert_eq!(keyboard_class(pid), class, "{pid:#06x} class");
            assert_eq!(device_name_from_product_id(pid), name, "{pid:#06x} name");
            assert_eq!(
                device_type_from_product_id(pid),
                DeviceType::Keyboard,
                "{pid:#06x} type"
            );
            let keyboard = keyboard_for(pid);
            let frame = keyboard
                .direct_packet_id()
                .map(|id| (id, keyboard.direct_packet_length(), keyboard.direct_keys().len()));
            assert_eq!(frame, expected, "{pid:#06x} frame");
        }
    }
    #[test]
    fn key_table_covers_every_led_including_the_logo() {
        assert_eq!(TKL_KEYS.len(), 112);
        assert_eq!(*TKL_KEYS.last().unwrap(), 0xFB, "logo LED must be addressed");
        // The direct packet is a 3-byte header plus 4 bytes per key.
        assert!(3 + TKL_KEYS.len() * 4 <= APEX_2023_PACKET_LENGTH);
    }
}
