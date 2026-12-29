//! `[EXPERIMENTAL]` OLED page API: show one picture on the open keyboard's screen now, save a picture or animation
//! for the daemon (`[oled] mode = "image"`), or hand the screen back to the firmware. Frames are row-major, 640
//! bytes each, sent as hex. The monitor route renders one statistics page for the page's preview. Untested on
//! hardware.

use std::sync::Arc;

use axum::Json;
use axum::extract::{RawQuery, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;

use super::{GuiState, NO_KEYBOARD, authorized, error_response, keyboard::busy};
use crate::config::{Config, OledConfig, OledMode, OledPage};
use crate::devices::hid_reports::Apex2022DisplayCommand;
use crate::devices::keyboards::models::keyboard_model;
use crate::devices::keyboards::oled::{ANIMATION_FILE, OLED_FRAME_LEN, animation_frames};
use crate::stats::{self, MonitorPage, StatsCollector};

const NO_SCREEN: &str = "this keyboard has no OLED screen in ssgg";

#[derive(Deserialize)]
pub(super) struct ShowBody {
    /// One frame, 1280 hex digits.
    frame: String,
}

#[derive(Deserialize)]
pub(super) struct AnimationBody {
    /// 1 to 600 frames back to back, 1280 hex digits each.
    frames: String,
}

fn decode_hex(text: &str) -> Result<Vec<u8>, String> {
    let digits = text.as_bytes();
    if !digits.len().is_multiple_of(2) {
        return Err("hex has an odd number of digits".to_string());
    }
    digits
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            // `from_str_radix` alone would take a leading `+`.
            std::str::from_utf8(pair)
                .ok()
                .filter(|pair| pair.bytes().all(|b| b.is_ascii_hexdigit()))
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
                .ok_or_else(|| "frames must be hex".to_string())
        })
        .collect()
}

/// Send one display command to the open keyboard, if its model has a screen.
async fn display(state: Arc<GuiState>, frame: Option<[u8; OLED_FRAME_LEN]>) -> Response {
    if let Some(reply) = busy(&state) {
        return reply;
    }
    let task_state = Arc::clone(&state);
    let outcome = tokio::task::spawn_blocking(move || -> Result<(), (StatusCode, String)> {
        let keyboard = task_state
            .keyboard
            .as_ref()
            .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, NO_KEYBOARD.to_string()))?;
        let mut device = keyboard.device.lock();
        if keyboard_model(device.info().product_id)
            .and_then(|model| model.screen)
            .is_none()
        {
            return Err((StatusCode::BAD_REQUEST, NO_SCREEN.to_string()));
        }
        let command = frame
            .as_ref()
            .map_or(Apex2022DisplayCommand::OledReset, Apex2022DisplayCommand::Oled);
        device
            .send_display_command(command)
            .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))
    })
    .await;
    match outcome {
        Ok(Ok(())) => Json(serde_json::json!({ "ok": true })).into_response(),
        Ok(Err((status, message))) => error_response(status, message),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, format!("OLED task failed: {e}")),
    }
}

pub(super) async fn show(
    State(state): State<Arc<GuiState>>,
    headers: HeaderMap,
    Json(body): Json<ShowBody>,
) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let frame = decode_hex(&body.frame).and_then(|bytes| {
        <[u8; OLED_FRAME_LEN]>::try_from(bytes.as_slice()).map_err(|_| format!("a frame is {OLED_FRAME_LEN} bytes"))
    });
    match frame {
        Ok(frame) => display(state, Some(frame)).await,
        Err(message) => error_response(StatusCode::BAD_REQUEST, message),
    }
}

/// The picture the daemon's monitor would draw now, for the page's preview. Needs no keyboard.
pub(super) async fn monitor(
    State(state): State<Arc<GuiState>>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    // `?page=auto|cpu|gpu|ram|temp`; `auto` cycles by the clock, as the daemon's monitor does.
    let page = query
        .as_deref()
        .unwrap_or_default()
        .split('&')
        .find_map(|pair| pair.strip_prefix("page="));
    let page = match page.map_or(Some(OledPage::Auto), OledPage::parse) {
        Some(page) => page,
        None => return error_response(StatusCode::BAD_REQUEST, "page must be auto, cpu, gpu, ram or temp"),
    };
    let switch_secs = Config::load_async()
        .await
        .map_or(OledConfig::default().switch_secs, |config| config.oled.switch_secs);
    let outcome = tokio::task::spawn_blocking(move || -> Result<String, String> {
        let snapshot = {
            let mut collector = state.stats.lock();
            if collector.is_none() {
                *collector = Some(StatsCollector::new().map_err(|e| e.to_string())?);
            }
            collector.as_mut().map(StatsCollector::snapshot).unwrap_or_default()
        };
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        let page = MonitorPage::at(page, secs / switch_secs.max(1));
        Ok(encode_hex(&stats::render(page, &snapshot)))
    })
    .await;
    match outcome {
        Ok(Ok(frame)) => Json(serde_json::json!({ "frame": frame })).into_response(),
        Ok(Err(message)) => error_response(StatusCode::INTERNAL_SERVER_ERROR, message),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, format!("monitor task failed: {e}")),
    }
}

fn encode_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
}

pub(super) async fn reset(State(state): State<Arc<GuiState>>, headers: HeaderMap) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    display(state, None).await
}

/// Save the frames for the daemon and set `[oled] mode = "image"`; a running daemon shows them within seconds.
pub(super) async fn animation(
    State(state): State<Arc<GuiState>>,
    headers: HeaderMap,
    Json(body): Json<AnimationBody>,
) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let bytes = match decode_hex(&body.frames).and_then(|bytes| {
        animation_frames(&bytes)
            .map(|frames| (bytes, frames.len()))
            .map_err(|e| e.to_string())
    }) {
        Ok(checked) => checked,
        Err(message) => return error_response(StatusCode::BAD_REQUEST, message),
    };
    match save_animation(&bytes.0).await {
        Ok(path) => Json(serde_json::json!({
            "ok": true,
            "frames": bytes.1,
            "path": path,
            "note": "A running daemon shows it within a few seconds.",
        }))
        .into_response(),
        Err(message) => error_response(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

/// Write the file through a temporary next to it, so the daemon never reads half a file, then switch the mode.
async fn save_animation(bytes: &[u8]) -> Result<String, String> {
    let dir = Config::data_dir().ok_or_else(|| "no data directory".to_string())?;
    let path = dir.join(ANIMATION_FILE);
    let temp = dir.join(format!("{ANIMATION_FILE}.tmp"));
    let contents = bytes.to_vec();
    let (target, written) = (path.clone(), temp.clone());
    tokio::task::spawn_blocking(move || -> crate::Result<()> {
        std::fs::create_dir_all(&dir)?;
        crate::fs_utils::secure_write(&written, contents)?;
        std::fs::rename(&written, &target)?;
        Ok(())
    })
    .await
    .map_err(|e| format!("save task failed: {e}"))?
    .map_err(|e| format!("could not save {}: {e}", path.display()))?;
    let mut config = Config::load_async()
        .await
        .map_err(|e| format!("could not read config.toml: {e}"))?;
    config.oled.mode = OledMode::Image;
    config
        .save_async()
        .await
        .map_err(|e| format!("saved the picture, but could not write config.toml: {e}"))?;
    Ok(path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_decodes_and_rejects_odd_or_foreign_digits() {
        assert_eq!(decode_hex("00ff7A").unwrap(), vec![0x00, 0xff, 0x7a]);
        assert!(decode_hex("0").is_err());
        assert!(decode_hex("zz").is_err());
        assert!(decode_hex("+1").is_err());
        assert_eq!(decode_hex("").unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn hex_encoding_round_trips() {
        assert_eq!(encode_hex(&[0x00, 0xff, 0x7a]), "00ff7a");
        assert_eq!(decode_hex(&encode_hex(&[1, 2, 254])).unwrap(), vec![1, 2, 254]);
    }
}
