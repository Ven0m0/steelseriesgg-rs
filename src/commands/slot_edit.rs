//! `[EXPERIMENTAL]` `ssgg onboard slot-edit` and `slot-restore`: rewrite one on-board profile slot of a keyboard
//! whose model row sets `can_edit_profile_slot` (the Apex Pro (2024) `0x1640`) with the legacy transfer. Base remap,
//! first actuation point and Rapid Trigger were confirmed in OpenGG on that board (fw 4.16.8, Windows,
//! 2026-12-05..08); META bindings and the second actuation point come from captures only. None of it has been
//! replayed from `ssgg`.
//!
//! Guards, in order: no SteelSeries process runs, the firmware is the row's, the target is not the running config
//! (which the user names; it is not detected), the slot reads back twice the same with schema `0x000F` and a
//! valid checksum. The read is saved before anything is written; a write is sent only with `--yes` and verified by
//! two matching read-backs.

use std::path::{Path, PathBuf};
use std::time::Duration;

use steelseries_gg::config::Config;
use steelseries_gg::devices::keyboards::Keyboard;
use steelseries_gg::devices::keyboards::apex_pro_2024_profile::{
    MetaTarget, SECOND_POINT_OFF, SlotChange, check_region, ensure_target, plan_slot_edit, slot_of, step_for_mm,
};
use steelseries_gg::devices::keyboards::key_action::KeyAction;
use steelseries_gg::devices::keyboards::models::{KeyboardModel, keyboard_model};
use steelseries_gg::devices::{DeviceManager, DeviceType};
use steelseries_gg::{Error, Result};

use super::gen3_profile::{refuse_while_gg_runs, running_process_names, write_new};
use super::keymap::parse_hid_for;
use crate::cli::{OnboardSlotEditArgs, OnboardSlotRestoreArgs};

/// OpenGG saw a torn read straight after the commit, so the first read-back waits this long.
const VERIFY_SETTLE_MS: u64 = 1000;
/// Read-backs allowed, [`VERIFY_GAP_MS`] apart; two in a row must equal the written image.
const VERIFY_READS: usize = 6;
const VERIFY_GAP_MS: u64 = 250;

/// The firmware the row allows a slot edit on must be the one the keyboard answered.
fn require_firmware(found: Option<&str>, wanted: Option<&str>) -> Result<()> {
    match (found, wanted) {
        (Some(found), Some(wanted)) if found == wanted => Ok(()),
        (_, None) => Err(Error::InvalidConfig(
            "this keyboard's row names no firmware for a slot edit; nothing was sent".to_string(),
        )),
        (found, Some(wanted)) => Err(Error::InvalidConfig(format!(
            "the keyboard answers firmware {}; the slot edit was checked on {wanted} only. Nothing was written",
            found.unwrap_or("(no answer)")
        ))),
    }
}

/// The first connected keyboard whose row allows a slot edit, opened and checked: no SteelSeries process, the
/// row's firmware.
fn open_slot_keyboard(manager: Option<&mut DeviceManager>) -> Result<(Box<dyn Keyboard>, &'static KeyboardModel)> {
    refuse_while_gg_runs(&running_process_names())?;
    let Some(manager) = manager else {
        return Err(Error::Other("the slot edit needs a device".to_string()));
    };
    let info = manager
        .devices_by_type(DeviceType::Keyboard)
        .into_iter()
        .find(|info| keyboard_model(info.product_id).is_some_and(|model| model.can_edit_profile_slot))
        .ok_or_else(|| {
            Error::DeviceNotFound("no keyboard whose profile slots ssgg edits is connected (built for 0x1640)".into())
        })?;
    let model = keyboard_model(info.product_id)
        .ok_or_else(|| Error::DeviceNotFound(format!("{:#06x} has no model row", info.product_id)))?;
    let name = info.name.to_string();
    let mut keyboard = manager.open_keyboard(info)?;
    let firmware = keyboard.profile_slot_firmware()?;
    require_firmware(firmware.as_deref(), model.onboard.and_then(|g| g.slot_edit_firmware))?;
    println!(
        "[EXPERIMENTAL] using {name} ({:#06x}), firmware {}",
        model.product_id,
        firmware.as_deref().unwrap_or("?")
    );
    Ok((keyboard, model))
}

/// A key of the slot table: a key name of the board's key table or `0x<hex>`.
fn parse_key(text: &str, product_id: u16) -> Result<u8> {
    let hid = parse_hid_for(text, product_id)?;
    if slot_of(hid).is_none() {
        return Err(Error::InvalidConfig(format!(
            "{text} (0x{hid:02X}) has no slot in this keyboard's profile"
        )));
    }
    Ok(hid)
}

fn split<'a>(pair: &'a str, form: &str) -> Result<(&'a str, &'a str)> {
    pair.split_once('=')
        .ok_or_else(|| Error::InvalidConfig(format!("{pair}: expected {form}")))
}

fn parse_mm(key: &str, mm: &str) -> Result<(u8, u8)> {
    let value: f32 = mm
        .parse()
        .map_err(|_| Error::InvalidConfig(format!("{key}={mm}: not a distance in mm")))?;
    step_for_mm(value)
}

fn parse_on_off(text: &str) -> Result<bool> {
    match text.to_ascii_lowercase().as_str() {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(Error::InvalidConfig(format!("{text}: expected on or off"))),
    }
}

fn parse_meta_target(text: &str, product_id: u16) -> Result<MetaTarget> {
    if text.eq_ignore_ascii_case("off") {
        return Ok(MetaTarget::Off);
    }
    if text.starts_with("consumer:") {
        return match KeyAction::parse(text)? {
            KeyAction::Consumer(code) => Ok(MetaTarget::Media(code)),
            _ => Err(Error::InvalidConfig(format!("{text}: expected consumer:<hex>"))),
        };
    }
    Ok(MetaTarget::Key(parse_hid_for(text, product_id)?))
}

/// The requested changes, in the order the flags list them.
fn parse_changes(args: &OnboardSlotEditArgs, product_id: u16) -> Result<Vec<SlotChange>> {
    let mut changes = Vec::new();
    for pair in &args.remap {
        let (key, to) = split(pair, "KEY=TO")?;
        changes.push(SlotChange::Remap {
            key: parse_key(key, product_id)?,
            to: parse_hid_for(to, product_id)?,
        });
    }
    for pair in &args.meta {
        let (key, to) = split(pair, "KEY=TO")?;
        changes.push(SlotChange::Meta {
            key: parse_key(key, product_id)?,
            target: parse_meta_target(to, product_id)?,
        });
    }
    for pair in &args.actuation {
        let (key, mm) = split(pair, "KEY=MM")?;
        changes.push(SlotChange::Actuation {
            key: parse_key(key, product_id)?,
            point: parse_mm(key, mm)?,
        });
    }
    for pair in &args.second {
        let (key, mm) = split(pair, "KEY=MM|off")?;
        let point = if mm.eq_ignore_ascii_case("off") {
            SECOND_POINT_OFF
        } else {
            parse_mm(key, mm)?
        };
        changes.push(SlotChange::Second {
            key: parse_key(key, product_id)?,
            point,
        });
    }
    for pair in &args.rapid_trigger {
        let (key, on) = split(pair, "KEY=on|off")?;
        changes.push(SlotChange::RapidTrigger {
            key: parse_key(key, product_id)?,
            on: parse_on_off(on)?,
        });
    }
    if changes.is_empty() {
        return Err(Error::InvalidConfig(
            "nothing to change: pass --remap, --meta, --actuation, --second or --rapid-trigger".to_string(),
        ));
    }
    Ok(changes)
}

/// Two reads of the slot that agree and pass [`check_region`].
fn read_twice(keyboard: &mut dyn Keyboard, slot: u8) -> Result<Vec<u8>> {
    let first = keyboard.read_profile_slot(slot)?;
    let second = keyboard.read_profile_slot(slot)?;
    if first != second {
        return Err(Error::Profile(format!(
            "two reads of config {} differ; nothing was written",
            slot + 1
        )));
    }
    check_region(&first).map_err(|e| Error::Profile(format!("config {}: {e}; nothing was written", slot + 1)))?;
    Ok(first)
}

/// `<data dir>/slot-backups/<pid>-slot<config>-<unix seconds>[-<label>].bin`, never over an existing file.
fn save_backup(product_id: u16, slot: u8, label: &str, region: &[u8]) -> Result<PathBuf> {
    let dir = Config::data_dir()
        .ok_or_else(|| Error::Other("no data directory for the slot backup".to_string()))?
        .join("slot-backups");
    std::fs::create_dir_all(&dir).map_err(|e| Error::Other(format!("create {}: {e}", dir.display())))?;
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let path = dir.join(format!("{product_id:04x}-slot{}-{secs}{label}.bin", slot + 1));
    write_new(&path, region)?;
    Ok(path)
}

/// The product ID and config number in a backup's file name, when it follows [`save_backup`]'s
/// `<pid>-slot<config>-...` pattern; a renamed file gives `None`.
fn backup_origin(path: &Path) -> Option<(u16, u8)> {
    let name = path.file_name()?.to_str()?;
    let (pid, rest) = name.split_once("-slot")?;
    let (config, _) = rest.split_once('-')?;
    let lower_hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    if pid.len() != 4 || !pid.bytes().all(lower_hex) || !config.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((u16::from_str_radix(pid, 16).ok()?, config.parse().ok()?))
}

/// Refuses a backup whose file name records another keyboard or config than the target.
fn check_backup_origin(path: &Path, product_id: u16, slot: u8) -> Result<()> {
    match backup_origin(path) {
        Some((pid, config)) if pid != product_id || config != slot + 1 => Err(Error::InvalidConfig(format!(
            "{} was saved from {pid:04x} config {config}, but the target is {product_id:04x} config {}; nothing was \
             written. Rename the file to restore it there anyway",
            path.display(),
            slot + 1
        ))),
        _ => Ok(()),
    }
}

fn restore_command(slot: u8, active: u8, backup: &Path) -> String {
    format!(
        "ssgg onboard slot-restore --slot {} --active {} --from \"{}\" --yes",
        slot + 1,
        active + 1,
        backup.display()
    )
}

/// Writes `image`, waits, and reads back until two reads in a row equal it; `--activate` deploys only after that.
fn write_and_verify(
    keyboard: &mut dyn Keyboard,
    slot: u8,
    active: u8,
    image: &[u8],
    backup: &Path,
    activate: bool,
) -> Result<()> {
    let recovery = |cause: Error| {
        Error::DeviceCommunication(format!(
            "{cause}. The slot may be damaged; restore it with: {}",
            restore_command(slot, active, backup)
        ))
    };
    let stats = keyboard.write_profile_slot(slot, image).map_err(recovery)?;
    println!(
        "wrote config {}: {} frames, {} bytes, {} answers",
        slot + 1,
        stats.frames_sent,
        stats.bytes_written,
        stats.acks
    );
    std::thread::sleep(Duration::from_millis(VERIFY_SETTLE_MS));
    let mut matches_in_a_row = 0;
    for attempt in 0..VERIFY_READS {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(VERIFY_GAP_MS));
        }
        match keyboard.read_profile_slot(slot) {
            Ok(back) if back == image => matches_in_a_row += 1,
            Ok(_) => matches_in_a_row = 0,
            Err(e) => {
                tracing::debug!("slot read-back {attempt}: {e}");
                matches_in_a_row = 0;
            }
        }
        if matches_in_a_row == 2 {
            break;
        }
    }
    if matches_in_a_row < 2 {
        return Err(recovery(Error::Profile(format!(
            "config {} did not read back as written twice in a row within {VERIFY_READS} reads",
            slot + 1
        ))));
    }
    println!("verified: two read-backs equal the written image");
    if activate {
        keyboard.deploy_profile_slot(slot)?;
        println!("the keyboard now runs config {}", slot + 1);
    }
    Ok(())
}

pub(crate) fn cmd_slot_edit(manager: Option<&mut DeviceManager>, args: &OnboardSlotEditArgs) -> Result<()> {
    let (slot, active) = (args.slot - 1, args.active - 1);
    ensure_target(slot, active)?;
    let (mut keyboard, model) = open_slot_keyboard(manager)?;
    let changes = parse_changes(args, model.product_id)?;
    let original = read_twice(keyboard.as_mut(), slot)?;
    let backup = save_backup(model.product_id, slot, "", &original)?;
    println!(
        "config {} read twice (identical) and saved to {}",
        args.slot,
        backup.display()
    );
    println!("restore it with: {}", restore_command(slot, active, &backup));

    let plan = plan_slot_edit(&original, &changes)?;
    println!(
        "[EXPERIMENTAL] plan for config {} ({} changes):",
        args.slot,
        plan.entries.len()
    );
    for entry in &plan.entries {
        println!("  {}", entry.line());
    }
    if args.dry_run {
        println!("dry run: nothing was written");
        return Ok(());
    }
    if !args.yes {
        return Err(Error::InvalidConfig(
            "the slot edit rewrites the slot's stored profile; nothing was written. Pass --yes to write it".to_string(),
        ));
    }
    write_and_verify(keyboard.as_mut(), slot, active, &plan.image, &backup, args.activate)
}

pub(crate) fn cmd_slot_restore(manager: Option<&mut DeviceManager>, args: &OnboardSlotRestoreArgs) -> Result<()> {
    let (slot, active) = (args.slot - 1, args.active - 1);
    ensure_target(slot, active)?;
    let image = std::fs::read(&args.from).map_err(|e| Error::Other(format!("read {}: {e}", args.from.display())))?;
    check_region(&image).map_err(|e| Error::Profile(format!("{}: {e}", args.from.display())))?;
    if !args.yes {
        return Err(Error::InvalidConfig(
            "a restore rewrites the slot's stored profile; nothing was sent. Pass --yes to write it".to_string(),
        ));
    }
    let (mut keyboard, model) = open_slot_keyboard(manager)?;
    check_backup_origin(&args.from, model.product_id, slot)?;
    // The slot about to be overwritten is saved as it reads, valid or not.
    let current = keyboard.read_profile_slot(slot)?;
    let saved = save_backup(model.product_id, slot, "-before-restore", &current)?;
    println!("config {} as it was saved to {}", args.slot, saved.display());
    write_and_verify(keyboard.as_mut(), slot, active, &image, &args.from, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_rows_firmware_is_accepted() {
        assert!(require_firmware(Some("4.16.8"), Some("4.16.8")).is_ok());
        assert!(require_firmware(Some("4.16.9"), Some("4.16.8")).is_err());
        assert!(require_firmware(None, Some("4.16.8")).is_err());
        assert!(require_firmware(Some("4.16.8"), None).is_err());
    }

    #[test]
    fn change_values_parse() {
        assert_eq!(parse_mm("A", "1.8").ok(), Some((46, 42)));
        assert!(parse_mm("A", "x").is_err());
        assert_eq!(parse_on_off("ON").ok(), Some(true));
        assert!(parse_on_off("maybe").is_err());
        let pid = steelseries_gg::devices::product_ids::APEX_PRO_2024;
        assert_eq!(parse_meta_target("off", pid).ok(), Some(MetaTarget::Off));
        assert_eq!(
            parse_meta_target("consumer:cd", pid).ok(),
            Some(MetaTarget::Media(0xCD))
        );
        assert_eq!(parse_meta_target("0x46", pid).ok(), Some(MetaTarget::Key(0x46)));
        assert_eq!(parse_key("0xE5", pid).ok(), Some(0xE5));
        assert_eq!(
            parse_key("CAPSLOCK", pid).ok(),
            Some(0x39),
            "the README example names resolve"
        );
        assert_eq!(parse_hid_for("ESCAPE", pid).ok(), Some(0x29));
        assert_eq!(parse_key("W", pid).ok(), Some(0x1A));
        assert!(parse_key("0xFF", pid).is_err(), "no slot holds 0xFF");
    }

    #[test]
    fn a_backup_named_for_another_keyboard_or_config_is_refused() {
        let named = |name: &str| PathBuf::from("backups").join(name);
        assert_eq!(backup_origin(&named("1640-slot2-1765400000.bin")), Some((0x1640, 2)));
        assert!(check_backup_origin(&named("1640-slot2-1765400000.bin"), 0x1640, 1).is_ok());
        assert!(check_backup_origin(&named("1640-slot2-1765400000-before-restore.bin"), 0x1640, 1).is_ok());
        assert!(check_backup_origin(&named("1640-slot2-1765400000.bin"), 0x1640, 2).is_err());
        assert!(check_backup_origin(&named("1628-slot2-1765400000.bin"), 0x1640, 1).is_err());
        assert!(
            check_backup_origin(&named("my-backup.bin"), 0x1628, 4).is_ok(),
            "a renamed file is accepted"
        );
        assert_eq!(backup_origin(&named("1640-slot2.bin")), None);
    }

    #[test]
    fn the_restore_command_names_config_numbers() {
        let line = restore_command(1, 4, Path::new("b.bin"));
        assert_eq!(
            line,
            "ssgg onboard slot-restore --slot 2 --active 5 --from \"b.bin\" --yes"
        );
    }

    fn edit_args() -> OnboardSlotEditArgs {
        OnboardSlotEditArgs {
            slot: 2,
            active: 1,
            remap: vec![],
            meta: vec![],
            actuation: vec![],
            second: vec![],
            rapid_trigger: vec![],
            yes: false,
            activate: false,
            dry_run: true,
        }
    }

    #[test]
    fn parse_changes_builds_every_kind_in_flag_order() {
        let pid = steelseries_gg::devices::product_ids::APEX_PRO_2024;
        let args = OnboardSlotEditArgs {
            remap: vec!["CAPSLOCK=ESCAPE".to_string()],
            meta: vec!["W=consumer:cd".to_string()],
            actuation: vec!["A=1.8".to_string()],
            second: vec!["A=off".to_string(), "W=1.8".to_string()],
            rapid_trigger: vec!["W=on".to_string()],
            ..edit_args()
        };
        assert_eq!(
            parse_changes(&args, pid).ok(),
            Some(vec![
                SlotChange::Remap { key: 0x39, to: 0x29 },
                SlotChange::Meta {
                    key: 0x1A,
                    target: MetaTarget::Media(0xCD)
                },
                SlotChange::Actuation {
                    key: 0x04,
                    point: (46, 42)
                },
                SlotChange::Second {
                    key: 0x04,
                    point: SECOND_POINT_OFF
                },
                SlotChange::Second {
                    key: 0x1A,
                    point: (46, 42)
                },
                SlotChange::RapidTrigger { key: 0x1A, on: true },
            ])
        );
    }

    #[test]
    fn parse_changes_refuses_empty_and_malformed_flags() {
        let pid = steelseries_gg::devices::product_ids::APEX_PRO_2024;
        let bad = |args: OnboardSlotEditArgs| parse_changes(&args, pid).is_err();
        assert!(bad(edit_args()), "no flag at all");
        assert!(bad(OnboardSlotEditArgs {
            remap: vec!["CAPSLOCK".to_string()],
            ..edit_args()
        }));
        assert!(bad(OnboardSlotEditArgs {
            remap: vec!["CAPSLOCK=NOSUCHKEY".to_string()],
            ..edit_args()
        }));
        assert!(bad(OnboardSlotEditArgs {
            meta: vec!["W=consumer:zz".to_string()],
            ..edit_args()
        }));
        assert!(bad(OnboardSlotEditArgs {
            actuation: vec!["A=9.9".to_string()],
            ..edit_args()
        }));
        assert!(bad(OnboardSlotEditArgs {
            second: vec!["A=far".to_string()],
            ..edit_args()
        }));
        assert!(bad(OnboardSlotEditArgs {
            rapid_trigger: vec!["W=maybe".to_string()],
            ..edit_args()
        }));
        assert!(bad(OnboardSlotEditArgs {
            actuation: vec!["0xFF=1.0".to_string()],
            ..edit_args()
        }));
    }
}
