//! Rival 600 (`0x1724`) and, [EXPERIMENTAL], Rival 600 Dota 2 Edition (`0x172E`), rivalcfg's `rival600` profile.
//!
//! Commands go to USB interface 0 (vendor usage page `0xFFC0`): DPI and polling rate as output reports, LED
//! colours as feature reports (see [`Rival600DpiCommand`], [`Rival600PollRateCommand`],
//! [`Rival600ColorCommand`]). The save command `09 00`, which writes the running settings to on-board memory, is sent
//! only by `ssgg mouse save --yes` ([`Rival600SaveCommand`]). Without it, DPI 6400, 400 and 3200, 125 Hz and the LED
//! colours sent before each replug did not survive the replug (seen on a `0x1724`: after DPI 6400 and two zone colours
//! the mouse came back at 800 DPI (owner's feel) with its stored lighting effect and its GG rapid-fire binding,
//! 2026-11-27; after DPI 400 and 125 Hz it came back at its usual speed (owner's feel) and 999 Hz, 2026-12-04, and
//! after DPI 3200 at the same usual speed: its stored DPI); other values untested. Button mapping (`31 00`) is not
//! implemented: in rivalcfg it rewrites all seven buttons at once and cannot keep a binding made in SteelSeries GG.
//!
//! Confirmed on a Rival 600 `0x1724`, Linux (owner present): DPI preset 1 at 400, 3200 and 800 changed the pointer
//! speed (2026-11-25), 6400 too (2026-11-27); polling rate 125, 250, 500 and 1000 Hz measured as 125, 250, 500 and
//! 997-1000 Hz movement reports (2026-11-25 and 27); a steady colour lit all eight LEDs (2026-11-25), and one LED on
//! its own lit only that LED, zone 1 the wheel and zone 8 the right strip's bottom LED (2026-11-27), zones 2 to 7 in
//! rivalcfg's order (2026-12-04); without `--preset` the DPI value applies to preset 1 only, the DPI button switches to
//! the other preset and back (2026-12-04); `ssgg mouse save --yes` kept a faster DPI (owner's feel), 500 Hz and a
//! steady colour across a replug (2026-12-04); later both DPI presets and colours per zone, saved from the Mouse tab of
//! `ssgg-gui` (a later change), also stayed (2026-12-04; DPI by the owner's feel, not measured; colours by eye). DPI
//! preset 2: a lower value set from the Mouse tab of `ssgg-gui` (a later change; the frame `ssgg mouse dpi --preset 2`
//! sends) slowed the pointer once the DPI button switched to it (2026-12-04, owner's feel); `ssgg mouse dpi 3200
//! --preset 2` from the CLI made it clearly faster (2026-12-04, owner's feel); neither value survived a replug without
//! a save. The Dota 2 Edition `0x172E` is untested.

use super::{Mouse, ZonePlace};
use crate::devices::hid_reports::{
    HidCommand, HidDeviceType, HidReportBuilder, MOUSE_REPORT_BUFFER_SIZE, Rival600ColorCommand, Rival600DpiCommand,
    Rival600PollRateCommand, Rival600SaveCommand,
};
use crate::devices::{Device, DeviceInfo, DeviceType, product_ids::*};
use crate::rgb::Color;
use crate::{Error, Result};
use hidapi::HidDevice;
use parking_lot::Mutex;
use std::time::{Duration, Instant};

/// Interface that takes the commands (rivalcfg `endpoint`).
pub const CONTROL_INTERFACE: i32 = 0;
/// Minimum time between two commands; rivalcfg waits 50 ms.
const COMMAND_SPACING: Duration = Duration::from_millis(50);
const READ_TIMEOUT_MS: i32 = 200;
const DPI_MIN: u16 = 100;
const DPI_MAX: u16 = 12000;
const DPI_STEP: u16 = 100;
/// Preset that `ssgg mouse dpi` sets without `--preset`: rivalcfg's `sensitivity1`.
pub const DPI_PRESET: u8 = 1;
/// Presets the DPI button switches between: rivalcfg's `sensitivity1` and `sensitivity2`.
pub const DPI_PRESET_COUNT: u8 = 2;
/// Polling rates in Hz and their codes.
const POLL_RATES: [(u16, u8); 4] = [(125, 4), (250, 3), (500, 2), (1000, 1)];

/// A product ID that takes rivalcfg's `rival600` commands, and what `ssgg mouse` says about its test status.
#[derive(Debug)]
pub struct Rival600Model {
    pub product_id: u16,
    pub notice: &'static str,
    /// The mouse can keep a DPI change after unplugging with no save command, so `ssgg mouse dpi` needs `--yes`.
    /// `false` on the `0x1724`: DPI 6400, 400 and 3200 on preset 1 and 3200 on preset 2 did not survive a replug
    /// without `ssgg mouse save` (2026-11-27 and 2026-12-04). `true` where nobody has tested it, so the confirmation
    /// stays (`[EXPERIMENTAL]`).
    pub can_keep_dpi_without_save: bool,
}

/// Where LEDs 0-7 sit, in rivalcfg's order. Each LED was lit alone on a `0x1724` (0 and 7 on 2026-11-27, 1 to 6 on
/// 2026-12-04); the Dota 2 Edition `0x172E` is assumed to match, `[EXPERIMENTAL]`.
pub const ZONE_PLACES: [ZonePlace; Rival600ColorCommand::LED_COUNT as usize] = [
    ZonePlace::Wheel,
    ZonePlace::Logo,
    ZonePlace::LeftTop,
    ZonePlace::RightTop,
    ZonePlace::LeftMiddle,
    ZonePlace::RightMiddle,
    ZonePlace::LeftBottom,
    ZonePlace::RightBottom,
];

/// Every product ID served by [`Rival600Mouse`]. A new variant is a new row here, not a new code branch.
pub const MODELS: &[Rival600Model] = &[
    Rival600Model {
        product_id: RIVAL_600,
        notice: "Rival 600 commands come from rivalcfg. Confirmed on hardware: DPI presets 1 and 2, polling rate 125 \
                 to 1000 Hz, colour of all LEDs and of each LED alone (--zone 1 to 8), and `ssgg mouse save --yes`. \
                 Without the save, after a replug the mouse did not keep DPI 6400, 400 or 3200 on preset 1, 3200 on \
                 preset 2 or a polling rate of 125 Hz that ssgg sent (other values untested) and came back with its \
                 own stored lighting.",
        can_keep_dpi_without_save: false,
    },
    Rival600Model {
        product_id: RIVAL_600_DOTA_2,
        notice: "[EXPERIMENTAL] Rival 600 Dota 2 Edition: the commands come from rivalcfg and were tested only on the \
                 Rival 600 (0x1724). Whether this mouse keeps a setting after unplugging, with or without \
                 `ssgg mouse save --yes`, is untested.",
        can_keep_dpi_without_save: true,
    },
];

pub fn model_for(product_id: u16) -> Option<&'static Rival600Model> {
    MODELS.iter().find(|model| model.product_id == product_id)
}

pub fn dpi_command(dpi: u16) -> Result<Rival600DpiCommand> {
    dpi_preset_command(DPI_PRESET, dpi)
}

/// The DPI frame for one preset (1 or 2), byte-identical to rivalcfg's `sensitivity1` / `sensitivity2`. Preset 2
/// confirmed on `0x1724` (2026-12-04, owner's feel); `[EXPERIMENTAL]` on `0x172E`.
pub fn dpi_preset_command(preset: u8, dpi: u16) -> Result<Rival600DpiCommand> {
    if !(1..=DPI_PRESET_COUNT).contains(&preset) {
        return Err(Error::InvalidConfig(format!(
            "DPI preset {preset} is out of range: this mouse has presets 1 to {DPI_PRESET_COUNT}"
        )));
    }
    if !(DPI_MIN..=DPI_MAX).contains(&dpi) || !dpi.is_multiple_of(DPI_STEP) {
        return Err(Error::InvalidConfig(format!(
            "{dpi} DPI is not supported: {DPI_MIN} to {DPI_MAX} in steps of {DPI_STEP}"
        )));
    }
    let code = u8::try_from(dpi / DPI_STEP - 1)
        .map_err(|_| Error::InvalidConfig(format!("{dpi} DPI does not fit the Rival 600 DPI code")))?;
    Ok(Rival600DpiCommand { preset, code })
}

pub fn poll_rate_command(hz: u16) -> Result<Rival600PollRateCommand> {
    POLL_RATES
        .iter()
        .find(|(rate, _)| *rate == hz)
        .map(|(_, code)| Rival600PollRateCommand { code: *code })
        .ok_or_else(|| Error::InvalidConfig(format!("{hz} Hz is not a polling rate: use 125, 250, 500 or 1000")))
}

/// One colour command per LED.
pub fn color_commands(color: Color) -> Vec<Rival600ColorCommand> {
    (0..Rival600ColorCommand::LED_COUNT)
        .map(|led| Rival600ColorCommand { led, color })
        .collect()
}

/// Rival 600 mouse; the module docs list what is confirmed on hardware.
pub struct Rival600Mouse {
    info: DeviceInfo,
    device: Option<Mutex<HidDevice>>,
    last_write: Option<Instant>,
}

impl Rival600Mouse {
    pub fn new(info: DeviceInfo, device: HidDevice) -> Self {
        Self {
            info,
            device: Some(Mutex::new(device)),
            last_write: None,
        }
    }

    fn device(&self) -> Result<&Mutex<HidDevice>> {
        self.device
            .as_ref()
            .ok_or(Error::DeviceCommunication("Device not connected".to_string()))
    }

    /// Send one command as an output report, or as a feature report when `feature`, keeping
    /// [`COMMAND_SPACING`] since the previous one.
    fn send<C: HidCommand>(&mut self, command: C, feature: bool) -> Result<()> {
        if let Some(elapsed) = self.last_write.map(|at| at.elapsed())
            && elapsed < COMMAND_SPACING
        {
            std::thread::sleep(COMMAND_SPACING - elapsed);
        }
        let mut report = [0u8; MOUSE_REPORT_BUFFER_SIZE];
        let len = HidReportBuilder::new(HidDeviceType::Mouse).build_report(command, &mut report)?;
        let device = self.device()?.lock();
        let sent = if feature {
            device.send_feature_report(&report[..len])
        } else {
            device.write(&report[..len]).map(drop)
        };
        drop(device);
        self.last_write = Some(Instant::now());
        sent?;
        Ok(())
    }
}

impl Device for Rival600Mouse {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn device_type(&self) -> DeviceType {
        DeviceType::Mouse
    }

    fn initialize(&mut self) -> Result<()> {
        Ok(())
    }

    fn close(&mut self) -> Result<()> {
        self.device = None;
        Ok(())
    }

    fn is_connected(&self) -> bool {
        self.device.is_some()
    }

    fn send_raw(&mut self, data: &[u8]) -> Result<()> {
        self.device()?.lock().write(data)?;
        Ok(())
    }

    fn receive_raw(&mut self, buf: &mut [u8]) -> Result<usize> {
        Ok(self.device()?.lock().read_timeout(buf, READ_TIMEOUT_MS)?)
    }
}

impl Mouse for Rival600Mouse {
    /// Sets DPI preset 1 (rivalcfg's `sensitivity1`).
    fn set_dpi(&mut self, dpi: u16) -> Result<()> {
        let command = dpi_command(dpi)?;
        self.send(command, false)
    }

    /// Confirmed on `0x1724`: preset 1 on 2026-11-25, preset 2 on 2026-12-04; `[EXPERIMENTAL]` on `0x172E`.
    fn set_dpi_preset(&mut self, preset: u8, dpi: u16) -> Result<()> {
        let command = dpi_preset_command(preset, dpi)?;
        self.send(command, false)
    }

    fn set_poll_rate(&mut self, hz: u16) -> Result<()> {
        let command = poll_rate_command(hz)?;
        self.send(command, false)
    }

    fn set_color(&mut self, color: Color) -> Result<()> {
        for command in color_commands(color) {
            self.send(command, true)?;
        }
        Ok(())
    }

    /// One LED (0-7: wheel, logo, left/right strip top, middle, bottom); the frame `set_color` sends for that LED.
    /// Confirmed on `0x1724` for each LED (0 and 7 on 2026-11-27, 1 to 6 on 2026-12-04).
    fn set_zone_color(&mut self, zone: u8, color: Color) -> Result<()> {
        let command = Rival600ColorCommand { led: zone, color };
        command.validate()?;
        self.send(command, true)
    }

    fn battery_level(&mut self) -> Result<Option<u8>> {
        Ok(None)
    }

    /// Sends rivalcfg's save command `09 00`. Confirmed on `0x1724` (2026-12-04).
    fn save_settings(&mut self) -> Result<()> {
        self.send(Rival600SaveCommand, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::{CommandCode, device_name_from_product_id, device_type_from_product_id};

    fn bytes(command: &dyn HidCommand) -> Vec<u8> {
        let mut buffer = [0xAAu8; MOUSE_REPORT_BUFFER_SIZE];
        let len = command.serialize(&mut buffer, HidDeviceType::Mouse).unwrap();
        buffer[..len].to_vec()
    }

    // Expected frames from rivalcfg 4.17.0 (`rival600` profile, FakeDevice output without its report-type byte).

    #[test]
    fn dpi_matches_rivalcfg() {
        for (dpi, code) in [(100, 0x00), (200, 0x01), (800, 0x07), (1000, 0x09), (12000, 0x77)] {
            assert_eq!(
                bytes(&dpi_command(dpi).unwrap()),
                [0x00, 0x03, 0x00, 0x01, code, 0x00, 0x42],
                "{dpi}"
            );
        }
        for dpi in [0, 50, 150, 12100] {
            assert!(dpi_command(dpi).is_err(), "{dpi}");
        }
    }

    #[test]
    fn each_preset_gets_its_own_frame() {
        // rivalcfg 4.17.0 `test_set_sensitivity2` vectors (after its report-type byte): `00 03 00 02 <code> 00 42`.
        for (dpi, code) in [(100, 0x00), (200, 0x01), (1000, 0x09), (12000, 0x77)] {
            assert_eq!(
                bytes(&dpi_preset_command(2, dpi).unwrap()),
                [0x00, 0x03, 0x00, 0x02, code, 0x00, 0x42],
                "{dpi}"
            );
        }
        assert_eq!(
            bytes(&dpi_preset_command(1, 1600).unwrap()),
            bytes(&dpi_command(1600).unwrap())
        );
        for preset in [0, 3] {
            assert!(
                matches!(dpi_preset_command(preset, 800), Err(Error::InvalidConfig(_))),
                "{preset}"
            );
        }
        assert!(dpi_preset_command(2, 150).is_err());
    }

    #[test]
    fn preset_2_and_bad_values_are_checked() {
        let preset_2 = Rival600DpiCommand { preset: 2, code: 0x0F };
        assert_eq!(bytes(&preset_2), [0x00, 0x03, 0x00, 0x02, 0x0F, 0x00, 0x42]);
        assert!(Rival600DpiCommand { preset: 3, code: 0 }.validate().is_err());
        assert!(Rival600DpiCommand { preset: 1, code: 0x78 }.validate().is_err());
    }

    #[test]
    fn poll_rate_matches_rivalcfg() {
        for (hz, code) in [(125, 4), (250, 3), (500, 2), (1000, 1)] {
            assert_eq!(bytes(&poll_rate_command(hz).unwrap()), [0x00, 0x04, 0x00, code], "{hz}");
        }
        assert!(poll_rate_command(2000).is_err());
        assert!(Rival600PollRateCommand { code: 0 }.validate().is_err());
    }

    #[test]
    fn save_matches_rivalcfg() {
        assert_eq!(bytes(&Rival600SaveCommand), [0x00, 0x09, 0x00]);
    }

    #[test]
    fn color_matches_rivalcfg() {
        let mut wheel = vec![0x00, 0x05, 0x00, 0x00, 0, 0, 0, 0, 0x00, 0xE8, 0x03];
        wheel.extend([0; 14]);
        wheel.extend([0x01, 0x00, 0, 0, 0, 0x01]);
        wheel.extend([0xFF, 0x80, 0x00, 0xFF, 0x80, 0x00, 0x00]);
        assert_eq!(
            bytes(&Rival600ColorCommand {
                led: 0,
                color: Color::new(0xFF, 0x80, 0x00)
            }),
            wheel
        );

        let red = color_commands(Color::new(0xFF, 0, 0));
        assert_eq!(red.len(), 8);
        let z7 = bytes(&red[7]);
        assert_eq!(z7.len(), 38);
        assert_eq!((z7[3], z7[8]), (0x07, 0x07));
        assert_eq!(&z7[31..], [0xFF, 0x00, 0x00, 0xFF, 0x00, 0x00, 0x00]);
        assert!(
            Rival600ColorCommand {
                led: 8,
                color: Color::new(0, 0, 0)
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn both_pids_are_named_mice() {
        for pid in [RIVAL_600, RIVAL_600_DOTA_2] {
            assert!(model_for(pid).is_some());
            assert_eq!(device_type_from_product_id(pid), DeviceType::Mouse);
            assert!(device_name_from_product_id(pid).starts_with("Rival 600"));
            assert_eq!(
                crate::devices::mice::protocol_for(pid).map_or(0, |protocol| protocol.zone_count()),
                8,
                "{pid:#06x}: `--zone` takes zones 1 to 8"
            );
        }
        assert!(model_for(RIVAL_5).is_none());
    }

    #[test]
    fn behaviour_comes_from_the_protocol_not_the_product_id() {
        use crate::devices::mice::{MouseProtocol, protocol_for};

        for pid in [RIVAL_600, RIVAL_600_DOTA_2] {
            let protocol = protocol_for(pid).expect("a Rival 600 PID has a protocol");
            assert!(matches!(protocol, MouseProtocol::Rival600(_)), "{pid:#06x}");
            assert_eq!(protocol.control_interface(), CONTROL_INTERFACE);
            assert_eq!(protocol.dpi_preset(), Some(DPI_PRESET));
        }
        assert!(
            !protocol_for(RIVAL_600)
                .expect("Rival 600")
                .notice()
                .contains("[EXPERIMENTAL] Rival 600")
        );
        assert!(
            protocol_for(RIVAL_600_DOTA_2)
                .expect("Dota 2")
                .notice()
                .starts_with("[EXPERIMENTAL]")
        );

        let modern = protocol_for(RIVAL_3_GEN_2).expect("a Modern-family PID has a protocol");
        assert!(matches!(modern, MouseProtocol::Modern(_)));
        assert_eq!(modern.dpi_preset(), None, "one DPI value replaces the stages there");
        assert!(protocol_for(0x0000).is_none());
        assert!(!protocol_for(RIVAL_600).expect("Rival 600").can_read_firmware());
        assert!(
            modern.can_read_firmware(),
            "a wired-only Modern model asks for its firmware"
        );
        for pid in [RIVAL_600, RIVAL_600_DOTA_2] {
            assert!(protocol_for(pid).expect("Rival 600").can_save_settings(), "{pid:#06x}");
        }
        for (pid, keeps) in [(RIVAL_600, false), (RIVAL_600_DOTA_2, true)] {
            assert_eq!(
                protocol_for(pid).expect("Rival 600").can_keep_dpi_without_save(),
                keeps,
                "{pid:#06x}: only the tested 0x1724 drops the DPI confirmation"
            );
        }
        assert!(!modern.can_save_settings(), "the Modern-family save is not implemented");
        for pid in [RIVAL_600, RIVAL_600_DOTA_2] {
            assert_eq!(
                protocol_for(pid).expect("Rival 600").dpi_preset_count(),
                2,
                "{pid:#06x}"
            );
        }
        assert_eq!(
            modern.dpi_preset_count(),
            0,
            "the Modern family sets DPI stages, not presets"
        );
    }

    #[test]
    fn no_product_id_is_in_two_mouse_tables() {
        // protocol_for takes the first table that knows a PID, so a PID in both would silently pick one driver.
        for model in MODELS {
            assert!(
                crate::devices::mice::modern::model_for(model.product_id).is_none(),
                "{:#06x} is in both the Rival 600 and the Modern table",
                model.product_id
            );
        }
    }

    #[test]
    fn command_tags_are_marked_experimental() {
        for code in [
            CommandCode::Rival600Dpi,
            CommandCode::Rival600PollRate,
            CommandCode::Rival600Color,
            CommandCode::Rival600Save,
        ] {
            assert!(code.to_string().ends_with("_EXPERIMENTAL"));
        }
    }
}
