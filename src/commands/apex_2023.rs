//! `[EXPERIMENTAL]` Apex Pro TKL 2023 (`0x1628`) commands read from GG's device spec: live analog-key
//! settings and the OLED. Nothing here is confirmed on hardware.

use colored::Colorize;
use steelseries_gg::config::OledPage;
use steelseries_gg::devices::hid_reports::{
    Apex2022DisplayCommand, HallLayer, HidReportBuilder, PROFILE_CHUNK_REPORT_SIZE,
};
use steelseries_gg::devices::keyboards::Keyboard;
use steelseries_gg::devices::keyboards::apex_pro_tkl_2023::{AnalogSetting, analog_report, key_actuation_setting};
use steelseries_gg::devices::keyboards::apex_pro_tkl_2023_profile::HallTable;
use steelseries_gg::devices::keyboards::model_caps::model_caps;
use steelseries_gg::devices::keyboards::models::keyboard_model;
use steelseries_gg::devices::keyboards::oled;
use steelseries_gg::devices::{DeviceManager, DeviceType, HidDeviceType, KeyMappingDatabase, product_ids};
use steelseries_gg::stats::{self, MonitorPage, StatsCollector};
use steelseries_gg::{Error, Result};

use crate::cli::{ActuationAction, OledAction, parse_key_name};

/// Print a report as hex, report-ID byte first, with its zero tail summarised.
pub(crate) fn print_report(report: &[u8]) {
    let used = report.iter().rposition(|&b| b != 0).map_or(1, |i| i + 1);
    for line in report[..used].chunks(16) {
        println!(
            "  {}",
            line.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
        );
    }
    if used < report.len() {
        println!(
            "  ... then {} zero bytes ({} in all)",
            report.len() - used,
            report.len()
        );
    }
}

/// `KEY=MM` -> (HID usage on the Apex Pro TKL 2023, tenths of a mm).
fn key_change(pair: &str) -> Result<(u8, u8)> {
    let (name, mm) = pair
        .split_once('=')
        .ok_or_else(|| Error::InvalidConfig(format!("{pair}: expected KEY=MM, e.g. W=1.0")))?;
    let key = parse_key_name(name).ok_or_else(|| Error::InvalidConfig(format!("unknown key name {name}")))?;
    let hid = KeyMappingDatabase::new()
        .get_mapping(product_ids::APEX_PRO_TKL_2023)
        .and_then(|mapping| mapping.get_key_address(key))
        .map(|address| address.hid_code)
        .ok_or_else(|| Error::InvalidConfig(format!("{name} is not a key of the Apex Pro TKL 2023")))?;
    let mm: f32 = mm.parse().map_err(|e| Error::InvalidConfig(format!("{pair}: {e}")))?;
    if !(0.1..=4.0).contains(&mm) {
        return Err(Error::InvalidConfig(format!("{pair}: actuation must be 0.1-4.0 mm")));
    }
    Ok((hid, (mm * 10.0).round() as u8))
}

fn setting_for(action: &ActuationAction, product_id: u16, table: &HallTable) -> Result<(AnalogSetting, bool)> {
    let layer = |second: bool| if second { HallLayer::Second } else { HallLayer::Primary };
    Ok(match action {
        ActuationAction::Set { mm, second, dry_run } => {
            if !(0.1..=4.0).contains(mm) {
                return Err(Error::InvalidConfig(
                    "Actuation point must be between 0.1mm and 4.0mm".to_string(),
                ));
            }
            let tenths_mm = Some((mm * 10.0).round() as u8);
            (
                AnalogSetting::Actuation {
                    layer: layer(*second),
                    tenths_mm,
                },
                *dry_run,
            )
        }
        ActuationAction::SetValue { value, second, dry_run } => {
            if !(1..=40).contains(value) {
                return Err(Error::InvalidConfig(
                    "Actuation point value must be between 1 and 40".to_string(),
                ));
            }
            let tenths_mm = Some(*value);
            (
                AnalogSetting::Actuation {
                    layer: layer(*second),
                    tenths_mm,
                },
                *dry_run,
            )
        }
        ActuationAction::SetKey { keys, second, dry_run } => {
            let changes = keys.iter().map(|pair| key_change(pair)).collect::<Result<Vec<_>>>()?;
            (
                key_actuation_setting(product_id, layer(*second), &changes, table)?,
                *dry_run,
            )
        }
        ActuationAction::ClearSecond { dry_run } => (
            AnalogSetting::Actuation {
                layer: HallLayer::Second,
                tenths_mm: None,
            },
            *dry_run,
        ),
        ActuationAction::ReleaseMode { mode, dry_run } => {
            let mode = mode
                .parse()
                .map_err(|e| Error::InvalidConfig(format!("release mode: {e}")))?;
            (AnalogSetting::ReleaseMode(mode), *dry_run)
        }
        ActuationAction::RapidTrigger { sensitivity, dry_run } => {
            (AnalogSetting::RapidTriggerSensitivity(*sensitivity), *dry_run)
        }
        ActuationAction::RapidTap { state, dry_run } => (AnalogSetting::RapidTap(state == "on"), *dry_run),
        ActuationAction::RapidTapPairs { pairs, dry_run } => (AnalogSetting::RapidTapPairs(pairs.clone()), *dry_run),
    })
}

pub(crate) async fn cmd_actuation(manager: &DeviceManager, action: ActuationAction) -> Result<()> {
    let keyboard_info = manager.first_device_of_type(DeviceType::Keyboard);
    let live_caps = keyboard_info
        .and_then(|info| model_caps(info.product_id))
        .filter(|caps| caps.can_set_actuation_live);
    // A dry run needs no keyboard: it shows the connected board's frame, or the 0x1628's when none can take one.
    let (frame_caps, frame_name) = match (live_caps, keyboard_info) {
        (Some(caps), Some(info)) => (Some(caps), format!("{} ({:#06x})", info.name, info.product_id)),
        _ => (
            model_caps(product_ids::APEX_PRO_TKL_2023),
            "Apex Pro TKL 2023 (0x1628)".to_string(),
        ),
    };
    let (product_id, table) = frame_caps
        .and_then(|caps| Some((caps.product_id, caps.actuation_points?)))
        .ok_or_else(|| Error::Other("no hall-threshold table for the actuation frame".to_string()))?;
    let (setting, dry_run) = setting_for(&action, product_id, table)?;
    if dry_run {
        let (report, feature) = analog_report(&setting, table)?;
        let kind = if feature { "feature" } else { "output" };
        println!("dry run, nothing sent: {frame_name} {kind} report [EXPERIMENTAL]");
        print_report(&report);
        return Ok(());
    }

    let keyboard_info = keyboard_info.ok_or_else(|| Error::Other("No keyboard found".to_string()))?;
    println!("Using keyboard: {}", keyboard_info.name);
    if live_caps.is_none() {
        return Err(Error::InvalidConfig(format!(
            "{} has no live actuation command in ssgg; nothing was sent",
            keyboard_info.name
        )));
    }
    let mut keyboard = manager.open_keyboard(keyboard_info)?;

    crate::warn_if_gg_engine_running();
    // No APPLY/initialize: GG sends neither around these frames, and direct mode ignores APPLY.
    let reply = keyboard.send_analog_setting(&setting)?;
    println!(
        "Sent (from GG's device spec; only `38 61` layer 0 is confirmed on hardware, anything else is \
         [EXPERIMENTAL]); whether it survives unplugging is unknown"
    );
    match reply {
        Some(reply) => {
            println!("Board answered:");
            print_report(&reply);
        }
        None => println!("No 0x38 answer from the board"),
    }
    Ok(())
}

pub(crate) async fn cmd_oled(manager: &DeviceManager, action: OledAction) -> Result<()> {
    let bitmap: Option<[u8; 640]> = match &action {
        OledAction::Show { file, .. } => {
            let bytes = tokio::fs::read(file)
                .await
                .map_err(|e| Error::Other(format!("read {}: {e}", file.display())))?;
            Some(oled::frame_from_file(&bytes)?)
        }
        OledAction::TestPattern { .. } => {
            println!("Test pattern: a one-pixel line across the top of the OLED");
            Some(oled::test_pattern())
        }
        OledAction::Reset { .. } => None,
        OledAction::Monitor {
            interval,
            page,
            switch_secs,
            dry_run,
        } => return cmd_oled_monitor(manager, *interval, *page, *switch_secs, *dry_run).await,
        OledAction::Play { file, dry_run } => return cmd_oled_play(manager, file.clone(), *dry_run).await,
    };
    let command = match (&bitmap, &action) {
        (Some(frame), OledAction::Show { onboard: true, .. }) => Apex2022DisplayCommand::OnboardImage(frame),
        (Some(frame), _) => Apex2022DisplayCommand::Oled(frame),
        (None, _) => Apex2022DisplayCommand::OledReset,
    };
    let (OledAction::Show { dry_run, .. }
    | OledAction::TestPattern { dry_run, .. }
    | OledAction::Reset { dry_run }
    | OledAction::Monitor { dry_run, .. }
    | OledAction::Play { dry_run, .. }) = action;

    if dry_run {
        let mut buf = vec![0u8; PROFILE_CHUNK_REPORT_SIZE];
        let size = HidReportBuilder::new(HidDeviceType::Keyboard).build_report(command, &mut buf)?;
        println!("dry run, nothing sent: Apex Pro TKL 2023 (0x1628) report");
        print_report(&buf[..size]);
        return Ok(());
    }

    let mut keyboard = open_oled_keyboard(manager, false)?;
    keyboard.send_display_command(command)?;
    println!("Sent");
    Ok(())
}

/// The first keyboard, opened for OLED frames: warns when its screen is not confirmed, and with `require_screen`
/// refuses a model that has none.
fn open_oled_keyboard(manager: &DeviceManager, require_screen: bool) -> Result<Box<dyn Keyboard>> {
    let keyboard_info = manager
        .first_device_of_type(DeviceType::Keyboard)
        .ok_or_else(|| Error::Other("No keyboard found".to_string()))?;
    let screen = keyboard_model(keyboard_info.product_id).and_then(|model| model.screen);
    if require_screen && screen.is_none() {
        return Err(Error::InvalidConfig(format!(
            "{} has no OLED screen in ssgg; nothing was sent",
            keyboard_info.name
        )));
    }
    if screen.is_some_and(|screen| !screen.is_confirmed()) {
        eprintln!(
            "{}",
            "[EXPERIMENTAL] OLED frames are confirmed on the Apex Pro TKL 2023 (0x1628) only; on this model they come from the OpenGG fork or GG specs and were not sent from ssgg on hardware."
                .yellow()
        );
    }
    let keyboard = manager.open_keyboard(keyboard_info)?;
    crate::warn_if_gg_engine_running();
    Ok(keyboard)
}

/// `[EXPERIMENTAL]` `ssgg oled monitor`: the CPU, GPU, RAM and TEMP pages on the OLED, one frame per `interval`
/// seconds, `page` or with `auto` each page for `switch_secs`, until Ctrl-C; then the OLED goes back to the
/// firmware. Untested on hardware.
async fn cmd_oled_monitor(
    manager: &DeviceManager,
    interval: u64,
    page: OledPage,
    switch_secs: u64,
    dry_run: bool,
) -> Result<()> {
    let mut collector = StatsCollector::new()?;
    if dry_run {
        // CPU load is the change between two readings; a longer gap than sysinfo's minimum gives a steadier number.
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        let snapshot = tokio::task::block_in_place(|| collector.snapshot());
        println!("dry run, nothing sent: {snapshot:?}");
        let pages = if page == OledPage::Auto {
            MonitorPage::ALL.to_vec()
        } else {
            vec![MonitorPage::at(page, 0)]
        };
        for shown in pages {
            println!("{shown:?}:");
            for row in oled::render_rows_ascii(&stats::render(shown, &snapshot)) {
                println!("{row}");
            }
        }
        return Ok(());
    }

    let mut keyboard = open_oled_keyboard(manager, true)?;
    println!("Showing system stats on the OLED every {interval} s; Ctrl-C to stop");
    let ctrl_c = tokio::signal::ctrl_c();
    tokio::pin!(ctrl_c);
    let mut ticks = tokio::time::interval(std::time::Duration::from_secs(interval));
    let started = std::time::Instant::now();
    let result = loop {
        tokio::select! {
            stopped = &mut ctrl_c => break stopped.map_err(Error::from),
            _ = ticks.tick() => {
                let shown = MonitorPage::at(page, started.elapsed().as_secs() / switch_secs.max(1));
                let snapshot = tokio::task::block_in_place(|| collector.snapshot());
                let frame = stats::render(shown, &snapshot);
                if let Err(e) = keyboard.send_display_command(Apex2022DisplayCommand::Oled(&frame)) {
                    break Err(e);
                }
            }
        }
    };
    // Hand the screen back even when a frame failed.
    if let Err(e) = keyboard.send_display_command(Apex2022DisplayCommand::OledReset) {
        eprintln!("Could not hand the OLED back: {e}");
    }
    result
}

/// `[EXPERIMENTAL]` `ssgg oled play`: the frames of an animation file on the OLED, 100 ms each in a loop (a single
/// frame is sent once), until Ctrl-C; then the OLED goes back to the firmware. Untested on hardware.
async fn cmd_oled_play(manager: &DeviceManager, file: Option<std::path::PathBuf>, dry_run: bool) -> Result<()> {
    let path = match file {
        Some(path) => path,
        None => steelseries_gg::config::Config::data_dir()
            .map(|dir| dir.join(oled::ANIMATION_FILE))
            .ok_or_else(|| Error::Other("no data directory".to_string()))?,
    };
    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|e| Error::Other(format!("read {}: {e}", path.display())))?;
    let frames = oled::animation_frames(&bytes)?;
    if dry_run {
        println!(
            "dry run, nothing sent: {} frame(s) in {}; the first:",
            frames.len(),
            path.display()
        );
        for row in oled::render_rows_ascii(&frames[0]) {
            println!("{row}");
        }
        return Ok(());
    }

    let mut keyboard = open_oled_keyboard(manager, true)?;
    if let [frame] = frames.as_slice() {
        keyboard.send_display_command(Apex2022DisplayCommand::Oled(frame))?;
        println!("Sent");
        return Ok(());
    }
    println!("Playing {} frames on the OLED; Ctrl-C to stop", frames.len());
    let ctrl_c = tokio::signal::ctrl_c();
    tokio::pin!(ctrl_c);
    let mut ticks = tokio::time::interval(oled::ANIMATION_FRAME_INTERVAL);
    let mut next = frames.iter().cycle();
    let result = loop {
        tokio::select! {
            stopped = &mut ctrl_c => break stopped.map_err(Error::from),
            _ = ticks.tick() => {
                let Some(frame) = next.next() else { break Ok(()) };
                if let Err(e) = keyboard.send_display_command(Apex2022DisplayCommand::Oled(frame)) {
                    break Err(e);
                }
            }
        }
    };
    if let Err(e) = keyboard.send_display_command(Apex2022DisplayCommand::OledReset) {
        eprintln!("Could not hand the OLED back: {e}");
    }
    result
}

#[cfg(test)]
mod tests {
    use steelseries_gg::devices::hid_reports::RapidTapPair;

    use super::*;

    const NO_TABLE: HallTable = [(0, 0); 40];

    fn setting(action: &ActuationAction) -> Result<(AnalogSetting, bool)> {
        setting_for(action, product_ids::APEX_PRO_TKL_2023, &NO_TABLE)
    }

    #[test]
    fn key_change_maps_a_key_name_and_distance() {
        assert_eq!(key_change("W=1.0").ok(), Some((0x1A, 10)));
        assert_eq!(key_change("a=0.1").ok(), Some((0x04, 1)));
        assert_eq!(key_change("W=4.0").ok(), Some((0x1A, 40)));
    }

    #[test]
    fn key_change_refuses_bad_pairs() {
        assert!(key_change("W").is_err(), "no =");
        assert!(key_change("NOSUCHKEY=1.0").is_err(), "unknown name");
        assert!(key_change("W=abc").is_err(), "not a number");
        assert!(key_change("W=0.0").is_err(), "below 0.1");
        assert!(key_change("W=4.1").is_err(), "above 4.0");
    }

    #[test]
    fn setting_for_actuation_picks_the_layer_and_checks_the_range() {
        let set = |mm, second| ActuationAction::Set {
            mm,
            second,
            dry_run: false,
        };
        assert_eq!(
            setting(&set(1.2, false)).ok(),
            Some((
                AnalogSetting::Actuation {
                    layer: HallLayer::Primary,
                    tenths_mm: Some(12)
                },
                false
            ))
        );
        assert_eq!(
            setting(&ActuationAction::Set {
                mm: 4.0,
                second: true,
                dry_run: true
            })
            .ok(),
            Some((
                AnalogSetting::Actuation {
                    layer: HallLayer::Second,
                    tenths_mm: Some(40)
                },
                true
            ))
        );
        assert!(setting(&set(0.0, false)).is_err());
        assert!(setting(&set(4.1, false)).is_err());

        let value = |value, second| ActuationAction::SetValue {
            value,
            second,
            dry_run: false,
        };
        assert_eq!(
            setting(&value(25, true)).ok(),
            Some((
                AnalogSetting::Actuation {
                    layer: HallLayer::Second,
                    tenths_mm: Some(25)
                },
                false
            ))
        );
        assert!(setting(&value(0, false)).is_err());
        assert!(setting(&value(41, false)).is_err());
    }

    #[test]
    fn setting_for_clear_and_flag_actions() {
        assert_eq!(
            setting(&ActuationAction::ClearSecond { dry_run: true }).ok(),
            Some((
                AnalogSetting::Actuation {
                    layer: HallLayer::Second,
                    tenths_mm: None
                },
                true
            ))
        );
        let mode = |mode: &str| ActuationAction::ReleaseMode {
            mode: mode.to_string(),
            dry_run: false,
        };
        assert_eq!(setting(&mode("3")).ok(), Some((AnalogSetting::ReleaseMode(3), false)));
        assert!(setting(&mode("fast")).is_err());
        assert_eq!(
            setting(&ActuationAction::RapidTrigger {
                sensitivity: 2,
                dry_run: true
            })
            .ok(),
            Some((AnalogSetting::RapidTriggerSensitivity(2), true))
        );
        let tap = |state: &str| ActuationAction::RapidTap {
            state: state.to_string(),
            dry_run: false,
        };
        assert_eq!(setting(&tap("on")).ok(), Some((AnalogSetting::RapidTap(true), false)));
        assert_eq!(setting(&tap("off")).ok(), Some((AnalogSetting::RapidTap(false), false)));
        let pair = RapidTapPair {
            hid_1: 0x04,
            hid_2: 0x07,
            mode: 1,
            report_both: true,
        };
        assert_eq!(
            setting(&ActuationAction::RapidTapPairs {
                pairs: vec![pair],
                dry_run: false
            })
            .ok(),
            Some((AnalogSetting::RapidTapPairs(vec![pair]), false))
        );
    }

    #[test]
    fn set_key_refuses_a_bad_pair_before_looking_for_a_saved_frame() {
        let set_key = |keys: &[&str]| ActuationAction::SetKey {
            keys: keys.iter().map(ToString::to_string).collect(),
            second: false,
            dry_run: true,
        };
        assert!(setting(&set_key(&["W=9.0"])).is_err());
        assert!(setting(&set_key(&["W=1.0", "NOSUCHKEY=1.0"])).is_err());
    }
}
