//! Settings page API: the version and paths, the daemon settings kept in `config.toml` (GameSense port, OLED
//! monitor), the editor's look (`[gui]`) and autostart of `ssgg-gui`. Daemon settings take effect when the daemon
//! next starts; nothing here talks to a device.

use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;

use super::{GuiState, authorized, autostart, error_response};
use crate::config::{Config, Theme};

const SOURCE: &str = "https://github.com/Ven0m0/steelseriesgg-rs";
const NOTE: &str = "Daemon settings apply on the next daemon start.";

/// Every field is optional: only what is present changes.
#[derive(Deserialize)]
pub(super) struct SettingsBody {
    /// Read wide so an out-of-range number answers 400 with a message, not a JSON rejection.
    gamesense_port: Option<i64>,
    oled_monitor: Option<bool>,
    theme: Option<String>,
    system_accent: Option<bool>,
}

#[derive(Deserialize)]
pub(super) struct AutostartBody {
    on: bool,
}

/// Check every field first, then change the config, so a bad value leaves it untouched.
fn apply(config: &mut Config, body: &SettingsBody) -> Result<(), String> {
    let port = body
        .gamesense_port
        .map(|port| match u16::try_from(port) {
            Ok(port) if port >= 1024 => Ok(port),
            _ => Err(format!("{port} is not a usable port (1024-65535)")),
        })
        .transpose()?;
    let theme = body
        .theme
        .as_deref()
        .map(|text| Theme::parse(text).ok_or_else(|| format!("theme must be auto, light or dark, not {text:?}")))
        .transpose()?;
    if let Some(port) = port {
        config.gamesense.port = port;
    }
    if let Some(on) = body.oled_monitor {
        config.oled_monitor = on;
    }
    if let Some(theme) = theme {
        config.gui.theme = theme;
    }
    if let Some(on) = body.system_accent {
        config.gui.system_accent = on;
    }
    Ok(())
}

/// The OS accent colour as `[r, g, b]`, `None` where there is none to read.
fn system_accent() -> Option<[u8; 3]> {
    #[cfg(windows)]
    {
        super::registry::read_dword(r"Software\Microsoft\Windows\DWM", "AccentColor").map(abgr_to_rgb)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// DWM stores the accent as `0xAABBGGRR`.
#[cfg(any(windows, test))]
fn abgr_to_rgb(abgr: u32) -> [u8; 3] {
    let [r, g, b, _alpha] = abgr.to_le_bytes();
    [r, g, b]
}

fn describe(config: &Config) -> serde_json::Value {
    serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "config_path": Config::config_path().map(|path| path.display().to_string()).unwrap_or_default(),
        "source": SOURCE,
        "gamesense_port": config.gamesense.port,
        "oled_monitor": config.oled_monitor,
        "theme": config.gui.theme.as_str(),
        "system_accent": config.gui.system_accent,
        "accent": system_accent(),
        "autostart": autostart::status(),
    })
}

pub(super) async fn get(State(state): State<Arc<GuiState>>, headers: HeaderMap) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    match Config::load_async().await {
        Ok(config) => Json(describe(&config)).into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("could not read config.toml: {e}"),
        ),
    }
}

pub(super) async fn post(
    State(state): State<Arc<GuiState>>,
    headers: HeaderMap,
    Json(body): Json<SettingsBody>,
) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut config = match Config::load_async().await {
        Ok(config) => config,
        Err(e) => {
            return error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("could not read config.toml: {e}"),
            );
        }
    };
    if let Err(message) = apply(&mut config, &body) {
        return error_response(StatusCode::BAD_REQUEST, message);
    }
    if let Err(e) = config.save_async().await {
        return error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("could not save config.toml: {e}"),
        );
    }
    let mut reply = describe(&config);
    reply["note"] = NOTE.into();
    Json(reply).into_response()
}

pub(super) async fn set_autostart(
    State(state): State<Arc<GuiState>>,
    headers: HeaderMap,
    Json(body): Json<AutostartBody>,
) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    match autostart::set(body.on) {
        Ok(autostart) => Json(serde_json::json!({ "autostart": autostart })).into_response(),
        Err(e) => error_response(StatusCode::BAD_REQUEST, format!("could not change autostart: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(text: &str) -> SettingsBody {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn valid_values_are_applied_and_the_rest_kept() {
        let mut config = Config::default();
        apply(&mut config, &body(r#"{"gamesense_port":4000,"theme":"dark"}"#)).unwrap();
        assert_eq!(config.gamesense.port, 4000);
        assert_eq!(config.gui.theme, Theme::Dark);
        assert!(!config.oled_monitor);
        assert!(config.gui.system_accent);

        apply(&mut config, &body(r#"{"oled_monitor":true,"system_accent":false}"#)).unwrap();
        assert_eq!(config.gamesense.port, 4000);
        assert!(config.oled_monitor);
        assert!(!config.gui.system_accent);
    }

    #[test]
    fn port_range_is_1024_to_65535() {
        for ok in [1024, 27301, 65535] {
            assert!(apply(&mut Config::default(), &body(&format!(r#"{{"gamesense_port":{ok}}}"#))).is_ok());
        }
        for bad in [-1, 0, 80, 1023, 65536, 100_000] {
            let err = apply(&mut Config::default(), &body(&format!(r#"{{"gamesense_port":{bad}}}"#))).unwrap_err();
            assert!(err.contains(&bad.to_string()), "{err}");
        }
    }

    #[test]
    fn theme_must_be_known() {
        for ok in ["auto", "light", "dark"] {
            assert!(apply(&mut Config::default(), &body(&format!(r#"{{"theme":"{ok}"}}"#))).is_ok());
        }
        for bad in ["", "Dark", "blue"] {
            assert!(apply(&mut Config::default(), &body(&format!(r#"{{"theme":"{bad}"}}"#))).is_err());
        }
    }

    #[test]
    fn a_bad_field_changes_nothing() {
        let mut config = Config::default();
        let before = config.gamesense.port;
        apply(
            &mut config,
            &body(r#"{"gamesense_port":5000,"oled_monitor":true,"theme":"neon"}"#),
        )
        .unwrap_err();
        assert_eq!(config.gamesense.port, before);
        assert!(!config.oled_monitor);
    }

    #[test]
    fn accent_is_read_from_abgr() {
        assert_eq!(abgr_to_rgb(0xFF_30_20_10), [0x10, 0x20, 0x30]);
        assert_eq!(abgr_to_rgb(0), [0, 0, 0]);
    }
}
