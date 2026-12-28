//! Keyboard tab API: read an on-board profile slot, write one through the gated `ssgg onboard gen3-write`, and set
//! actuation live. Only layer 0 at 0.1 mm on every key is confirmed (`0x1628`, 2026-10-25); per-key frames, other
//! distances and layer 2 are `[EXPERIMENTAL]`, and so is the profile write, which is not yet replayed from ssgg on
//! hardware (`.claude/rules/experimental-protocol.md`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;

use super::{GuiState, KeyboardHandle, NO_KEYBOARD, authorized, error_response, run_cli, ssgg_exe, stop_effect};
use crate::config::Config;
use crate::devices::hid_reports::HallLayer;
use crate::devices::keyboards::apex_pro_tkl_2023::{WIRED_2023_PROFILE_SLOTS, full_actuation_setting};
use crate::devices::keyboards::apex_pro_tkl_2023_profile_codec::Gen3Profile;
use crate::devices::keyboards::model_caps::{ModelCaps, model_caps};

/// The profile tables hold 70 analog slots; slot `i` is key `WIRED_2023_PROFILE_SLOTS[i]`, the last two unused.
const PROFILE_SLOTS: usize = 70;
/// A profile write erases the slot before it writes it: never kill it on a clock.
const WRITE_TIMEOUT: Duration = Duration::from_secs(600);
const NO_PROFILES: &str = "this keyboard has no on-board profile the editor can read";
const NO_PROFILE_WRITE: &str = "ssgg cannot write this keyboard's on-board profiles";
const NO_LIVE_ACTUATION: &str = "this keyboard takes no live actuation setting";
const NOT_CONFIRMED: &str = "Nothing was sent: confirm the write to replace the slot";
const BUSY: &str = "the keyboard is busy: a profile write is running";
const STALE: &str = "the slot changed since you read it; read it again";

#[derive(Deserialize)]
pub(super) struct ProfileBody {
    slot: u8,
    profile: serde_json::Value,
    /// The slot as the page read it: the write is refused when the board holds something else now.
    #[serde(default)]
    original: serde_json::Value,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
pub(super) struct ActuationBody {
    layer: u8,
    /// Tenths of a mm by HID usage (decimal), for every analog key.
    #[serde(default)]
    keys: BTreeMap<u8, u8>,
    /// Tenths of a mm for every analog key.
    all: Option<u8>,
}

/// Marks the keyboard busy for a profile write and clears the mark when dropped, on every exit path.
pub(super) struct WriteGuard<'a>(&'a AtomicBool);

impl<'a> WriteGuard<'a> {
    /// `None` when a write already holds the mark.
    pub(super) fn claim(flag: &'a AtomicBool) -> Option<Self> {
        flag.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Self(flag))
    }
}

impl Drop for WriteGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// The 409 a keyboard or lighting call answers while a profile write runs.
pub(super) fn busy(state: &GuiState) -> Option<Response> {
    state
        .writing
        .load(Ordering::Acquire)
        .then(|| error_response(StatusCode::CONFLICT, BUSY))
}

/// HID usage of each profile slot, 0 for the unused ones; empty when the model table lists other analog keys than
/// the profile layout this module reads.
fn analog_hids(caps: &ModelCaps) -> Vec<u8> {
    let mut sorted = WIRED_2023_PROFILE_SLOTS.to_vec();
    sorted.sort_unstable();
    if sorted != caps.analog_keys {
        return Vec::new();
    }
    let mut hids = WIRED_2023_PROFILE_SLOTS.to_vec();
    hids.resize(PROFILE_SLOTS, 0);
    hids
}

/// The keyboard and its model table row, or the reply that refuses the call.
fn keyboard_caps(state: &GuiState) -> Result<(&KeyboardHandle, &'static ModelCaps), Response> {
    let keyboard = state
        .keyboard
        .as_ref()
        .ok_or_else(|| error_response(StatusCode::SERVICE_UNAVAILABLE, NO_KEYBOARD))?;
    let product_id = keyboard.device.lock().info().product_id;
    let caps = model_caps(product_id).ok_or_else(|| error_response(StatusCode::BAD_REQUEST, NO_PROFILES))?;
    Ok((keyboard, caps))
}

/// Whether the editor may read this keyboard's slots.
fn can_read(caps: &ModelCaps) -> bool {
    caps.can_run_gen3_commands && caps.can_read_profile && !analog_hids(caps).is_empty()
}

fn check_slot(slot: u8) -> Result<(), Response> {
    if slot > 4 {
        return Err(error_response(StatusCode::BAD_REQUEST, "slot must be 0-4"));
    }
    Ok(())
}

/// What the Keyboard tab may offer: the page shows only what these allow.
pub(super) async fn info(State(state): State<Arc<GuiState>>, headers: HeaderMap) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let caps = match keyboard_caps(&state) {
        Ok((_, caps)) => caps,
        Err(reply) => return reply,
    };
    Json(serde_json::json!({
        "capabilities": {
            "can_run_gen3_commands": caps.can_run_gen3_commands,
            "can_read_profile": can_read(caps),
            "can_write_profile": can_read(caps) && caps.can_write_profile,
            "can_set_actuation_live": caps.can_set_actuation_live,
        },
        "analog_hids": analog_hids(caps),
    }))
    .into_response()
}

/// Read and decode one slot on the blocking pool, under the keyboard lock.
fn read_slot(state: &GuiState, slot: u8) -> crate::Result<Gen3Profile> {
    let keyboard = state
        .keyboard
        .as_ref()
        .ok_or_else(|| crate::Error::DeviceNotFound(NO_KEYBOARD.to_string()))?;
    let read = keyboard.device.lock().read_gen3_profile(slot)?;
    if !read.checksum_ok() {
        return Err(crate::Error::DeviceCommunication(format!(
            "slot {slot} read back with a wrong checksum: another program may have talked to the keyboard during the read (close SteelSeries GG); read it again"
        )));
    }
    Gen3Profile::decode(&read.data)
}

/// Read and decode one on-board profile slot.
pub(super) async fn read_profile(State(state): State<Arc<GuiState>>, headers: HeaderMap, uri: Uri) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if let Some(reply) = busy(&state) {
        return reply;
    }
    // `?slot=N`, read by hand: the crate builds axum without its query extractor.
    let slot = uri
        .query()
        .and_then(|q| q.split('&').find_map(|pair| pair.strip_prefix("slot=")))
        .and_then(|text| text.parse::<u8>().ok())
        .unwrap_or(u8::MAX);
    if let Err(reply) = check_slot(slot) {
        return reply;
    }
    match keyboard_caps(&state) {
        Ok((_, caps)) if can_read(caps) => {}
        Ok(_) => return error_response(StatusCode::BAD_REQUEST, NO_PROFILES),
        Err(reply) => return reply,
    }
    let task_state = Arc::clone(&state);
    match tokio::task::spawn_blocking(move || read_slot(&task_state, slot)).await {
        Ok(Ok(profile)) => Json(serde_json::json!({ "slot": slot, "profile": profile })).into_response(),
        Ok(Err(e)) => error_response(StatusCode::BAD_GATEWAY, e.to_string()),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, format!("profile read failed: {e}")),
    }
}

/// A profile JSON from the page, checked the way `gen3-write` loads it, as the text it writes.
fn profile_text(value: serde_json::Value) -> Result<String, String> {
    let profile = serde_json::from_value::<Gen3Profile>(value).map_err(|e| format!("profile JSON: {e}"))?;
    profile.encode().map_err(|e| e.to_string())?;
    profile.to_json().map_err(|e| e.to_string())
}

fn remove_temp(path: &Path) {
    if let Err(e) = std::fs::remove_file(path) {
        tracing::warn!("could not delete {}: {e}", path.display());
    }
}

enum WriteOutcome {
    Stale,
    Ran(serde_json::Value),
}

/// Re-read the slot, refuse when it is not what the page read, then run the gated CLI write.
fn write_slot(
    state: &GuiState,
    exe: &Path,
    dir: &Path,
    slot: u8,
    original: &str,
    text: &str,
    backup: &Path,
) -> crate::Result<WriteOutcome> {
    if read_slot(state, slot)?.to_json()? != original {
        return Ok(WriteOutcome::Stale);
    }
    std::fs::create_dir_all(dir)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let path = dir.join(format!("gui-gen3-write-{stamp}.json"));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&path)?;
    if let Err(e) = std::io::Write::write_all(&mut file, text.as_bytes()) {
        drop(file);
        remove_temp(&path);
        return Err(e.into());
    }
    drop(file);
    let args: Vec<String> = [
        "onboard",
        "gen3-write",
        "--slot",
        &slot.to_string(),
        "--from",
        &path.display().to_string(),
        "--backup-dir",
        &backup.display().to_string(),
        "--yes",
    ]
    .iter()
    .map(|s| (*s).to_string())
    .collect();
    let result = run_cli(exe, &args, WRITE_TIMEOUT);
    remove_temp(&path);
    Ok(WriteOutcome::Ran(result?))
}

/// [EXPERIMENTAL] Write one slot through `ssgg onboard gen3-write --yes`, which keeps every gate of the CLI
/// (no SteelSeries process running, a backup of all five slots, a lossless re-encode of the target slot).
pub(super) async fn write_profile(
    State(state): State<Arc<GuiState>>,
    headers: HeaderMap,
    Json(body): Json<ProfileBody>,
) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !body.confirm {
        return error_response(StatusCode::BAD_REQUEST, NOT_CONFIRMED);
    }
    if let Err(reply) = check_slot(body.slot) {
        return reply;
    }
    match keyboard_caps(&state) {
        Ok((_, caps)) if can_read(caps) && caps.can_write_profile => {}
        Ok(_) => return error_response(StatusCode::BAD_REQUEST, NO_PROFILE_WRITE),
        Err(reply) => return reply,
    }
    let (text, original) = match (profile_text(body.profile), profile_text(body.original)) {
        (Ok(text), Ok(original)) => (text, original),
        (Err(message), _) | (_, Err(message)) => return error_response(StatusCode::BAD_REQUEST, message),
    };
    let Some(exe) = ssgg_exe() else {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, "the ssgg binary was not found");
    };
    let Some(dir) = Config::config_dir() else {
        return error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "no config directory for the profile file",
        );
    };
    let Some(_writing) = WriteGuard::claim(&state.writing) else {
        return error_response(StatusCode::CONFLICT, BUSY);
    };
    let mut running = state.lighting.lock().await;
    let effect_stopped = running.is_some();
    stop_effect(&mut running).await;
    let slot = body.slot;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let backup: PathBuf = dir.join("gen3-backups").join(format!("gui-{slot}-{stamp}"));
    let task_state = Arc::clone(&state);
    let task_backup = backup.clone();
    let outcome =
        tokio::task::spawn_blocking(move || write_slot(&task_state, &exe, &dir, slot, &original, &text, &task_backup))
            .await;
    drop(running);
    match outcome {
        Ok(Ok(WriteOutcome::Ran(mut result))) => {
            result["effect_stopped"] = effect_stopped.into();
            result["backup"] = backup.display().to_string().into();
            if result["ok"] != true {
                result["restore"] = format!(
                    "ssgg onboard gen3-restore --from {} --slot {slot} --yes",
                    backup.display()
                )
                .into();
            }
            Json(result).into_response()
        }
        Ok(Ok(WriteOutcome::Stale)) => error_response(StatusCode::CONFLICT, STALE),
        Ok(Err(e)) => error_response(StatusCode::BAD_GATEWAY, e.to_string()),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, format!("write task failed: {e}")),
    }
}

/// The live frame a request asks for, or the reason it is refused. Only layer 0 is offered, and only a frame for
/// every analog key: no saved frame is merged.
fn actuation_changes(body: &ActuationBody, analog_keys: &[u8]) -> Result<Vec<(u8, u8)>, String> {
    if body.layer != 0 {
        return Err(format!("only layer 0 is offered, not {}", body.layer));
    }
    let in_range = |tenths: u8| (1..=40).contains(&tenths);
    if let Some(tenths) = body.all {
        if !in_range(tenths) || !body.keys.is_empty() {
            return Err("all takes 1-40 tenths of a mm, without keys".to_string());
        }
        return Ok(analog_keys.iter().map(|&hid| (hid, tenths)).collect());
    }
    for (&hid, &tenths) in &body.keys {
        if !analog_keys.contains(&hid) {
            return Err(format!("HID usage {hid:#04x} has no analog switch on this board"));
        }
        if !in_range(tenths) {
            return Err(format!("HID usage {hid:#04x}: actuation must be 1-40 tenths of a mm"));
        }
    }
    if body.keys.len() != analog_keys.len() {
        return Err(format!("send all {} analog keys", analog_keys.len()));
    }
    Ok(body.keys.iter().map(|(&hid, &tenths)| (hid, tenths)).collect())
}

/// [EXPERIMENTAL] Set actuation live (`38 61`, layer 0) as one frame for every analog key.
pub(super) async fn actuation(
    State(state): State<Arc<GuiState>>,
    headers: HeaderMap,
    Json(body): Json<ActuationBody>,
) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if let Some(reply) = busy(&state) {
        return reply;
    }
    let (analog_keys, table) = match keyboard_caps(&state) {
        Ok((_, caps)) if caps.can_set_actuation_live && !caps.analog_keys.is_empty() => match caps.actuation_points {
            Some(table) => (caps.analog_keys, table),
            None => return error_response(StatusCode::BAD_REQUEST, NO_LIVE_ACTUATION),
        },
        Ok(_) => return error_response(StatusCode::BAD_REQUEST, NO_LIVE_ACTUATION),
        Err(reply) => return reply,
    };
    let setting = match actuation_changes(&body, analog_keys)
        .and_then(|changes| full_actuation_setting(HallLayer::Primary, &changes, table).map_err(|e| e.to_string()))
    {
        Ok(setting) => setting,
        Err(message) => return error_response(StatusCode::BAD_REQUEST, message),
    };
    let task_state = Arc::clone(&state);
    let outcome = tokio::task::spawn_blocking(move || -> crate::Result<()> {
        let keyboard = task_state
            .keyboard
            .as_ref()
            .ok_or_else(|| crate::Error::DeviceNotFound(NO_KEYBOARD.to_string()))?;
        keyboard.device.lock().send_analog_setting(&setting).map(drop)
    })
    .await;
    match outcome {
        Ok(Ok(())) => Json(serde_json::json!({ "ok": true })).into_response(),
        Ok(Err(e)) => error_response(StatusCode::BAD_GATEWAY, e.to_string()),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, format!("actuation task failed: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_write_mark_is_held_once_and_cleared_when_dropped() {
        let flag = AtomicBool::new(false);
        let first = WriteGuard::claim(&flag);
        assert!(first.is_some());
        assert!(WriteGuard::claim(&flag).is_none(), "a second write is busy");
        drop(first);
        assert!(!flag.load(Ordering::Acquire));
        assert!(WriteGuard::claim(&flag).is_some());
    }
}
