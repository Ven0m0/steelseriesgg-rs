//! SteelSeries GG for Linux - CLI
//!
//! A complete open-source replacement for SteelSeries GG on Linux.

mod cli;
mod commands;
mod daemon;

use clap::Parser;

use crate::cli::{
    Cli, Commands, HeadsetAction, MouseAction, PerKeyAction, PollrateAction, ProfileAction, RemapAction, RgbAction,
    active_stage_index, parse_key_name, require_color, zone_index,
};
use crate::commands::{
    cmd_actuation, cmd_bug_report, cmd_device, cmd_hid_logs, cmd_keymap, cmd_oled, cmd_onboard, cmd_performance,
    cmd_stats, cmd_status, cmd_test_device, cmd_validate, cmd_verify_performance, print_report,
};
use crate::daemon::{cmd_daemon, cmd_server};
use tracing::{Level, info};
use tracing_subscriber::FmtSubscriber;

use steelseries_gg::config::Config;
use steelseries_gg::device_state::{DeviceId, DeviceStateStore, KeyboardState};
use steelseries_gg::devices::headsets::nova7::HARDWARE_CONFIRMED;
use steelseries_gg::devices::keyboards::Keyboard;
use steelseries_gg::devices::mice::{MouseProtocol, PollRateReadback, SettingAck, protocol_for as mouse_protocol_for};
use steelseries_gg::devices::{
    DeviceInfo, DeviceManager, DeviceType, KeyAddress, KeyId,
    diagnostics::{init_global_diagnostics, with_global_diagnostics},
    discovery::print_device_summary,
};
use steelseries_gg::profiles::{KeyboardProfile, Profile, ProfileManager};
use steelseries_gg::rgb::{Color, DIRECT_FRAME_INTERVAL, Effect, RgbController, WaveDirection};
use steelseries_gg::{Error, Result};

use colored::Colorize;

#[cfg(feature = "audio")]
use crate::cli::{AudioAction, parse_channel};

#[cfg(any(feature = "audio", feature = "sonar"))]
use crate::cli::normalize_volume;

#[cfg(feature = "sonar")]
use crate::cli::{SonarAction, StreamerAction, parse_sonar_channel};

#[cfg(feature = "audio")]
use steelseries_gg::audio::AudioMixer;

#[cfg(feature = "sonar")]
use steelseries_gg::audio::SonarClient;

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    // Setup logging
    let level = if cli.debug { Level::DEBUG } else { Level::INFO };
    let subscriber = FmtSubscriber::builder()
        .with_max_level(level)
        .with_target(false)
        .finish();
    tracing::subscriber::set_global_default(subscriber)?;

    // Initialize HID diagnostics if requested
    if cli.debug_hid {
        init_global_diagnostics(true)?;
        info!("HID diagnostics enabled - logging to timestamped file");
    } else {
        init_global_diagnostics(false)?;
    }

    match cli.command {
        Commands::Devices => {
            let manager = new_device_manager()?;
            cmd_devices(&manager)?;
        }

        Commands::Rgb { action } => {
            let manager = new_device_manager()?;
            cmd_rgb(&manager, action).await?;
        }

        Commands::Actuation { action } => {
            let manager = new_device_manager()?;
            cmd_actuation(&manager, action).await?;
        }

        Commands::Oled { action } => {
            let manager = new_device_manager()?;
            cmd_oled(&manager, action).await?;
        }

        Commands::Keymap { action } => {
            let manager = new_device_manager()?;
            cmd_keymap(&manager, action).await?;
        }

        Commands::Device { action } => {
            let manager = new_device_manager()?;
            cmd_device(&manager, action)?;
        }

        Commands::Headset { action } => {
            let manager = new_device_manager()?;
            cmd_headset(&manager, action)?;
        }

        Commands::Mouse { action } => {
            let manager = new_device_manager()?;
            cmd_mouse(&manager, action)?;
        }

        Commands::Remap { action } => {
            cmd_remap(action).await?;
        }

        Commands::Profile { action } => {
            cmd_profile(action).await?;
        }

        #[cfg(feature = "audio")]
        Commands::Audio { action } => {
            cmd_audio(action)?;
        }

        #[cfg(feature = "sonar")]
        Commands::Sonar { action } => {
            cmd_sonar(action).await?;
        }

        Commands::Pollrate { action } => {
            cmd_pollrate(action).await?;
        }

        Commands::Onboard { action } => {
            // The subcommands that run on a keyboard get the device manager, which is how they get the
            // keyboard: the selection runs before the command, so a write reaches the on-board selection
            // messages instead of the no-keyboard guard below it.
            if action.needs_keyboard() {
                let mut manager = new_device_manager()?;
                cmd_onboard(Some(&mut manager), action).await?;
            } else {
                cmd_onboard(None, action).await?;
            }
        }

        Commands::Server { port } => {
            cmd_server(port).await?;
        }

        Commands::Stats { json, watch, interval } => {
            cmd_stats(json, watch, interval).await?;
            // The HID summary below would land in the JSON stream, and stats opens no device.
            return Ok(());
        }

        Commands::Validate {
            benchmark,
            timeout,
            output,
            json,
        } => {
            let manager = new_device_manager()?;
            cmd_validate(&manager, benchmark, timeout, output, json).await?;
        }

        Commands::Performance { action } => {
            let manager = new_device_manager()?;
            cmd_performance(&manager, action).await?;
        }

        Commands::BugReport {
            output,
            include_hid_logs,
            include_performance,
        } => {
            cmd_bug_report(&output, include_hid_logs, include_performance).await?;
        }

        Commands::Status { device, refresh } => {
            let manager = new_device_manager()?;
            cmd_status(&manager, &device, refresh).await?;
        }

        Commands::HidLogs { file, device } => {
            cmd_hid_logs(file, device.as_deref()).await?;
        }

        Commands::Daemon => {
            let manager = new_device_manager()?;
            cmd_daemon(manager).await?;
        }

        Commands::TestDevice {
            device,
            benchmark,
            verbose,
        } => {
            let manager = new_device_manager()?;
            cmd_test_device(&manager, &device, benchmark, verbose).await?;
        }

        Commands::VerifyPerformance {
            duration,
            effect,
            output,
        } => {
            let manager = new_device_manager()?;
            cmd_verify_performance(&manager, duration, &effect, output).await?;
        }

        Commands::Fuzz { start, end, delay, yes } => {
            use steelseries_gg::devices::fuzz::{FuzzParams, PayloadPattern, fuzz_keyboard_protocol};

            if !yes {
                return Err(Error::InvalidConfig(
                    "fuzzing sends unknown commands to the keyboard, which may change or break it. Nothing was \
                     sent; pass --yes to fuzz"
                        .to_string(),
                ));
            }

            let manager = new_device_manager()?;
            let params = FuzzParams {
                start_cmd: start,
                end_cmd: end,
                delay_ms: delay,
                payload_pattern: PayloadPattern::Zeros, // Default to zeros for now
            };

            fuzz_keyboard_protocol(&manager, params)?;
        }
    }

    // Display HID diagnostic summary if enabled
    if let Some(summary) = with_global_diagnostics(|diag| diag.get_summary()) {
        info!("HID Diagnostic Summary:\n{}", summary);
    }

    Ok(())
}

/// Create a `DeviceManager`, applying the `[device]` control-endpoint override from
/// `config.toml` if one is set. A missing or unparseable config file falls back to
/// auto-detection rather than failing the command, matching prior behavior where device
/// commands never depended on config.toml at all.
pub(crate) fn new_device_manager() -> Result<DeviceManager> {
    let mut manager = DeviceManager::new()?;
    if let Ok(config) = Config::load() {
        manager.set_device_override(config.device);
    }
    Ok(manager)
}

/// All connected devices, deduplicated to one representative per physical device.
///
/// `DeviceManager::devices()` returns every raw HID collection hidapi enumerates — on Windows
/// that is several entries per physical keyboard/headset (see `DeviceManager::devices_by_type`).
/// CLI listings should show one row per physical device, so this unions the deduped lists
/// instead of using `manager.devices()` directly.
pub(crate) fn deduped_devices(manager: &DeviceManager) -> Vec<&DeviceInfo> {
    let mut all = manager.devices_by_type(DeviceType::Keyboard);
    all.extend(manager.devices_by_type(DeviceType::Headset));
    all.extend(manager.devices_by_type(DeviceType::Mouse));
    all.extend(manager.devices_by_type(DeviceType::Unknown));
    all
}

fn cmd_devices(manager: &DeviceManager) -> Result<()> {
    print_device_summary(manager);
    Ok(())
}

/// SteelSeries GG's engine rewrites the whole keyboard about 19 times a second, so any one-shot
/// colour sent while it runs is replaced within a frame or two.
#[cfg(windows)]
fn warn_if_gg_engine_running() {
    use sysinfo::{ProcessesToUpdate, System};

    let Ok(mut sys) = System::new() else {
        return;
    };
    sys.refresh_processes(ProcessesToUpdate::All, true);
    if sys
        .processes_by_name(std::ffi::OsStr::new("SteelSeriesEngine.exe"))
        .next()
        .is_some()
    {
        eprintln!(
            "{}",
            "Warning: SteelSeries GG is running and keeps overwriting the keyboard lighting. \
             Close GG (including its tray icon) for this colour to stay."
                .yellow()
        );
    }
}

#[cfg(not(windows))]
fn warn_if_gg_engine_running() {}

async fn cmd_rgb(manager: &DeviceManager, action: RgbAction) -> Result<()> {
    // Find the first keyboard
    let keyboard_info = manager
        .first_device_of_type(DeviceType::Keyboard)
        .ok_or_else(|| Error::Other("No keyboard found".to_string()))?;

    println!("Using keyboard: {}", keyboard_info.name);
    warn_if_gg_engine_running();

    // Open device state store for persistence
    let state_store = DeviceStateStore::new_async().await?;
    let device_id = DeviceId::from(keyboard_info);

    // Open the keyboard using the abstraction layer
    let mut keyboard = manager.open_keyboard(keyboard_info)?;

    // Initialize the device
    keyboard.initialize()?;

    // Seed cached lighting state (zone colors / static color / brightness) from persisted state
    // so keyboards whose brightness lives inside the color frame preserve colors across CLI calls.
    if let Some(kb_state) = state_store.get(&device_id).and_then(|s| s.keyboard) {
        let static_color = match kb_state.effect {
            Effect::Static { color } => Some(color),
            _ => None,
        };
        keyboard.restore_cached_lighting(kb_state.zone_colors.as_deref(), static_color, kb_state.brightness);
    }

    match action {
        RgbAction::Color { color } => {
            let color = require_color(&color)?;

            println!("Setting color to {}", color);
            keyboard.set_color(color).await?;
            keyboard.apply().await?; // Apply the color change

            // Persist the effect to state store
            state_store.update_keyboard_effect(device_id, Effect::Static { color })?;
            println!("Done!");
            println!(
                "Note: LEDs should now display {} color. Device accepted the command.",
                color
            );
        }

        RgbAction::Zones { colors } => {
            let parsed: Vec<Color> = colors
                .iter()
                .map(|c| require_color(c))
                .collect::<steelseries_gg::Result<Vec<_>>>()?;

            println!("Setting {} zone color(s)", parsed.len());
            keyboard.set_zone_colors(&parsed).await?;
            keyboard.apply().await?;
            state_store.update_keyboard_zone_colors(device_id, parsed)?;
            println!("Done!");
        }

        RgbAction::Brightness { level } => {
            let level = level.min(100);
            println!("Setting brightness to {}%", level);
            keyboard.set_brightness(level).await?;

            // Persist brightness to state store
            state_store.update_keyboard_brightness(device_id, level)?;
            println!("Done!");
        }

        RgbAction::Effect { name, speed } => {
            let name_lower = name.to_ascii_lowercase();
            let effect = match name_lower.as_str() {
                "breathing" => Effect::Breathing {
                    color: Color::PURPLE,
                    speed,
                },
                "spectrum" => Effect::Spectrum { speed },
                "wave" => Effect::Wave {
                    colors: Color::DEFAULT_COLORS.to_vec(),
                    speed,
                    direction: WaveDirection::LeftToRight,
                },
                "off" => Effect::Off,
                _ => Effect::Static { color: Color::WHITE },
            };

            println!("Setting effect: {:?}", effect);
            // Persist effect to state store
            state_store.update_keyboard_effect(device_id, effect.clone())?;
            let Some(keys) = keyboard.direct_frame_keys() else {
                println!("(Note: Animated effects require running as daemon)");
                return Ok(());
            };
            println!(
                "Rendering per key until Ctrl-C (25 fps streaming confirmed on 0x1628; Linux untested); stop the daemon first, both would stream frames"
            );
            let mut controller = RgbController::new(0);
            controller.set_effect(effect);
            let mut ticks = tokio::time::interval(DIRECT_FRAME_INTERVAL);
            let ctrl_c = tokio::signal::ctrl_c();
            tokio::pin!(ctrl_c);
            let mut last_frame = Vec::new();
            loop {
                tokio::select! {
                    stopped = &mut ctrl_c => {
                        stopped?;
                        break;
                    }
                    _ = ticks.tick() => {
                        last_frame = controller.compute_key_colors(keys);
                        keyboard.stream_direct_frame(&last_frame, None).await?;
                    }
                }
            }
            // The board keeps the last frame, so later per-key changes merge onto it.
            keyboard.remember_direct_frame(&last_frame);
            println!("Stopped; the board keeps the last frame (`ssgg rgb release` hands 0x1628 back to its profile)");
        }

        RgbAction::Off => {
            println!("Turning off LEDs");
            keyboard.set_color(Color::BLACK).await?;
            keyboard.apply().await?; // Apply the off state

            // Persist the off state
            state_store.update_keyboard_effect(device_id, Effect::Off)?;
            println!("Done!");
            println!("Note: LEDs should now be off (black/dark). Device accepted the command.");
        }

        RgbAction::Perkey { action } => {
            let writes_frame = matches!(
                action,
                PerKeyAction::SetKey { .. }
                    | PerKeyAction::SetKeys { .. }
                    | PerKeyAction::SetRegion { .. }
                    | PerKeyAction::Clear
            );
            cmd_per_key_rgb(&mut keyboard, action).await?;
            // Only a direct-mode board saves the frame; the daemon resends it at start.
            // shortcut: a failed frame save is only logged, so an older file may be marked; return the save result
            // from `remember_direct_frame` if that is ever seen.
            if writes_frame && keyboard.saved_direct_frame().is_some() {
                state_store.update_keyboard_effect(device_id, Effect::SavedFrame)?;
            }
        }

        RgbAction::Release => {
            keyboard.send_display_command(steelseries_gg::devices::hid_reports::Apex2022DisplayCommand::ClearDirect)?;
            println!("Sent the leave-direct-mode report (confirmed on the Apex Pro TKL 2023 0x1628; Linux untested)");
        }
    }

    Ok(())
}

fn cmd_headset(manager: &DeviceManager, action: HeadsetAction) -> Result<()> {
    let headset_info = manager
        .first_device_of_type(DeviceType::Headset)
        .ok_or_else(|| Error::Other("No supported headset found".to_string()))?;

    println!("Using headset: {}", headset_info.name);
    warn_if_gg_engine_running();

    let mut headset = manager.open_headset(headset_info)?;
    headset.initialize()?;

    if HARDWARE_CONFIRMED.contains(&headset_info.product_id) {
        eprintln!(
            "Confirmed on this model (Linux, 2026-10-25): status (battery, charging, ChatMix), sidetone off and highest, mic \
             volume lowest and highest, auto-off set to 1 minute (off after about a minute idle). Middle levels, \
             other auto-off times and turning auto-off off are [EXPERIMENTAL]."
        );
    } else {
        eprintln!(
            "{}",
            "[EXPERIMENTAL] Headset commands are confirmed on the Arctis Nova 7 Gen 2 (0x227E) only; on this model they come from community forks or GG specs and are untested on hardware.".yellow()
        );
    }

    match action {
        HeadsetAction::Status => {
            let status = headset.status()?;
            let yes_no = |v: Option<bool>| match v {
                Some(true) => "yes".to_string(),
                Some(false) => "no".to_string(),
                None => "unknown".to_string(),
            };
            println!("Connected: {}", yes_no(status.connected));
            println!("Charging:  {}", yes_no(status.charging));
            match status.battery_percent {
                Some(percent) => println!("Battery:   {}%", percent),
                None => println!("Battery:   unknown"),
            }
            match status.chat_mix {
                Some(mix) => println!("ChatMix:   {:+.2} (-1 = game, +1 = chat)", mix),
                None => println!("ChatMix:   unsupported"),
            }
        }
        HeadsetAction::Sidetone { level, persistent } => {
            headset.set_sidetone(level)?;
            println!("Sidetone request sent ({}).", level);
            if persistent {
                save_headset_setting("Sidetone", |config| config.headset.sidetone = Some(level))?;
            }
        }
        HeadsetAction::AutoOff { minutes, persistent } => {
            headset.set_auto_off(minutes)?;
            println!("Auto-off request sent ({} min).", minutes);
            if persistent {
                save_headset_setting("Auto-off", |config| config.headset.auto_off = Some(minutes))?;
            }
        }
        HeadsetAction::MicVolume { level, persistent } => {
            headset.set_mic_volume(level)?;
            println!("Microphone volume request sent ({}).", level);
            if persistent {
                save_headset_setting("Microphone volume", |config| config.headset.mic_volume = Some(level))?;
            }
        }
    }

    Ok(())
}

/// Store one `[headset]` value for the daemon, which re-applies the section whenever the headset powers on.
fn save_headset_setting(what: &str, update: impl FnOnce(&mut Config)) -> Result<()> {
    let mut config = Config::load()?;
    update(&mut config);
    config.save()?;
    println!("{what} saved to config (the daemon re-applies it whenever the headset powers on).");
    Ok(())
}

/// A save to on-board memory is sent only with `--yes`. Checked before any mouse is looked up.
fn require_save_yes(action: &MouseAction) -> Result<()> {
    match action {
        MouseAction::Save { yes: false } => Err(Error::InvalidConfig(
            "saving writes the mouse's running settings to its on-board memory, including the DPI and polling rate \
             sent since it was plugged in; if ssgg sent a colour, the save replaces the lighting effect stored by GG, \
             which ssgg cannot write back. Nothing was sent; pass --yes to save"
                .to_string(),
        )),
        _ => Ok(()),
    }
}

/// On a mouse that keeps a DPI change with no save command (`can_keep_dpi_without_save`, and on a mouse no table
/// knows), a DPI change replaces stored settings that cannot be read back first, so it is sent only with `--yes`.
/// Checked after the mouse is looked up and before anything is sent.
fn require_dpi_yes(action: &MouseAction, protocol: Option<MouseProtocol>) -> Result<()> {
    let keeps_dpi = protocol.is_none_or(|protocol| protocol.can_keep_dpi_without_save());
    match action {
        MouseAction::Dpi { yes: false, .. } if keeps_dpi => Err(Error::InvalidConfig(
            "this mouse may store a DPI change with no save command: a wired Rival 3 Gen 2 keeps it after \
             unplugging, in place of the stages it had, which cannot be read back first (other models untested). \
             Nothing was sent; pass --yes to send it"
                .to_string(),
        )),
        _ => Ok(()),
    }
}

/// `--preset` takes one value and a preset the model table lists. Checked before the `--yes` gate and before the
/// mouse is opened.
fn check_dpi_preset(action: &MouseAction, protocol: Option<MouseProtocol>) -> Result<()> {
    let MouseAction::Dpi {
        values,
        preset: Some(preset),
        ..
    } = action
    else {
        return Ok(());
    };
    if values.len() != 1 {
        return Err(Error::InvalidConfig(
            "--preset takes one DPI value. Nothing was sent".to_string(),
        ));
    }
    let count = protocol.map_or(0, |protocol| protocol.dpi_preset_count());
    if *preset == 0 || *preset > count {
        return Err(Error::InvalidConfig(format!(
            "--preset {preset} is out of range: this mouse has {count} DPI preset(s) that ssgg can set. Nothing was \
             sent"
        )));
    }
    Ok(())
}

fn cmd_mouse(manager: &DeviceManager, action: MouseAction) -> Result<()> {
    require_save_yes(&action)?;
    let mouse_info = manager
        .first_device_of_type(DeviceType::Mouse)
        .ok_or_else(|| Error::Other("No supported mouse found".to_string()))?;

    println!("Using mouse: {}", mouse_info.name);
    let protocol = mouse_protocol_for(mouse_info.product_id);
    // The preset first, so a mouse that cannot take it says so before it asks for --yes.
    check_dpi_preset(&action, protocol)?;
    require_dpi_yes(&action, protocol)?;
    if let Some(protocol) = protocol {
        eprintln!("{}", protocol.notice().yellow());
    }
    warn_if_gg_engine_running();

    let mut mouse = manager.open_mouse(mouse_info)?;
    mouse.initialize()?;

    match action {
        MouseAction::Status => match mouse.battery_level()? {
            Some(percent) => println!("Battery: {}%", percent),
            None => println!("Battery: unknown or not a wireless model"),
        },
        MouseAction::Dpi {
            values,
            preset: Some(preset),
            ..
        } => {
            // `check_dpi_preset` allowed one value and this preset before the mouse was opened.
            let [value] = values.as_slice() else {
                return Err(Error::InvalidConfig(
                    "--preset takes one DPI value. Nothing was sent".to_string(),
                ));
            };
            mouse.set_dpi_preset(preset, *value)?;
            println!("DPI request sent ({value}, preset {preset}).");
        }
        MouseAction::Dpi { values, active, .. } => match values.as_slice() {
            [value] if active == 1 => {
                mouse.set_dpi(*value)?;
                if let Some(preset) = protocol.and_then(|protocol| protocol.dpi_preset()) {
                    println!("DPI request sent ({value}, preset {preset}).");
                } else {
                    println!("DPI request sent ({}).", value);
                }
            }
            _ => {
                let index = active_stage_index(active, values.len())?;
                mouse.set_dpi_stages(&values, index)?;
                let list = values.iter().map(u16::to_string).collect::<Vec<_>>().join(", ");
                println!("DPI stages request sent ({list}; stage {active} active).");
            }
        },
        MouseAction::PollRate { hz } => {
            mouse.set_poll_rate(hz)?;
            println!("Polling rate request sent ({} Hz).", hz);
        }
        MouseAction::Color { color, zone: None } => {
            mouse.set_color(require_color(&color)?)?;
            println!("Colour request sent ({}).", color);
        }
        MouseAction::Color {
            color,
            zone: Some(zone),
        } => {
            let zones = protocol.map_or(0, |protocol| protocol.zone_count());
            mouse.set_zone_color(zone_index(zone, zones)?, require_color(&color)?)?;
            println!("Colour request sent for zone {zone} of {zones} ({color}).");
        }
        MouseAction::Save { .. } => {
            // The capability is checked before anything is sent.
            if !protocol.is_some_and(|protocol| protocol.can_save_settings()) {
                return Err(Error::InvalidConfig(format!(
                    "saving the settings to on-board memory is not supported on {}; nothing was sent",
                    mouse_info.name
                )));
            }
            mouse.save_settings()?;
            println!("Save request sent: the mouse writes its running settings to on-board memory.");
        }
        MouseAction::Info { poll_rate } => {
            println!("Model: {}", mouse_info.name);
            println!("USB id: {:04x}:{:04x}", mouse_info.vendor_id, mouse_info.product_id);
            // Support is checked here, before anything is sent, so a read or write failure below ends the command
            // with an error instead of a printed line.
            if protocol.is_some_and(|protocol| protocol.can_read_firmware()) {
                match mouse.firmware_version()? {
                    Some(version) => println!("Firmware: {version}"),
                    None => println!(
                        "Firmware: no version read (no reply, or a reply without one; `ssgg --debug` logs what came back)"
                    ),
                }
            } else {
                println!(
                    "Firmware: not queried (ssgg queries it only on wired Modern-family mice without a wireless mode)"
                );
            }
            if poll_rate {
                if protocol.is_some_and(|protocol| protocol.can_read_poll_rate()) {
                    match mouse.poll_rate_readback()? {
                        Some(PollRateReadback { reply, hz }) => {
                            match hz {
                                Some(hz) => {
                                    println!("Polling rate (read back, EXPERIMENTAL): {hz} Hz, from this reply:")
                                }
                                None => println!("Polling rate (read back, EXPERIMENTAL): not decoded, the reply:"),
                            }
                            print_report(&reply);
                        }
                        None => println!("Polling rate (read back, EXPERIMENTAL): no reply"),
                    }
                } else {
                    println!(
                        "Polling rate (read back, EXPERIMENTAL): not queried (ssgg queries it only on wired \
                         Modern-family mice without a wireless mode)"
                    );
                }
            }
        }
    }
    if let Some(line) = acknowledgement_line(mouse.last_acknowledgements()) {
        println!("{line}");
    }

    Ok(())
}

/// [EXPERIMENTAL] How many frames of the setting just sent a wired mouse echoed, and their status bytes; `None` when
/// nothing was read (a 2.4 GHz receiver, a driver that reads no echo, such as the Rival 600, or no setting). A missing
/// echo is not an error: the frames were sent. Only status `00` has been seen (a wired Rival 3 Gen 2, in GG's capture
/// and from `ssgg`), so the line reads no success or failure into it.
fn acknowledgement_line(acks: &[SettingAck]) -> Option<String> {
    if acks.is_empty() {
        return None;
    }
    let statuses: Vec<u8> = acks
        .iter()
        .filter_map(|ack| match ack {
            SettingAck::Echoed { status, .. } => Some(*status),
            SettingAck::NoReply => None,
        })
        .collect();
    let (frames, echoed) = (acks.len(), statuses.len());
    let detail = if echoed == 0 {
        " (the setting was sent all the same)".to_string()
    } else {
        let list = statuses
            .iter()
            .map(|status| format!("{status:02x}"))
            .collect::<Vec<_>>()
            .join(" ");
        let unknown = if statuses.iter().any(|status| *status != 0) {
            "; a status other than 00 has no known meaning"
        } else {
            ""
        };
        format!(", status {list}{unknown}")
    };
    Some(format!(
        "Echo from the mouse (EXPERIMENTAL): {echoed} of {frames} frame(s) echoed{detail}."
    ))
}

async fn cmd_remap(action: RemapAction) -> Result<()> {
    let config = Config::load_async().await?;
    let bindings = config.remap.bindings()?;
    let product_id = config.remap.product_id()?;

    match action {
        RemapAction::List => {
            if bindings.is_empty() {
                println!("No bindings configured. Add a [remap.bindings] table to config.toml.");
            }
            print_remap_bindings(&bindings);
            Ok(())
        }
        RemapAction::Run => {
            if bindings.is_empty() {
                return Err(Error::InvalidConfig(
                    "no key bindings configured; add a [remap.bindings] table to config.toml".to_string(),
                ));
            }
            run_remap(bindings, product_id).await
        }
    }
}

fn print_remap_bindings(bindings: &steelseries_gg::input::BindingSet) {
    use steelseries_gg::input::Action;

    for (source, action) in bindings.sorted() {
        let target = match action {
            Action::Key(key) => key.to_string(),
            Action::Combo(keys) => keys.iter().map(|k| k.to_string()).collect::<Vec<_>>().join(" + "),
        };
        println!("  {source} -> {target}");
    }
}

#[cfg(not(all(feature = "remap", target_os = "linux")))]
async fn run_remap(_bindings: steelseries_gg::input::BindingSet, _product_id: Option<u16>) -> Result<()> {
    Err(Error::Other(
        "the key remapper is not available in this build (it needs Linux and the `remap` cargo feature)".to_string(),
    ))
}

#[cfg(all(feature = "remap", target_os = "linux"))]
async fn run_remap(bindings: steelseries_gg::input::BindingSet, product_id: Option<u16>) -> Result<()> {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tokio::signal::unix::{SignalKind, signal};

    eprintln!(
        "{}",
        "[EXPERIMENTAL] The key remapper has not been run against real hardware.".yellow()
    );
    println!("Active bindings:");
    print_remap_bindings(&bindings);
    println!("Escape chord: hold left Ctrl + right Ctrl + left Shift + right Shift for 2 seconds to stop.");
    println!("Press Ctrl-C to stop.");

    let stop = Arc::new(AtomicBool::new(false));
    let worker_stop = Arc::clone(&stop);
    let mut worker =
        tokio::task::spawn_blocking(move || steelseries_gg::input::linux::run(&bindings, product_id, &worker_stop));
    let mut terminate = signal(SignalKind::terminate())?;

    tokio::select! {
        result = &mut worker => return result.map_err(|e| Error::Other(e.to_string()))?,
        _ = tokio::signal::ctrl_c() => {}
        _ = terminate.recv() => {}
    }

    stop.store(true, Ordering::SeqCst);
    worker.await.map_err(|e| Error::Other(e.to_string()))?
}

async fn cmd_per_key_rgb(keyboard: &mut Box<dyn Keyboard>, action: PerKeyAction) -> Result<()> {
    match action {
        PerKeyAction::SetKey { key, color } => {
            // Parse the key name to KeyId
            let key_id = parse_key_name(&key).ok_or_else(|| Error::Other(format!("Unknown key: {}", key)))?;

            // Parse the color
            let color = require_color(&color)?;

            // Check if per-key RGB is supported
            if !keyboard.can_set_per_key_colors() {
                println!("Warning: Per-key RGB not supported on this keyboard");
                println!("Available key mapping: None");
                println!("Falling back to zone-based RGB (setting entire keyboard)");
                keyboard.set_color(color).await?;
                keyboard.apply().await?;
                return Ok(());
            }

            println!("Setting key '{}' to color {}", key, color);
            keyboard.set_key_color(key_id, color).await?;
            keyboard.apply().await?;
            println!("Done!");
        }

        PerKeyAction::SetKeys { keys } => {
            // Parse key-color pairs: "A:red,S:green,D:blue"
            let mut key_colors = Vec::new();
            for pair in keys.split(',') {
                let parts: Vec<&str> = pair.split(':').collect();
                if parts.len() != 2 {
                    return Err(Error::Other(format!("Invalid key:color pair: {}", pair)));
                }

                let key_name = parts[0].trim();
                let color_name = parts[1].trim();

                let key_id =
                    parse_key_name(key_name).ok_or_else(|| Error::Other(format!("Unknown key: {}", key_name)))?;

                let color = require_color(color_name)?;

                key_colors.push((key_id, color));
            }

            if key_colors.is_empty() {
                return Err(Error::Other("No valid key:color pairs found".to_string()));
            }

            // Check if per-key RGB is supported
            if !keyboard.can_set_per_key_colors() {
                println!("Warning: Per-key RGB not supported on this keyboard");
                println!("Falling back to setting first color on entire keyboard");
                keyboard.set_color(key_colors[0].1).await?;
                keyboard.apply().await?;
                return Ok(());
            }

            println!("Setting {} keys to their respective colors", key_colors.len());
            keyboard.set_key_colors(&key_colors).await?;
            keyboard.apply().await?;
            println!("Done!");
        }

        PerKeyAction::SetRegion {
            start_hid,
            count,
            color,
        } => {
            let color = require_color(&color)?;

            println!(
                "Setting {} keys starting from HID code 0x{:02X} to color {}",
                count, start_hid, color
            );

            keyboard.set_key_region(start_hid, count, color).await?;
            keyboard.apply().await?;
            println!("Done!");
        }

        PerKeyAction::Clear => {
            println!("Clearing all per-key RGB (setting all keys to black)");
            keyboard.clear_per_key_rgb().await?;
            keyboard.apply().await?;
            println!("Done!");
        }

        PerKeyAction::TestMatrix { hid_code, color } => {
            let color = require_color(&color)?;

            println!("Testing HID code 0x{:02X} with color {}", hid_code, color);
            let address = KeyAddress::new(hid_code);
            keyboard.set_key_color_direct(address, color).await?;
            keyboard.apply().await?;
            println!("Done! If no key lights up, this HID code might not exist.");
        }

        PerKeyAction::TestPattern { pattern } => {
            let pattern_name = pattern.to_ascii_lowercase();
            match pattern_name.as_str() {
                "rainbow" => {
                    println!("Testing rainbow pattern across keyboard");
                    test_rainbow_pattern(keyboard).await?;
                }
                "checkerboard" => {
                    println!("Testing checkerboard pattern");
                    test_checkerboard_pattern(keyboard).await?;
                }
                "wave" => {
                    println!("Testing wave pattern");
                    test_wave_pattern(keyboard).await?;
                }
                "test" => {
                    println!("Testing basic key positions");
                    test_basic_positions(keyboard).await?;
                }
                _ => {
                    return Err(Error::Other(format!(
                        "Unknown pattern: {}. Available: rainbow, checkerboard, wave, test",
                        pattern
                    )));
                }
            }
            keyboard.apply().await?;
            println!("Pattern applied!");
        }

        PerKeyAction::ShowMapping => {
            if let Some(mapping) = keyboard.get_key_mapping() {
                println!("Key mapping for {}:", mapping.name);
                println!("Layout: {:?}", mapping.layout);

                let stats = mapping.get_stats();
                println!("Statistics: {}", stats);

                // Show some sample key mappings
                let sample_keys = [KeyId::A, KeyId::S, KeyId::D, KeyId::Enter, KeyId::Space, KeyId::Escape];
                println!("\nSample key mappings:");
                for key_id in sample_keys.iter() {
                    if let Some(address) = mapping.get_key_address(*key_id) {
                        println!("  {} -> {}", key_id, address);
                    }
                }

                if mapping.total_keys > 6 {
                    println!("  ... and {} more keys", mapping.total_keys - 6);
                }
            } else {
                println!("No key mapping available for this keyboard");
                println!("Per-key RGB control is not supported");
            }
        }

        PerKeyAction::Status => {
            println!("Per-key RGB Status:");
            let perkey_supported = keyboard.can_set_per_key_colors();
            if perkey_supported {
                println!("Per-key colours: yes (a key mapping exists for this keyboard)");
                println!(
                    "Note: confirmed on the Apex Pro TKL 2023 (0x1628, Windows; Linux untested) and the Apex Pro \
                     (2024) (0x1640, ISO-DE, Linux; ANSI untested); \
                     [EXPERIMENTAL] on other boards, which may ignore the frames and still answer success"
                );
            } else {
                println!("Per-key colours: no");
            }

            if let Some(mapping) = keyboard.get_key_mapping() {
                println!("Key mapping: {} ({:?})", mapping.name, mapping.layout);
                println!("Total keys: {}", mapping.total_keys);
                let stats = mapping.get_stats();
                println!("Matrix utilization: {:.1}%", stats.utilization);
            } else {
                println!("Key mapping: None available");
            }

            println!("Zone count: {}", keyboard.zone_count());
        }
    }

    Ok(())
}

// Helper functions for pattern testing
async fn test_rainbow_pattern(keyboard: &mut Box<dyn Keyboard>) -> Result<()> {
    let colors = Color::RAINBOW_COLORS;

    if keyboard.can_set_per_key_colors() {
        // Use logical key mapping if available
        if let Some(mapping) = keyboard.get_key_mapping() {
            let all_keys = mapping.get_all_keys();
            let mut key_colors = Vec::new();

            for (i, key_id) in all_keys.iter().enumerate() {
                let color = colors[i % colors.len()];
                key_colors.push((*key_id, color));
            }

            keyboard.set_key_colors(&key_colors).await?;
        } else {
            // Fallback to HID code addressing
            let mut direct_colors = Vec::new();
            for hid_code in 0..120u8 {
                let color_idx = hid_code % colors.len() as u8;
                direct_colors.push((KeyAddress::new(hid_code), colors[color_idx as usize]));
            }
            keyboard.set_key_colors_direct(&direct_colors).await?;
        }
    } else {
        // Fallback to zone-based rainbow
        let zone_colors: Vec<Color> = (0..keyboard.zone_count()).map(|i| colors[i % colors.len()]).collect();
        keyboard.set_zone_colors(&zone_colors).await?;
    }

    Ok(())
}

async fn test_checkerboard_pattern(keyboard: &mut Box<dyn Keyboard>) -> Result<()> {
    let mut direct_colors = Vec::new();

    for hid_code in 0..120u8 {
        let color = if hid_code % 2 == 0 { Color::WHITE } else { Color::BLACK };
        direct_colors.push((KeyAddress::new(hid_code), color));
    }

    if keyboard.can_set_per_key_colors() {
        keyboard.set_key_colors_direct(&direct_colors).await?;
    } else {
        println!("Checkerboard pattern requires per-key RGB support");
        keyboard.set_color(Color::WHITE).await?;
    }

    Ok(())
}

async fn test_wave_pattern(keyboard: &mut Box<dyn Keyboard>) -> Result<()> {
    let mut direct_colors = Vec::new();

    for hid_code in 0..120u8 {
        let wave_pos = (hid_code as f32 / 120.0) * 2.0 * std::f32::consts::PI;
        let intensity = ((wave_pos.sin() + 1.0) / 2.0 * 255.0) as u8;
        let color = Color::new(intensity, 0, 255 - intensity);
        direct_colors.push((KeyAddress::new(hid_code), color));
    }

    if keyboard.can_set_per_key_colors() {
        keyboard.set_key_colors_direct(&direct_colors).await?;
    } else {
        println!("Wave pattern requires per-key RGB support");
        keyboard.set_color(Color::PURPLE).await?;
    }

    Ok(())
}

async fn test_basic_positions(keyboard: &mut Box<dyn Keyboard>) -> Result<()> {
    // Test various key positions using HID codes
    let test_positions = [
        (KeyAddress::new(0x29), Color::RED),    // ESC key
        (KeyAddress::new(0x04), Color::GREEN),  // A key
        (KeyAddress::new(0x16), Color::BLUE),   // S key
        (KeyAddress::new(0x2C), Color::YELLOW), // SPACE key
        (KeyAddress::new(0x28), Color::WHITE),  // ENTER key
    ];

    if keyboard.can_set_per_key_colors() {
        keyboard.set_key_colors_direct(&test_positions).await?;
    } else {
        println!("Basic position test requires per-key RGB support");
        keyboard.set_color(Color::WHITE).await?;
    }

    Ok(())
}

async fn cmd_profile(action: ProfileAction) -> Result<()> {
    let mut profile_manager = ProfileManager::new().await?;

    match action {
        ProfileAction::List => {
            let profiles = profile_manager.list();
            if profiles.is_empty() {
                println!("No profiles found.");
            } else {
                println!("Profiles:");
                for name in profiles {
                    println!("  - {}", name);
                }
            }
        }

        ProfileAction::Load { name } => {
            if let Some(profile) = profile_manager.get(&name) {
                println!("Loading profile: {}", profile.name);

                let device_manager = new_device_manager()?;
                let state_store = DeviceStateStore::new_async().await?;

                // Apply keyboard settings if present
                if let Some(ref keyboard_profile) = profile.keyboard {
                    if let Some(keyboard_info) = device_manager.first_device_of_type(DeviceType::Keyboard) {
                        let mut keyboard = device_manager.open_keyboard(keyboard_info)?;
                        let device_id = DeviceId::from(keyboard_info);

                        // Apply brightness
                        keyboard.set_brightness(keyboard_profile.brightness).await?;

                        // Apply effect - for static effects, apply immediately
                        match &keyboard_profile.effect {
                            Effect::Static { color } => {
                                keyboard.set_color(*color).await?;
                            }
                            Effect::Off => {
                                keyboard.set_color(Color::BLACK).await?;
                            }
                            _ => {
                                println!("Note: Animated effects require running as daemon");
                            }
                        }

                        // Persist to state store
                        state_store.update_keyboard(
                            device_id,
                            KeyboardState {
                                effect: keyboard_profile.effect.clone(),
                                brightness: keyboard_profile.brightness,
                                zone_colors: None,
                            },
                        )?;

                        println!("Applied keyboard settings");
                    } else {
                        println!("No keyboard found");
                    }
                }

                println!("Profile loaded!");
            } else {
                println!("Profile not found: {}", name);
            }
        }

        ProfileAction::Save { name } => {
            let mut profile = Profile::new(name.clone());
            let state_store = DeviceStateStore::new_async().await?;
            let device_manager = new_device_manager()?;

            // Capture keyboard settings from state store
            if let Some(keyboard_info) = device_manager.first_device_of_type(DeviceType::Keyboard) {
                let device_id = DeviceId::from(keyboard_info);
                if let Some(device_state) = state_store.get(&device_id)
                    && let Some(ref keyboard_state) = device_state.keyboard
                {
                    profile.keyboard = Some(KeyboardProfile {
                        effect: keyboard_state.effect.clone(),
                        brightness: keyboard_state.brightness,
                    });
                    println!("Captured keyboard settings");
                }
            }

            let saved_profile = profile_manager.set(profile)?;
            println!("Profile saved: {}", saved_profile.name);
        }

        ProfileAction::Delete { name } => {
            profile_manager.delete_async(&name).await?;
            println!("Profile deleted: {}", name);
        }
    }

    Ok(())
}

/// `--rebind`: make the kernel read the new usbhid rate for the SteelSeries interfaces that are already bound.
fn pollrate_rebind(rebind: bool) -> Result<()> {
    if !rebind {
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    {
        let names = steelseries_gg::pollrate::rebind_steelseries_interfaces(std::path::Path::new("/sys"))?;
        if names.is_empty() {
            println!("[EXPERIMENTAL] No SteelSeries usbhid interface to rebind.");
        } else {
            println!(
                "[EXPERIMENTAL] Rebound {} usbhid interface(s): {}",
                names.len(),
                names.join(", ")
            );
        }
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    Err(Error::Other("--rebind is only available on Linux".to_string()))
}

/// `--persistent` on Linux: let the kernel load usbhid with the saved rates from the next boot on.
fn pollrate_write_modprobe(saved: &steelseries_gg::config::PollRateConfig) -> Result<()> {
    #[cfg(target_os = "linux")]
    if let Some(text) = steelseries_gg::pollrate::modprobe_conf(saved.mouse_hz, saved.keyboard_hz)? {
        std::fs::write(steelseries_gg::pollrate::MODPROBE_CONF, text)?;
        println!(
            "[EXPERIMENTAL] Wrote {}: usbhid loads with these rates from the next boot (an initramfs rebuild may be needed).",
            steelseries_gg::pollrate::MODPROBE_CONF
        );
    }
    #[cfg(not(target_os = "linux"))]
    let _ = saved;
    Ok(())
}

async fn cmd_pollrate(action: PollrateAction) -> Result<()> {
    use steelseries_gg::pollrate::{DeviceType, PollRate, get_poll_rate, set_poll_rate};

    match action {
        PollrateAction::Mouse {
            rate,
            persistent,
            rebind,
        } => {
            let poll_rate = PollRate::from_hz(rate)?;

            // Warn about hardware requirements for high poll rates
            if poll_rate.requires_hardware_support() {
                println!("⚠ Warning: {} requires hardware support", poll_rate.description());
                println!("  Your mouse may not support this rate or may ignore the setting.");
                println!();
            }

            set_poll_rate(DeviceType::Mouse, poll_rate).await?;
            println!("Mouse polling rate set to {} Hz", rate);
            pollrate_rebind(rebind)?;

            if persistent {
                let mut config = Config::load_async().await?;
                config.poll_rate.mouse_hz = Some(rate);
                config.save_async().await?;
                println!("Setting saved to config (will apply on daemon startup)");
                pollrate_write_modprobe(&config.poll_rate)?;
            }
        }

        PollrateAction::Keyboard {
            rate,
            persistent,
            rebind,
        } => {
            let poll_rate = PollRate::from_hz(rate)?;

            // Warn about hardware requirements for high poll rates
            if poll_rate.requires_hardware_support() {
                println!("⚠ Warning: {} requires hardware support", poll_rate.description());
                println!("  Your keyboard may not support this rate or may ignore the setting.");
                println!();
            }

            set_poll_rate(DeviceType::Keyboard, poll_rate).await?;
            println!("Keyboard polling rate set to {} Hz", rate);
            pollrate_rebind(rebind)?;

            if persistent {
                let mut config = Config::load_async().await?;
                config.poll_rate.keyboard_hz = Some(rate);
                config.save_async().await?;
                println!("Setting saved to config (will apply on daemon startup)");
                pollrate_write_modprobe(&config.poll_rate)?;
            }
        }

        PollrateAction::Status => {
            fn print_pollrate_result(label: &str, result: steelseries_gg::error::Result<PollRate>) {
                match result {
                    Ok(rate) => println!("  {label}: {} Hz", rate.to_hz()),
                    Err(e) if e.to_string().contains("not supported by this device's HID driver") => {
                        println!("  {label}: unsupported on this driver — {e}");
                    }
                    Err(e) => println!("  {label}: Error: {e}"),
                }
            }

            println!("Current USB Polling Rates:");
            println!();

            print_pollrate_result("Mouse   ", get_poll_rate(DeviceType::Mouse).await);
            print_pollrate_result("Keyboard", get_poll_rate(DeviceType::Keyboard).await);

            println!();
            println!("Note: Changes require root privileges (sudo)");
        }
    }

    Ok(())
}

#[cfg(feature = "audio")]
fn cmd_audio(action: AudioAction) -> Result<()> {
    let mut mixer = AudioMixer::new()?;

    match action {
        AudioAction::Status => {
            println!("Audio Mixer Status:");
            println!();
            for (channel, state) in mixer.all_channels() {
                let mute_str = if state.muted { " (muted)" } else { "" };
                println!(
                    "  {:8} {:3}%{}",
                    channel.to_string(),
                    (state.volume * 100.0) as u8,
                    mute_str
                );
            }
            println!();
            println!("  Chat Mix: {:+.0}%", mixer.chat_mix() * 100.0);
        }

        AudioAction::Volume { channel, level } => {
            let ch = parse_channel(&channel).ok_or_else(|| Error::Other(format!("Invalid channel: {}", channel)))?;

            let volume = normalize_volume(level);
            mixer.set_volume(ch, volume)?;
            println!("{} volume set to {}%", ch, level.min(100));
        }

        AudioAction::Mute { channel, state } => {
            let ch = parse_channel(&channel).ok_or_else(|| Error::Other(format!("Invalid channel: {}", channel)))?;

            let muted = match state {
                Some(s) => {
                    mixer.set_mute(ch, s)?;
                    s
                }
                None => mixer.toggle_mute(ch)?,
            };

            println!("{} {}", ch, if muted { "muted" } else { "unmuted" });
        }

        AudioAction::ChatMix { balance } => {
            let balance = (balance.clamp(-100, 100) as f32) / 100.0;
            mixer.set_chat_mix(balance)?;
            println!("Chat mix set to {:+.0}%", balance * 100.0);
        }
    }

    Ok(())
}

#[cfg(feature = "sonar")]
async fn cmd_sonar(action: SonarAction) -> Result<()> {
    match action {
        SonarAction::Status => {
            println!("Connecting to SteelSeries Sonar...");
            let client = SonarClient::new().await?;
            println!("Connected to Sonar API: {}", client.base_url());
            println!();

            // Get mode
            match client.get_mode().await {
                Ok(mode) => println!("Mode: {:?}", mode),
                Err(e) => println!("Failed to get mode: {}", e),
            }

            // Get classic volumes
            match client.get_classic_volumes().await {
                Ok(volumes) => {
                    println!("\nClassic Mode Volumes:");
                    println!("  Master: {:.0}%", volumes.master * 100.0);
                    println!("  Game:   {:.0}%", volumes.game * 100.0);
                    println!("  Chat:   {:.0}%", volumes.chat * 100.0);
                    println!("  Media:  {:.0}%", volumes.media * 100.0);
                    println!("  Aux:    {:.0}%", volumes.aux * 100.0);
                }
                Err(e) => println!("\nFailed to get classic volumes: {}", e),
            }

            // Get chat mix
            match client.get_chat_mix().await {
                Ok(chat_mix) => println!("\nChat Mix: {:.0}%", chat_mix.value * 100.0),
                Err(e) => println!("\nFailed to get chat mix: {}", e),
            }
        }

        SonarAction::Discover => {
            println!("Discovering Sonar API port...");
            let client = SonarClient::new().await?;
            println!("Sonar API found at: {}", client.base_url());
        }

        SonarAction::Devices => {
            let client = SonarClient::new().await?;
            let devices = client.get_audio_devices().await?;

            println!("Audio Devices:");
            for device in devices {
                println!("  [{}] {} ({})", device.id, device.name, device.device_type);
            }
        }

        SonarAction::Mode => {
            let client = SonarClient::new().await?;
            let mode = client.get_mode().await?;
            println!("Current mode: {:?}", mode);
        }

        SonarAction::Volume { channel, level } => {
            const VALID_CHANNELS: &[&str] = &["master", "game", "chat", "media", "aux"];
            parse_sonar_channel(&channel, VALID_CHANNELS)?;

            let client = SonarClient::new().await?;
            let volume = normalize_volume(level);
            let channel_lower = channel.to_ascii_lowercase();

            match channel_lower.as_str() {
                "master" => client.set_classic_master_volume(volume).await?,
                "game" => client.set_classic_game_volume(volume).await?,
                "chat" => client.set_classic_chat_volume(volume).await?,
                "media" => client.set_classic_media_volume(volume).await?,
                "aux" => client.set_classic_aux_volume(volume).await?,
                _ => unreachable!("Validated by parse_sonar_channel"),
            }

            println!("{} volume set to {}%", channel, level.min(100));
        }

        SonarAction::ChatMix => {
            let client = SonarClient::new().await?;
            let chat_mix = client.get_chat_mix().await?;
            println!("Chat Mix: {:.0}%", chat_mix.value * 100.0);
        }

        SonarAction::Streamer { action } => {
            let client = SonarClient::new().await?;

            match action {
                StreamerAction::Monitoring { channel, level } => {
                    const VALID_CHANNELS: &[&str] = &["master", "game", "chat"];
                    parse_sonar_channel(&channel, VALID_CHANNELS)?;

                    let volume = normalize_volume(level);
                    let channel_lower = channel.to_ascii_lowercase();

                    match channel_lower.as_str() {
                        "master" => client.set_monitoring_master_volume(volume).await?,
                        "game" => client.set_monitoring_game_volume(volume).await?,
                        "chat" => client.set_monitoring_chat_volume(volume).await?,
                        _ => unreachable!("Validated by parse_sonar_channel"),
                    }

                    println!("Monitoring {} volume set to {}%", channel, level.min(100));
                }

                StreamerAction::Streaming { channel, level } => {
                    const VALID_CHANNELS: &[&str] = &["master"];
                    parse_sonar_channel(&channel, VALID_CHANNELS)?;

                    let volume = normalize_volume(level);
                    let channel_lower = channel.to_ascii_lowercase();

                    match channel_lower.as_str() {
                        "master" => client.set_streaming_master_volume(volume).await?,
                        _ => unreachable!("Validated by parse_sonar_channel"),
                    }

                    println!("Streaming {} volume set to {}%", channel, level.min(100));
                }
            }
        }

        SonarAction::Configs => {
            let client = SonarClient::new().await?;
            let configs = client.get_configs().await?;

            println!("Audio Configurations:");
            for config in configs {
                let selected = if config.selected { " (selected)" } else { "" };
                println!("  [{}] {}{}", config.id, config.name, selected);
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mouse_dpi_change_needs_yes_only_where_the_mouse_keeps_it() {
        use steelseries_gg::devices::product_ids::{RIVAL_3_GEN_2, RIVAL_600, RIVAL_600_DOTA_2};
        let dpi = |yes| MouseAction::Dpi {
            values: vec![400, 800],
            active: 1,
            preset: None,
            yes,
        };
        let keeps = mouse_protocol_for(RIVAL_3_GEN_2);
        let err = require_dpi_yes(&dpi(false), keeps).unwrap_err().to_string();
        assert!(err.contains("pass --yes") && err.contains("Nothing was sent"), "{err}");
        assert!(
            require_dpi_yes(&dpi(false), None).is_err(),
            "an unknown mouse needs --yes too"
        );
        assert!(require_dpi_yes(&dpi(true), keeps).is_ok());
        assert!(
            require_dpi_yes(&dpi(false), mouse_protocol_for(RIVAL_600)).is_ok(),
            "a mouse that drops DPI on a replug needs no --yes; its save has its own"
        );
        assert!(
            require_dpi_yes(&dpi(false), mouse_protocol_for(RIVAL_600_DOTA_2)).is_err(),
            "an untested model keeps the confirmation"
        );
        let preset = |values: Vec<u16>, preset, yes| MouseAction::Dpi {
            values,
            active: 1,
            preset: Some(preset),
            yes,
        };
        assert!(
            require_dpi_yes(&preset(vec![800], 2, false), mouse_protocol_for(RIVAL_600_DOTA_2)).is_err(),
            "the --preset form goes through the same gate"
        );
        assert!(
            require_dpi_yes(&preset(vec![800], 2, false), mouse_protocol_for(RIVAL_600)).is_ok(),
            "preset 2 drops a change without a save on the 0x1724, so it needs no --yes"
        );
        let rival = mouse_protocol_for(RIVAL_600);
        assert!(check_dpi_preset(&preset(vec![800], 2, false), rival).is_ok());
        for (values, n, protocol) in [
            (vec![800, 1600], 1, rival),
            (vec![800], 0, rival),
            (vec![800], 3, rival),
            (vec![800], 1, keeps),
            (vec![800], 1, None),
        ] {
            let err = check_dpi_preset(&preset(values, n, true), protocol)
                .unwrap_err()
                .to_string();
            assert!(err.contains("Nothing was sent"), "{err}");
        }
        assert!(
            check_dpi_preset(&dpi(false), keeps).is_ok(),
            "no --preset, nothing to check"
        );
        let err = check_dpi_preset(&preset(vec![800], 1, false), keeps)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("out of range"),
            "the preset error comes first, without --yes: {err}"
        );
        assert!(require_dpi_yes(&MouseAction::PollRate { hz: 125 }, keeps).is_ok());
        assert!(require_save_yes(&MouseAction::Status).is_ok());
        let err = require_save_yes(&MouseAction::Save { yes: false })
            .unwrap_err()
            .to_string();
        assert!(err.contains("pass --yes") && err.contains("Nothing was sent"), "{err}");
        assert!(require_save_yes(&MouseAction::Save { yes: true }).is_ok());
    }

    #[test]
    fn mouse_acknowledgements_are_summarised_per_frame() {
        let echoed = |status| SettingAck::Echoed { opcode: 0x21, status };
        assert_eq!(acknowledgement_line(&[]), None);
        assert_eq!(
            acknowledgement_line(&[echoed(0), echoed(0), echoed(0)]).as_deref(),
            Some("Echo from the mouse (EXPERIMENTAL): 3 of 3 frame(s) echoed, status 00 00 00.")
        );
        assert_eq!(
            acknowledgement_line(&[echoed(0), SettingAck::NoReply, echoed(1)]).as_deref(),
            Some(
                "Echo from the mouse (EXPERIMENTAL): 2 of 3 frame(s) echoed, status 00 01; a status other than 00 has \
                 no known meaning."
            )
        );
        assert_eq!(
            acknowledgement_line(&[SettingAck::NoReply]).as_deref(),
            Some("Echo from the mouse (EXPERIMENTAL): 0 of 1 frame(s) echoed (the setting was sent all the same).")
        );
    }
}
