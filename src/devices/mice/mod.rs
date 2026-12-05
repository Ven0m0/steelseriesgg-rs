//! Mouse support.
//!
//! The Modern family of the community rivalcfg project (see [`modern`]) and rivalcfg's Rival 600 profile (see
//! [`rival600`]) are covered. Prime and Prime+, the other older Rival, Sensei and Kana families and the older wireless
//! families use other command sets and are not implemented. Tested on hardware: the wired Rival 3 Gen 2 (`0x1870`,
//! contributor, Linux, 2026-11-16 to 18): colour on all zones and on one zone, DPI as one stage, as 2 stages with the
//! first active and as 4 with the second, polling rate 125 and 1000 Hz, the firmware and polling-rate queries and the
//! setting echo; the Rival 600 (`0x1724`, Linux, 2026-11-25 to 12-04): DPI presets 1 and 2, polling rate 125 to 1000
//! Hz, colour on all eight LEDs and on each LED alone. Every other model is untested; status per command in
//! `.claude/rules/experimental-protocol.md`.

pub mod dpi_tables;
pub mod modern;
pub mod rival600;

use super::Device;
use crate::rgb::Color;
use crate::{Error, Result};

/// The error a [`Mouse`] method answers on a model whose protocol has no verified frame for it.
pub(crate) fn unsupported(what: &str, model: &str) -> Error {
    Error::DeviceCommunication(format!("{what} is not supported on {model}"))
}

/// What a wired mouse answered to one setting frame. A wired Rival 3 Gen 2 echoes every setting as `<opcode> 00`, in
/// GG's capture (zero padded to 64 bytes there) and to `ssgg`'s own frames (contributor, Linux, 2026-11-17/18; opcode
/// and status seen, length not checked); [EXPERIMENTAL] on other models. What another status byte means is unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingAck {
    /// A report starting with the frame's opcode came back; `status` is the byte after the opcode.
    Echoed { opcode: u8, status: u8 },
    /// No such report came back in time. The frame was sent all the same. A failed read is an error, not this.
    NoReply,
}

/// The answer to the polling-rate read-back (`AB`): confirmed on a wired Rival 3 Gen 2 for 1000 and 125 Hz,
/// [EXPERIMENTAL] otherwise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollRateReadback {
    /// The reply as read: the first report starting with the echoed `AB`, or the first report read when none did.
    pub reply: Vec<u8>,
    /// The rate the reply names, `None` for a reply without the echoed `AB` or a level outside the known table.
    pub hz: Option<u16>,
}

/// Trait for mouse-specific functionality. Only [`Mouse::save_settings`] sends the save to on-board memory; without it
/// a mouse may keep a setting all the same: a wired Rival 3 Gen 2 keeps its DPI stages across a replug, not its colour
/// or polling rate (contributor, Linux, 2026-11-17/18); a Rival 600 `0x1724` did not keep DPI 6400, 400 or 3200,
/// 125 Hz or the colours ssgg sent (owner, Linux, 2026-11-27 and 2026-12-04).
pub trait Mouse: Device {
    /// Set the DPI. On the Modern family the frame carries a stage count of 1, so in rivalcfg's frame format it
    /// replaces any stages set before with [`Self::set_dpi_stages`] (seen on a wired Rival 3 Gen 2, unverified on
    /// other models); the Rival 600 sets DPI preset 1 instead. Rejects a value outside the model's range or between
    /// its steps.
    fn set_dpi(&mut self, dpi: u16) -> Result<()>;

    /// Set one DPI preset (1-based, up to [`MouseProtocol::dpi_preset_count`]) on a mouse that keeps several presets
    /// and switches them with its DPI button; the other presets keep their values. Rejects a value outside the
    /// model's range or between its steps.
    fn set_dpi_preset(&mut self, _preset: u8, _dpi: u16) -> Result<()> {
        Err(unsupported("setting one DPI preset", &self.info().name))
    }

    /// Set 1 to 5 DPI stages, the ones the mouse's DPI button cycles through, and make stage `active` (0-based) the
    /// running one; both axes get the same DPI. Confirmed on a wired Rival 3 Gen 2 for 2 stages with `active` 0 and
    /// 4 stages with `active` 1; other counts and active stages [EXPERIMENTAL]. Rejects a value outside the model's
    /// range or between its steps.
    fn set_dpi_stages(&mut self, _stages: &[u16], _active: u8) -> Result<()> {
        Err(unsupported("setting DPI stages", &self.info().name))
    }

    /// Set the USB polling rate in Hz (125, 250, 500 or 1000).
    fn set_poll_rate(&mut self, hz: u16) -> Result<()>;

    /// Set every LED zone to one steady colour.
    fn set_color(&mut self, color: Color) -> Result<()>;

    /// Set one LED zone (0-based, below the model's zone count) to a steady colour; only that zone's frame is sent.
    /// Confirmed on a wired Rival 3 Gen 2 and on a Rival 600 `0x1724` for each zone; [EXPERIMENTAL]
    /// otherwise.
    fn set_zone_color(&mut self, _zone: u8, _color: Color) -> Result<()> {
        Err(unsupported("setting one LED zone", &self.info().name))
    }

    /// Battery level (0-100), or `None` for a model without a battery or a reply that cannot be read.
    fn battery_level(&mut self) -> Result<Option<u8>>;

    /// Firmware version from a read-only query, or `None` when no reply carrying one came back. Confirmed on a wired
    /// Rival 3 Gen 2, [EXPERIMENTAL] on other models.
    fn firmware_version(&mut self) -> Result<Option<String>> {
        Err(unsupported("reading the firmware version", &self.info().name))
    }

    /// The polling rate the mouse reports for a read-only query, or `None` when no reply came back. Confirmed on a
    /// wired Rival 3 Gen 2 for 1000 and 125 Hz, [EXPERIMENTAL] otherwise.
    fn poll_rate_readback(&mut self) -> Result<Option<PollRateReadback>> {
        Err(unsupported("reading the polling rate back", &self.info().name))
    }

    /// What the mouse answered to each frame of the last setting, in the order sent. Empty when the connection reads no
    /// answer (a 2.4 GHz receiver, or a driver that reads no echo, such as the Rival 600) or nothing has been set yet.
    /// After a setting that failed, only the frames answered before the failure. Confirmed on a wired Rival 3 Gen 2,
    /// [EXPERIMENTAL] on other models.
    fn last_acknowledgements(&self) -> &[SettingAck] {
        &[]
    }

    /// Write the mouse's running settings to its on-board memory, so they survive a replug. A persistent write: the
    /// caller sends it only on an explicit request (`ssgg mouse save --yes`). Confirmed on a Rival 600 `0x1724`
    /// (2026-12-04); [EXPERIMENTAL] on the Rival 600 Dota 2 Edition `0x172E`; other mice answer unsupported.
    fn save_settings(&mut self) -> Result<()> {
        Err(unsupported("saving the settings to on-board memory", &self.info().name))
    }
}

/// Where one LED zone sits on the mouse, seen from above. The Mouse tab draws its zone markers from these; the page
/// gets only the identifiers ([`ZonePlace::key`]) and shows no model text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZonePlace {
    /// The scroll wheel.
    Wheel,
    /// The logo on the palm rest.
    Logo,
    /// The top LED of the left side strip.
    LeftTop,
    /// The middle LED of the left side strip.
    LeftMiddle,
    /// The bottom (rear) LED of the left side strip.
    LeftBottom,
    /// The top LED of the right side strip.
    RightTop,
    /// The middle LED of the right side strip.
    RightMiddle,
    /// The bottom (rear) LED of the right side strip.
    RightBottom,
    /// The front zone of a mouse whose zones are known only in order, front to rear; not where the LED sits.
    Front,
    /// The middle zone of such a mouse.
    Middle,
    /// The rear zone of such a mouse.
    Rear,
}

impl ZonePlace {
    /// The identifier the Mouse tab gets in `capabilities.zone_places`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Wheel => "wheel",
            Self::Logo => "logo",
            Self::LeftTop => "left-top",
            Self::LeftMiddle => "left-middle",
            Self::LeftBottom => "left-bottom",
            Self::RightTop => "right-top",
            Self::RightMiddle => "right-middle",
            Self::RightBottom => "right-bottom",
            Self::Front => "front",
            Self::Middle => "middle",
            Self::Rear => "rear",
        }
    }
}

/// The command set a supported mouse takes, with its model data. Callers ask it for a behaviour (interface, zone
/// count, DPI preset, firmware and polling-rate read-back, notice) instead of testing product IDs, so a new model is
/// a table row, not a new branch.
#[derive(Clone, Copy, Debug)]
pub enum MouseProtocol {
    /// rivalcfg's Modern family ([`modern`]).
    Modern(&'static modern::MouseModel),
    /// rivalcfg's `rival600` profile ([`rival600`]).
    Rival600(&'static rival600::Rival600Model),
}

/// What `ssgg mouse` says about the Modern family's test status.
const MODERN_NOTICE: &str = "[EXPERIMENTAL] Mouse commands come from a community rivalcfg-derived fork; only a \
     wired Rival 3 Gen 2 (0x1870) has been tested on hardware. ssgg sends no save command, but that mouse keeps its \
     DPI stages after unplugging (they cannot be read back first); colour and polling rate return to its own.";

impl MouseProtocol {
    /// The USB interface that `ssgg` sends this mouse's commands to; `ssgg` uses no other interface. From rivalcfg's
    /// model data (Modern family) and its `rival600` profile; interface 0 took the commands on a Rival 600 `0x1724`
    /// (Linux, 2026-11-25).
    pub fn control_interface(&self) -> i32 {
        match self {
            Self::Modern(model) => model.interface_number,
            Self::Rival600(_) => rival600::CONTROL_INTERFACE,
        }
    }

    /// How many LED zones `ssgg mouse color --zone` and the Mouse tab's zone boxes can address, one by one. From
    /// rivalcfg's model data; on the Rival 600 `0x1724` each of the 8 zones was seen alone (2026-11-27 and 2026-12-04).
    pub fn zone_count(&self) -> u8 {
        match self {
            Self::Modern(model) => model.spec.zone_count,
            Self::Rival600(_) => crate::devices::hid_reports::Rival600ColorCommand::LED_COUNT,
        }
    }

    /// Where each LED zone sits, in zone order (zone 1 first), or an empty list where the places are not known; then
    /// the Mouse tab shows numbered zones without a mouse outline. Seen zone by zone on the Rival 600 `0x1724`
    /// (2026-11-27 and 2026-12-04; `[EXPERIMENTAL]` on the Dota 2 Edition `0x172E`) and on the wired Rival 3 Gen 2
    /// `0x1870` (2026-11-18; there only the zones' order, front to rear, not where the LEDs sit); empty on the other
    /// models.
    pub fn zone_places(&self) -> &'static [ZonePlace] {
        match self {
            Self::Modern(model) => model.spec.zone_places,
            Self::Rival600(_) => &rival600::ZONE_PLACES,
        }
    }

    /// The DPI preset that `ssgg mouse dpi <value>` changes without `--preset` (and the Mouse tab without a picked
    /// preset), on a mouse that keeps several presets and switches them with its DPI button: the new speed applies to
    /// that preset only (Rival 600 `0x1724`, 2026-12-04: after `dpi 400` the DPI button switched to the other, faster
    /// preset and back to the slow one). `None` on a mouse where one value replaces all its DPI stages. Preset 1 on the
    /// Rival 600 `0x1724` confirmed on hardware (DPI change 2026-11-25; preset 1 only, by the DPI button, 2026-12-04).
    pub fn dpi_preset(&self) -> Option<u8> {
        match self {
            Self::Modern(_) => None,
            Self::Rival600(_) => Some(rival600::DPI_PRESET),
        }
    }

    /// How many DPI presets `ssgg mouse dpi --preset` can set one by one; the mouse's DPI button switches between
    /// them. 0 on a mouse without such presets (the Modern family sets DPI stages instead). On the Rival 600: 2, from
    /// rivalcfg's `sensitivity1` and `sensitivity2`; confirmed on a `0x1724`: preset 1 on 2026-11-25, preset 2 on
    /// 2026-12-04 (a lower value slowed the pointer once the DPI button switched to it, owner's feel);
    /// `[EXPERIMENTAL]` on the Dota 2 Edition `0x172E`.
    pub fn dpi_preset_count(&self) -> u8 {
        match self {
            Self::Modern(_) => 0,
            Self::Rival600(_) => rival600::DPI_PRESET_COUNT,
        }
    }

    /// `ssgg mouse info` can ask this mouse for its firmware version. Confirmed on the wired Rival 3 Gen 2
    /// `0x1870` (2026-11-17); `[EXPERIMENTAL]` on the other wired-only Modern models; `false` where no query is known.
    pub fn can_read_firmware(&self) -> bool {
        match self {
            Self::Modern(model) => model.firmware_query().is_some(),
            Self::Rival600(_) => false,
        }
    }

    /// `ssgg mouse info --poll-rate` can read the polling rate back from this mouse. Confirmed on the wired Rival 3
    /// Gen 2 `0x1870` (2026-11-17); `[EXPERIMENTAL]` on the other wired-only Modern models; `false` where no query is
    /// known.
    pub fn can_read_poll_rate(&self) -> bool {
        match self {
            Self::Modern(model) => model.poll_rate_query().is_some(),
            Self::Rival600(_) => false,
        }
    }

    /// The mouse can keep a DPI change after unplugging with no save command, so `ssgg mouse dpi` needs `--yes` and the
    /// Mouse tab a confirmation: the value replaces stored DPI settings that cannot be read back first. Seen on the
    /// wired Rival 3 Gen 2 `0x1870` (2026-11-17/18: one stage, later four stages, came back after a replug);
    /// `[EXPERIMENTAL]`, assumed, on the other Modern models. On the Rival 600 it comes from the model table: `false`
    /// on the `0x1724`, where DPI 6400, 400 and 3200 did not survive a replug without `ssgg mouse save` (2026-11-27 and
    /// 2026-12-04); `true` on the untested Dota 2 Edition `0x172E`, so the confirmation stays there.
    pub fn can_keep_dpi_without_save(&self) -> bool {
        match self {
            Self::Modern(_) => true,
            Self::Rival600(model) => model.can_keep_dpi_without_save,
        }
    }

    /// `ssgg mouse save` and the Mouse tab's Save form can write the mouse's running settings to its on-board memory,
    /// so they survive a replug. Confirmed on the Rival 600 `0x1724` (rivalcfg's save command, 2026-12-04: a faster
    /// DPI, by the owner's feel, and 500 Hz survived a replug, and so did a colour sent by ssgg; later both DPI presets
    /// and zone colours, saved from the Mouse tab of `ssgg-gui` (which sends the same frames), also survived a replug
    /// (DPI by the owner's feel, not measured; colours by eye)); `[EXPERIMENTAL]` on the Dota 2 Edition `0x172E`;
    /// `false` on the Modern family, whose save is not implemented.
    pub fn can_save_settings(&self) -> bool {
        match self {
            Self::Modern(_) => false,
            Self::Rival600(_) => true,
        }
    }

    /// What `ssgg mouse` tells the user about the model's hardware test status.
    pub fn notice(&self) -> &'static str {
        match self {
            Self::Modern(_) => MODERN_NOTICE,
            Self::Rival600(model) => model.notice,
        }
    }
}

/// The command set `product_id` takes; `None` for a product ID no mouse driver serves.
pub fn protocol_for(product_id: u16) -> Option<MouseProtocol> {
    rival600::model_for(product_id)
        .map(MouseProtocol::Rival600)
        .or_else(|| modern::model_for(product_id).map(MouseProtocol::Modern))
}

/// USB interface that takes a supported mouse's commands; `None` for every other product ID.
pub fn control_interface(product_id: u16) -> Option<i32> {
    protocol_for(product_id).map(|protocol| protocol.control_interface())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::product_ids::{AEROX_3, RIVAL_3_GEN_2, RIVAL_600, RIVAL_600_DOTA_2};

    #[test]
    fn zone_places_are_empty_or_one_per_zone() {
        let product_ids = modern::MOUSE_MODELS
            .iter()
            .map(|model| model.product_id)
            .chain(rival600::MODELS.iter().map(|model| model.product_id));
        for product_id in product_ids {
            let protocol = protocol_for(product_id).expect("a table row has a protocol");
            let places = protocol.zone_places();
            assert!(
                places.is_empty() || places.len() == usize::from(protocol.zone_count()),
                "{product_id:#06x}"
            );
            let mut keys: Vec<_> = places.iter().map(|place| place.key()).collect();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), places.len(), "{product_id:#06x}: one zone per place");
        }
    }

    #[test]
    fn zone_places_are_known_only_where_seen_or_assumed() {
        let keys = |product_id| -> Vec<&str> {
            protocol_for(product_id)
                .expect("a mouse")
                .zone_places()
                .iter()
                .map(|place| place.key())
                .collect()
        };
        let rival_600 = [
            "wheel",
            "logo",
            "left-top",
            "right-top",
            "left-middle",
            "right-middle",
            "left-bottom",
            "right-bottom",
        ];
        assert_eq!(keys(RIVAL_600), rival_600);
        assert_eq!(
            keys(RIVAL_600_DOTA_2),
            rival_600,
            "assumed to match the 0x1724, untested"
        );
        assert_eq!(keys(RIVAL_3_GEN_2), ["front", "middle", "rear"]);
        assert!(
            keys(AEROX_3).is_empty(),
            "the Aerox 3 shares the spec but its places are unknown"
        );
    }
}
