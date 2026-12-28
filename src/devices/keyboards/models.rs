//! Keyboard models: one row per keyboard product ID. A row decides the class discovery builds, the
//! registry name, the `[EXPERIMENTAL]` direct lighting frame, and the behaviour properties
//! (`can_open_through_raw_hidraw`, control interfaces, zone count, zone and layout flags). Headsets and
//! mice keep their own tables (`headsets::nova7`, `mice::modern`, `mice::rival600`).

use super::apex_m750::CONTROL_INTERFACE as APEX_M750_CONTROL_INTERFACE;
use super::apex_pro_tkl_2023::{
    APEX_9_FRAME, GEN1_FRAME, GEN3_FRAME, MINI_FRAME, MINI_WIRELESS_CABLE_FRAME, MINI_WIRELESS_RECEIVER_FRAME,
    WIRED_2023_FRAME, WIRELESS_2023_CABLE_FRAME, WIRELESS_2023_RECEIVER_FRAME, WIRELESS_2024_CABLE_FRAME,
    WIRELESS_2024_RECEIVER_FRAME,
};
use crate::devices::hid_reports::{Apex3Brightness, CommandCode};
use crate::devices::product_ids::*;

/// The keyboard class a product ID is built as by
/// [`DeviceManager::open_keyboard`](crate::devices::DeviceManager::open_keyboard).
///
/// The class is what answers the on-board profile protocol: [`Keyboard::onboard_codec`](super::Keyboard)
/// is a property of the class discovery built, so a keyboard only reads a profile off the board when its
/// product ID is built as the class that speaks the protocol. `Apex7` is the on-board class, and it is
/// built for the board the frames are known from and for nothing else - the `0x1614` / `0x1616` /
/// `0x1618` platform siblings keep lighting only and answer no codec, because nobody has read an answer
/// from them. `0x1614` and `0x1618` are built as `ApexProTkl2023` for their direct lighting frame, which
/// answers no codec either, and the Apex 150 `0x1616` as `Apex3` (GG 125 spec via OpenGG ffa4ae08,
/// `[EXPERIMENTAL]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardClass {
    ApexLegacy,
    Apex3,
    Apex3Tkl,
    ApexProTkl2023,
    Apex7,
    ApexM750,
    Generic,
}

/// [EXPERIMENTAL] A direct-mode lighting frame: packet id, report length including the report-ID byte, and key
/// table. No model sends an init report before it (GG 125 spec via OpenGG ffa4ae08, 2026-12-09). The frames
/// confirmed on hardware are listed in `.claude/rules/experimental-protocol.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirectFrame {
    pub packet_id: CommandCode,
    pub length: usize,
    pub keys: &'static [u8],
}

/// `[EXPERIMENTAL]` How a keyboard's OLED takes a 640-byte picture and hands the screen back to its firmware.
/// From the OpenGG fork (commit d31ce99d, ported 2026-12-11) and, for `DirectWrite`, GG's device spec; what was
/// tested is on each variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenFamily {
    /// `00 61 <640>` feature report (643 bytes) for a picture, `00 69` output report (65 bytes) to release the
    /// screen. Shown on the Apex Pro (2024) `0x1640` in OpenGG (fw 4.16.8, Windows, `61` 2026-11-15, `69`
    /// 2026-12-08); not yet sent from `ssgg`, untested on every other board.
    GameSense,
    /// `00 1F 81 <640>` feature report (645 bytes) for a picture, `00 1F 82` output report (65 bytes) to release
    /// the screen, from GG's device spec. Confirmed on the Apex Pro TKL 2023 `0x1628` (fw 1.19.7, Windows,
    /// 2026-11-10); untested on the 2024 boards.
    DirectWrite,
    /// `00 <0A | mask> <640>` feature report (642 bytes) for a picture, `00 <0B | mask>` feature report (642 bytes)
    /// to release the screen; the mask is `0x40` through the 2.4 GHz receiver and `0x00` over the cable. From
    /// OpenGG, untested.
    Wireless { through_receiver: bool },
}

/// `[EXPERIMENTAL]` The byte layout of the 128x40 picture a screen takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OledImage {
    /// Row-major, 16 bytes per row, MSB left: confirmed on the Apex Pro TKL 2023 `0x1628` (2026-11-10).
    RowMajor,
    /// One byte per 8-pixel column strip, LSB at the top (GG's `convert-to-column-packed-byte-format` for the 2024
    /// boards); `ssgg` packs the row-major picture with [`column_packed`](super::oled::column_packed).
    ColumnPacked,
}

/// `[EXPERIMENTAL]` A keyboard's OLED: the frames it takes and the layout of their picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Screen {
    pub family: ScreenFamily,
    pub layout: OledImage,
}

impl Screen {
    /// `ssgg oled` sends frames that were replayed on hardware: only the row-major direct-write screen of the Apex
    /// Pro TKL 2023 `0x1628` (Windows, fw 1.19.7, 2026-11-10). Every other screen is `[EXPERIMENTAL]`.
    #[must_use]
    pub fn is_confirmed(self) -> bool {
        self.family == ScreenFamily::DirectWrite && self.layout == OledImage::RowMajor
    }

    /// `ssgg oled show --onboard` can store the picture in the keyboard (`00 38 83 00 <640>`). Confirmed on the
    /// Apex Pro TKL 2023 `0x1628` (Windows, fw 1.19.7, 2026-11-10); the frame is not known for any other screen.
    #[must_use]
    pub fn can_store_image_onboard(self) -> bool {
        self.is_confirmed()
    }
}

/// How the legacy on-board transfer (`88`/`85`/`83`/`03 00`/`05`/`EB`/`89`, see
/// [`legacy_transfer`](super::legacy_transfer)) runs on one keyboard: the values that differ between the boards that
/// speak it. Every other value (file id `0x0201 + slot`, 1024-byte pulls drained by two 512-byte reads, a 40,960-byte
/// region written as 40 windows of two 512-byte writes and a push, 5 ms between frames) is shared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnboardGeometry {
    /// 1024-byte pulls a slot read takes: 12 on the Apex 7 (its payload, capture), 40 on the Apex Pro (2024) (the
    /// whole region, as OpenGG 73a99390 reads it).
    pub read_pulls: usize,
    /// The schema word the 2-byte probe in front of a read must answer (`0x000B` on the Apex 7, capture); `None` skips
    /// the probe and reads the region as it is (Apex Pro (2024), OpenGG).
    pub probe_schema: Option<u16>,
    /// 50 ms polls a write waits for the `88 01` answer to the file open: 40 on the Apex 7 (its capture answers in
    /// 305 ms), 100 (5000 ms) on the Apex Pro (2024) (OpenGG).
    pub open_ack_polls: u32,
    /// After the `EB` commit, wait up to 5000 ms for any input report and then this many milliseconds; `None` sends
    /// the next frame straight away (Apex 7, confirmed 2026-10-20). 250 ms on the Apex Pro (2024) (OpenGG).
    pub commit_settle_ms: Option<u64>,
    /// The only firmware (`90 00` answer) on which `ssgg onboard slot-edit` and `slot-restore` run; `None` where they
    /// do not run. `4.16.8` on the Apex Pro (2024), the firmware OpenGG tested and disassembled.
    pub slot_edit_firmware: Option<&'static str>,
}

/// The Apex 7 `0x1612` transfer, confirmed on hardware (Linux, 2026-10-20).
pub const APEX_7_ONBOARD: OnboardGeometry = OnboardGeometry {
    read_pulls: super::apex_7_profile::PULLS_PER_FILE,
    probe_schema: Some(super::apex_7_profile::SCHEMA_B),
    open_ack_polls: 40,
    commit_settle_ms: None,
    slot_edit_firmware: None,
};

/// `[EXPERIMENTAL]` The Apex Pro (2024) `0x1640` transfer, from OpenGG 73a99390 (fw 4.16.8, Windows); not yet sent
/// from `ssgg`.
pub const APEX_PRO_2024_ONBOARD: OnboardGeometry = OnboardGeometry {
    read_pulls: 40,
    probe_schema: None,
    open_ack_polls: 100,
    commit_settle_ms: Some(250),
    slot_edit_firmware: Some("4.16.8"),
};

/// One keyboard product ID.
#[derive(Debug, Clone, Copy)]
pub struct KeyboardModel {
    pub product_id: u16,
    pub name: &'static str,
    /// The driver class discovery builds for this keyboard; it decides which protocol answers (see
    /// [`KeyboardClass`]).
    pub class: KeyboardClass,
    /// Discovery can open this keyboard through raw hidraw feature reports when hidapi fails to open it. Set on the
    /// Apex Pro TKL (2023) Wireless (`0x1630`, `0x1632`), Apex Pro TKL Wireless (2024) and Apex Pro Mini Wireless
    /// (`0x1624`, `0x1626`, from OpenGG ffa4ae08) rows, where hidapi may fail; `[EXPERIMENTAL]`.
    pub can_open_through_raw_hidraw: bool,
    /// The direct-mode lighting frame that `ssgg rgb` streams to this keyboard, or `None` where it uses the older
    /// zone commands. `[EXPERIMENTAL]` except where `.claude/rules/experimental-protocol.md` records a hardware test.
    pub direct: Option<DirectFrame>,
    /// The only USB interface that takes this keyboard's lighting commands; discovery ignores every other
    /// interface. `None` on most boards, which discovery ranks by usage page. Apex M750: 2 (community fork,
    /// `[EXPERIMENTAL]`).
    pub only_control_interface: Option<i32>,
    /// The interface discovery picks when the keyboard shows no vendor-defined usage page: 1 on most boards, 3 on
    /// the Apex Pro TKL 2023 Wireless (`0x1630`, `0x1632`). Both values come from the older per-model table;
    /// `[EXPERIMENTAL]`.
    pub fallback_control_interface: i32,
    /// The keyboard takes the colours of all its zones in one command (zone selector `0xFF`). `false` on the Apex
    /// Pro TKL 2023 Wireless (`0x1630`, `0x1632`), which needs one command per zone, zones counted from 1 (code
    /// comment from an earlier contributor). `[EXPERIMENTAL]` on every board: no hardware test of either form since
    /// the legacy output path was fixed (2026-10-25).
    pub can_set_all_zones_at_once: bool,
    /// How many lighting zones the zone commands and the daemon address: 10 on the
    /// Apex 3, 8 on the Apex 3 TKL (OpenRGB), 9 on the Apex Pro TKL 2023 wired and wireless, 1 elsewhere, where the
    /// count is not captured. `[EXPERIMENTAL]`, from the older per-model table.
    pub zone_count: usize,
    /// The per-key key table holds only US keys and `ssgg` does not send the layout query (`F2`, a 645-byte
    /// command) to these boards, so `ssgg` warns when it opens the keyboard that ISO, UK and JP keys may stay dark (a
    /// key-table fact, not a capability). Set on the Mini boards, wired and wireless, from GG's specs, `[EXPERIMENTAL]`.
    /// Where it is `false`, the layout can be queried or is not checked; a non-US layout is confirmed only on the
    /// Apex Pro (2024) `0x1640` ISO-DE (Linux, 2026-11-02).
    pub us_key_table_without_layout_query: bool,
    /// The OLED that `ssgg oled` draws on, or `None` where the keyboard has none or its frames are unknown. Source
    /// and test status are on [`ScreenFamily`]; only the Apex Pro TKL 2023 `0x1628` screen is confirmed.
    pub screen: Option<Screen>,
    /// The opcode of the brightness report the `Apex3` class sends (a frame fact, read by that class only):
    /// `0x0A` from GG's `apex_3` spec (2026-10-25), `0x05` on the Apex 150 `0x1616` from GG's 125 spec via OpenGG
    /// ffa4ae08 (2026-12-09), where `0A` sets one LED. `[EXPERIMENTAL]`, untested.
    pub apex_3_brightness: Apex3Brightness,
    /// The legacy on-board transfer this keyboard speaks, or `None` where `ssgg` sends none. Source on each value.
    pub onboard: Option<OnboardGeometry>,
    /// ssgg may rewrite a non-running on-board profile slot to change bindings, actuation and Rapid Trigger
    /// (`ssgg onboard slot-edit`). `[EXPERIMENTAL]`: the same edit was confirmed in OpenGG on the Apex Pro (2024)
    /// `0x1640` (fw 4.16.8, Windows, 2026-12-05..08), not replayed from ssgg. `false` everywhere else.
    pub can_edit_profile_slot: bool,
}

const fn model(
    product_id: u16,
    name: &'static str,
    class: KeyboardClass,
    can_open_through_raw_hidraw: bool,
    direct: Option<DirectFrame>,
) -> KeyboardModel {
    KeyboardModel {
        product_id,
        name,
        class,
        can_open_through_raw_hidraw,
        direct,
        only_control_interface: None,
        fallback_control_interface: 1,
        can_set_all_zones_at_once: true,
        us_key_table_without_layout_query: false,
        zone_count: 1,
        screen: None,
        apex_3_brightness: Apex3Brightness::Opcode0A,
        onboard: None,
        can_edit_profile_slot: false,
    }
}

impl KeyboardModel {
    const fn only_control_interface(mut self, interface: i32) -> Self {
        self.only_control_interface = Some(interface);
        self
    }

    const fn fallback_control_interface(mut self, interface: i32) -> Self {
        self.fallback_control_interface = interface;
        self
    }

    const fn zones_one_by_one(mut self) -> Self {
        self.can_set_all_zones_at_once = false;
        self
    }

    const fn zones(mut self, count: usize) -> Self {
        self.zone_count = count;
        self
    }

    const fn us_key_table_without_layout_query(mut self) -> Self {
        self.us_key_table_without_layout_query = true;
        self
    }

    const fn screen(mut self, family: ScreenFamily, layout: OledImage) -> Self {
        self.screen = Some(Screen { family, layout });
        self
    }

    const fn apex_3_brightness(mut self, brightness: Apex3Brightness) -> Self {
        self.apex_3_brightness = brightness;
        self
    }

    const fn onboard(mut self, geometry: OnboardGeometry) -> Self {
        self.onboard = Some(geometry);
        self
    }

    const fn edit_profile_slot(mut self) -> Self {
        self.can_edit_profile_slot = true;
        self
    }
}

const GEN1: Option<DirectFrame> = Some(GEN1_FRAME);
const GEN3: Option<DirectFrame> = Some(GEN3_FRAME);
const WIRED_2023: Option<DirectFrame> = Some(WIRED_2023_FRAME);
const MINI: Option<DirectFrame> = Some(MINI_FRAME);
const APEX_9: Option<DirectFrame> = Some(APEX_9_FRAME);

use KeyboardClass as C;
use OledImage::{ColumnPacked, RowMajor};
use ScreenFamily::{DirectWrite, GameSense};
const RECEIVER: ScreenFamily = ScreenFamily::Wireless { through_receiver: true };
const CABLE: ScreenFamily = ScreenFamily::Wireless {
    through_receiver: false,
};

/// Every keyboard product ID ssgg knows. A PID missing here is not a keyboard to discovery.
pub const KEYBOARD_MODELS: &[KeyboardModel] = &[
    model(APEX, "Apex", C::ApexLegacy, false, None).zones(5),
    model(APEX_GUILD_WARS_2, "Apex (Guild Wars 2)", C::ApexLegacy, false, None).zones(5),
    model(APEX_350, "Apex 350", C::ApexLegacy, false, None).zones(5),
    model(APEX_300, "Apex 300", C::ApexLegacy, false, None).zones(5),
    model(APEX_350_HP_OMEN, "HP Omen Apex 350", C::ApexLegacy, false, None).zones(5),
    model(APEX_PRO, "Apex Pro", C::ApexProTkl2023, false, GEN1).screen(GameSense, RowMajor),
    model(APEX_7, "Apex 7", C::Apex7, false, GEN1)
        .screen(GameSense, RowMajor)
        .onboard(APEX_7_ONBOARD),
    model(APEX_PRO_TKL, "Apex Pro TKL", C::ApexProTkl2023, false, GEN1).screen(GameSense, RowMajor),
    model(APEX_150, "Apex 150", C::Apex3, false, None)
        .zones(10)
        .apex_3_brightness(Apex3Brightness::Opcode05),
    model(APEX_7_TKL, "Apex 7 TKL", C::ApexProTkl2023, false, GEN1).screen(GameSense, RowMajor),
    model(APEX_3, "Apex 3", C::Apex3, false, None).zones(10),
    model(APEX_5, "Apex 5", C::ApexProTkl2023, false, GEN1).screen(GameSense, RowMajor),
    model(APEX_PRO_MINI, "Apex Pro Mini", C::ApexProTkl2023, false, MINI).us_key_table_without_layout_query(),
    model(APEX_9_MINI, "Apex 9 Mini", C::ApexProTkl2023, false, MINI).us_key_table_without_layout_query(),
    model(APEX_3_TKL, "Apex 3 TKL", C::Apex3Tkl, false, None).zones(8),
    model(
        APEX_PRO_MINI_WIRELESS_DONGLE,
        "Apex Pro Mini Wireless (Dongle)",
        C::ApexProTkl2023,
        true,
        Some(MINI_WIRELESS_RECEIVER_FRAME),
    )
    .us_key_table_without_layout_query(),
    model(
        APEX_PRO_MINI_WIRELESS,
        "Apex Pro Mini Wireless",
        C::ApexProTkl2023,
        true,
        Some(MINI_WIRELESS_CABLE_FRAME),
    )
    .us_key_table_without_layout_query(),
    model(
        APEX_PRO_TKL_2023,
        "Apex Pro TKL (2023)",
        C::ApexProTkl2023,
        false,
        WIRED_2023,
    )
    .zones(9)
    .screen(DirectWrite, RowMajor),
    model(
        APEX_PRO_TKL_2023_WIRELESS_2,
        "Apex Pro TKL (2023) Wireless",
        C::ApexProTkl2023,
        true,
        Some(WIRELESS_2023_RECEIVER_FRAME),
    )
    .fallback_control_interface(3)
    .zones_one_by_one()
    .zones(9)
    .screen(RECEIVER, RowMajor),
    model(
        APEX_PRO_TKL_2023_WIRELESS,
        "Apex Pro TKL (2023) Wireless",
        C::ApexProTkl2023,
        true,
        Some(WIRELESS_2023_CABLE_FRAME),
    )
    .fallback_control_interface(3)
    .zones_one_by_one()
    .zones(9)
    .screen(CABLE, RowMajor),
    model(APEX_9_TKL, "Apex 9 TKL", C::ApexProTkl2023, false, APEX_9),
    model(APEX_PRO_2024, "Apex Pro (2024)", C::ApexProTkl2023, false, GEN1)
        .screen(GameSense, ColumnPacked)
        .onboard(APEX_PRO_2024_ONBOARD)
        .edit_profile_slot(),
    model(APEX_PRO_TKL_2024, "Apex Pro TKL (2024)", C::ApexProTkl2023, false, GEN3).screen(DirectWrite, ColumnPacked),
    model(
        APEX_PRO_TKL_WIRELESS_2024_DONGLE,
        "Apex Pro TKL Wireless (2024) (Dongle)",
        C::ApexProTkl2023,
        true,
        Some(WIRELESS_2024_RECEIVER_FRAME),
    )
    .screen(RECEIVER, ColumnPacked),
    model(
        APEX_PRO_TKL_WIRELESS_2024,
        "Apex Pro TKL Wireless (2024)",
        C::ApexProTkl2023,
        true,
        Some(WIRELESS_2024_CABLE_FRAME),
    )
    .screen(CABLE, ColumnPacked),
    model(
        APEX_PRO_MINI_2024,
        "Apex Pro Mini (2024)",
        C::ApexProTkl2023,
        false,
        MINI,
    )
    .us_key_table_without_layout_query(),
    model(
        APEX_PRO_TKL_2024_CYBER,
        "Apex Pro TKL (2024) Cyber",
        C::ApexProTkl2023,
        false,
        GEN3,
    )
    .screen(DirectWrite, ColumnPacked),
    model(
        APEX_PRO_TKL_2024_STEEL,
        "Apex Pro TKL (2024) Steel",
        C::ApexProTkl2023,
        false,
        GEN3,
    )
    .screen(DirectWrite, ColumnPacked),
    model(APEX_5_2024, "Apex 5 (2024)", C::ApexProTkl2023, false, GEN1).screen(GameSense, ColumnPacked),
    model(APEX_7_2024, "Apex 7 (2024)", C::ApexProTkl2023, false, GEN1).screen(GameSense, ColumnPacked),
    model(APEX_M750, "Apex M750", C::ApexM750, false, None).only_control_interface(APEX_M750_CONTROL_INTERFACE),
];

#[must_use]
pub fn keyboard_model(product_id: u16) -> Option<&'static KeyboardModel> {
    KEYBOARD_MODELS.iter().find(|m| m.product_id == product_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Which rows set each property today; a new row that needs one adds it to its builder call and to this list.
    #[test]
    fn the_interface_zone_and_layout_properties_are_set_on_the_expected_rows() {
        let wireless_2023 = [APEX_PRO_TKL_2023_WIRELESS, APEX_PRO_TKL_2023_WIRELESS_2];
        let minis = [
            APEX_PRO_MINI,
            APEX_PRO_MINI_2024,
            APEX_9_MINI,
            APEX_PRO_MINI_WIRELESS_DONGLE,
            APEX_PRO_MINI_WIRELESS,
        ];
        for m in KEYBOARD_MODELS {
            let pid = m.product_id;
            assert_eq!(m.only_control_interface, (pid == APEX_M750).then_some(2), "{pid:#06x}");
            let fallback = if wireless_2023.contains(&pid) { 3 } else { 1 };
            assert_eq!(m.fallback_control_interface, fallback, "{pid:#06x}");
            assert_eq!(m.can_set_all_zones_at_once, !wireless_2023.contains(&pid), "{pid:#06x}");
            assert_eq!(m.us_key_table_without_layout_query, minis.contains(&pid), "{pid:#06x}");
            let zones = match pid {
                APEX | APEX_GUILD_WARS_2 | APEX_350 | APEX_300 | APEX_350_HP_OMEN => 5,
                APEX_3 | APEX_150 => 10,
                APEX_3_TKL => 8,
                APEX_PRO_TKL_2023 | APEX_PRO_TKL_2023_WIRELESS | APEX_PRO_TKL_2023_WIRELESS_2 => 9,
                _ => 1,
            };
            assert_eq!(m.zone_count, zones, "{pid:#06x}");
            let brightness = if pid == APEX_150 {
                Apex3Brightness::Opcode05
            } else {
                Apex3Brightness::Opcode0A
            };
            assert_eq!(m.apex_3_brightness, brightness, "{pid:#06x}");
        }
    }

    /// The Apex 3 and legacy Apex drivers size their colour frames with their own constants; they must match the table.
    #[test]
    fn the_apex_3_driver_zone_constants_match_the_table() {
        use super::super::apex::{Apex3, Apex3Tkl, ApexLegacy};
        assert_eq!(keyboard_model(APEX).map(|m| m.zone_count), Some(ApexLegacy::ZONE_COUNT));
        assert_eq!(keyboard_model(APEX_3).map(|m| m.zone_count), Some(Apex3::ZONE_COUNT));
        assert_eq!(keyboard_model(APEX_150).map(|m| m.zone_count), Some(Apex3::ZONE_COUNT));
        assert_eq!(
            keyboard_model(APEX_3_TKL).map(|m| m.zone_count),
            Some(Apex3Tkl::ZONE_COUNT)
        );
    }

    /// Which screen each row has (OpenGG fork d31ce99d, 2026-12-11; `0x1628` from GG's spec). A new screen row adds
    /// itself here.
    #[test]
    fn the_screen_family_and_layout_of_every_row() {
        let receiver = ScreenFamily::Wireless { through_receiver: true };
        let cable = ScreenFamily::Wireless {
            through_receiver: false,
        };
        for m in KEYBOARD_MODELS {
            let pid = m.product_id;
            let expected = match pid {
                APEX_PRO_2024 | APEX_5_2024 | APEX_7_2024 => Some((ScreenFamily::GameSense, OledImage::ColumnPacked)),
                APEX_PRO | APEX_7 | APEX_PRO_TKL | APEX_7_TKL | APEX_5 => {
                    Some((ScreenFamily::GameSense, OledImage::RowMajor))
                }
                APEX_PRO_TKL_2023 => Some((ScreenFamily::DirectWrite, OledImage::RowMajor)),
                APEX_PRO_TKL_2024 | APEX_PRO_TKL_2024_CYBER | APEX_PRO_TKL_2024_STEEL => {
                    Some((ScreenFamily::DirectWrite, OledImage::ColumnPacked))
                }
                APEX_PRO_TKL_2023_WIRELESS_2 => Some((receiver, OledImage::RowMajor)),
                APEX_PRO_TKL_2023_WIRELESS => Some((cable, OledImage::RowMajor)),
                APEX_PRO_TKL_WIRELESS_2024_DONGLE => Some((receiver, OledImage::ColumnPacked)),
                APEX_PRO_TKL_WIRELESS_2024 => Some((cable, OledImage::ColumnPacked)),
                _ => None,
            };
            assert_eq!(m.screen.map(|s| (s.family, s.layout)), expected, "{pid:#06x}");
            let confirmed = pid == APEX_PRO_TKL_2023;
            assert_eq!(m.screen.is_some_and(Screen::is_confirmed), confirmed, "{pid:#06x}");
            assert_eq!(
                m.screen.is_some_and(Screen::can_store_image_onboard),
                confirmed,
                "{pid:#06x}"
            );
        }
    }

    /// Which rows speak the legacy on-board transfer and which may have a profile slot edited.
    #[test]
    fn the_onboard_transfer_and_slot_edit_rows() {
        for m in KEYBOARD_MODELS {
            let pid = m.product_id;
            let expected = match pid {
                APEX_7 => Some(APEX_7_ONBOARD),
                APEX_PRO_2024 => Some(APEX_PRO_2024_ONBOARD),
                _ => None,
            };
            assert_eq!(m.onboard, expected, "{pid:#06x}");
            assert_eq!(m.can_edit_profile_slot, pid == APEX_PRO_2024, "{pid:#06x}");
            if m.can_edit_profile_slot {
                assert!(m.onboard.is_some_and(|g| g.slot_edit_firmware.is_some()), "{pid:#06x}");
            }
        }
    }

    #[test]
    fn every_product_id_has_one_row() {
        let mut seen = std::collections::HashSet::new();
        for m in KEYBOARD_MODELS {
            assert!(seen.insert(m.product_id), "{:#06x} listed twice", m.product_id);
        }
    }

    #[test]
    fn raw_hidraw_opening_is_the_wireless_apex_pro_ids() {
        let raw: Vec<u16> = KEYBOARD_MODELS
            .iter()
            .filter(|m| m.can_open_through_raw_hidraw)
            .map(|m| m.product_id)
            .collect();
        assert_eq!(raw, [0x1624, 0x1626, 0x1630, 0x1632, 0x1644, 0x1646]);
    }

    #[test]
    fn only_the_direct_class_and_the_apex_7_have_a_direct_frame() {
        for m in KEYBOARD_MODELS {
            if m.direct.is_some() {
                assert!(
                    matches!(m.class, KeyboardClass::ApexProTkl2023 | KeyboardClass::Apex7),
                    "{:#06x}",
                    m.product_id
                );
            }
        }
    }
}
