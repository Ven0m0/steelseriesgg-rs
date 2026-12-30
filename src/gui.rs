//! The server behind `ssgg-gui`: the profile editor in `tools/profile-gui` and the loopback API its pages call (lighting, keyboard,
//! headset, mouse, CLI, settings). `POST /api/settings` writes `[gui]`, the GameSense port and `[oled]` to
//! `config.toml`. Animated effects stream from this process until the next lighting call, and every lighting change is kept in
//! the device state store, where the daemon restores it, as `ssgg rgb` does.
//!
//! Everything listens on 127.0.0.1 only. The GameSense server is deliberately not reused: it is a game-facing
//! endpoint with its own CORS rule, while this one needs no CORS at all because the page is served from the
//! same origin. A browser page on another origin cannot read the token, and a request that arrives under a
//! foreign `Host` (DNS rebinding) or `Origin` is refused before the token is looked at.
//!
//! `[EXPERIMENTAL]` The lighting calls are the ones `ssgg rgb` sends. Which of them are confirmed on which board is
//! summarised in `docs/development/devices.md`, with every result (software brightness too) in
//! `.claude/rules/experimental-protocol.md`; elsewhere a keyboard that ignores a call still answers success.
//!
//! `[EXPERIMENTAL]` The headset calls are the ones `ssgg headset` sends, and a value the page asks to persist
//! goes to `[headset]` in `config.toml` like `--persistent` does.
//!
//! `[EXPERIMENTAL]` The mouse calls are the ones `ssgg mouse` sends. Nothing goes to `config.toml`. A mouse with
//! `can_keep_dpi_without_save` may keep a DPI change after unplugging, so there a DPI call needs `confirm`, as `ssgg
//! mouse dpi` needs `--yes`; the save call writes the running settings to the mouse's on-board memory, so it needs
//! `confirm` too, as `ssgg mouse save` needs `--yes`, and it is refused on a mouse without `can_save_settings`. What
//! the page learns about the model are behaviour properties (`capabilities`), never text about one model.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use parking_lot::Mutex;
use serde::Deserialize;
use tracing::{info, warn};

use crate::config::{Config, HeadsetConfig};
use crate::device_state::{DeviceId, DeviceStateStore};
use crate::devices::headsets::{Headset, HeadsetCapabilities};
use crate::devices::keyboards::Keyboard;
use crate::devices::mice::Mouse;
use crate::devices::{DeviceManager, DeviceType, KeyAddress};
use crate::rgb::{Color, DIRECT_FRAME_INTERVAL, Effect, RgbController, WaveDirection};
use crate::{Error, Result};

mod autostart;
mod daemon;
mod keyboard;
mod oled;
#[cfg(windows)]
mod registry;
mod settings;

// `build.rs` copies these from `tools/profile-gui`, minified under the `desktop` feature.
const INDEX_HTML: &str = include_str!(concat!(env!("OUT_DIR"), "/index.html"));
const APP_JS: &str = include_str!(concat!(env!("OUT_DIR"), "/app.js"));
const LIGHTING_JS: &str = include_str!(concat!(env!("OUT_DIR"), "/lighting.js"));
const MAIN_JS: &str = include_str!(concat!(env!("OUT_DIR"), "/main.js"));
const SHELL_JS: &str = include_str!(concat!(env!("OUT_DIR"), "/shell.js"));
const KEYBOARD_JS: &str = include_str!(concat!(env!("OUT_DIR"), "/keyboard.js"));
const DEVICES_JS: &str = include_str!(concat!(env!("OUT_DIR"), "/devices.js"));
const SETTINGS_JS: &str = include_str!(concat!(env!("OUT_DIR"), "/settings.js"));
const OLED_JS: &str = include_str!(concat!(env!("OUT_DIR"), "/oled.js"));
const PRODUCTS_JS: &str = include_str!(concat!(env!("OUT_DIR"), "/products.generated.js"));
const STYLE_CSS: &str = include_str!(concat!(env!("OUT_DIR"), "/style.css"));

const CONTROL_JS: &str = include_str!(concat!(env!("OUT_DIR"), "/control.js"));
const HEADSET_JS: &str = include_str!(concat!(env!("OUT_DIR"), "/headset.js"));
const MOUSE_JS: &str = include_str!(concat!(env!("OUT_DIR"), "/mouse.js"));

/// Subcommands the control panel may run. The ones that only return when stopped (`server`, `daemon`,
/// `remap run`) are allowed too: the panel kills a run after `CLI_TIMEOUT`, so they behave as a
/// 60-second window. Left out: `gui` (would start a second server) and `fuzz`.
const CLI_COMMANDS: &[&str] = &[
    "devices",
    "rgb",
    "actuation",
    "oled",
    "headset",
    "mouse",
    "profile",
    "audio",
    "sonar",
    "pollrate",
    "onboard",
    "validate",
    "performance",
    "bug-report",
    "test-device",
    "verify-performance",
    "server",
    "daemon",
    "status",
    "stats",
];
const CLI_TIMEOUT: Duration = Duration::from_secs(60);
const CLI_OUTPUT_MAX: u64 = 256 * 1024;

const TOKEN_HEADER: &str = "x-ssgg-token";
const JS: &str = "text/javascript; charset=utf-8";

/// The keyboard the Lighting tab drives. One handle for the whole run: the HID collection is opened once.
pub struct KeyboardHandle {
    name: String,
    /// Where the lighting calls keep what the board shows for the daemon, as `ssgg rgb` does; `None` keeps nothing.
    device_id: Option<DeviceId>,
    /// The model has an OLED that `ssgg` can draw on (`KeyboardModel::screen`).
    has_screen: bool,
    device: Mutex<Box<dyn Keyboard>>,
}

impl KeyboardHandle {
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// The headset the headset tab drives, opened once for the whole run like [`KeyboardHandle`].
pub struct HeadsetHandle {
    name: String,
    product_id: u16,
    capabilities: HeadsetCapabilities,
    device: Mutex<Box<dyn Headset>>,
}

impl HeadsetHandle {
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// The mouse the mouse tab drives, opened once for the whole run like [`KeyboardHandle`].
pub struct MouseHandle {
    name: String,
    product_id: u16,
    device: Mutex<Box<dyn Mouse>>,
}

impl MouseHandle {
    pub fn name(&self) -> &str {
        &self.name
    }
}

struct GuiState {
    port: u16,
    token: String,
    /// `index.html` with the token in a `<meta>` tag: the page learns the token only by being served here.
    index: String,
    keyboard: Option<KeyboardHandle>,
    headset: Option<HeadsetHandle>,
    mouse: Option<MouseHandle>,
    /// Held by every lighting call from start to end, so calls run one at a time and at most one effect streams.
    lighting: tokio::sync::Mutex<Option<RunningEffect>>,
    /// Set while a profile write runs: keyboard and lighting calls answer 409 until it ends.
    writing: AtomicBool,
    /// The OLED page's monitor preview. One collector is kept: CPU load is the change since the last reading.
    stats: Mutex<Option<crate::stats::StatsCollector>>,
}

/// An animated effect the Lighting tab started: a blocking task streams direct frames until `stop` is set, then
/// saves its last frame as the base of later per-key changes.
struct RunningEffect {
    stop: Arc<AtomicBool>,
    task: tokio::task::JoinHandle<()>,
}

#[derive(Deserialize)]
struct ColorBody {
    color: String,
}

#[derive(Deserialize)]
struct EffectBody {
    name: String,
    #[serde(default = "default_speed")]
    speed: f32,
    #[serde(default)]
    color: Option<String>,
}

fn default_speed() -> f32 {
    1.0
}

#[derive(Deserialize)]
struct KeysBody {
    /// HID usage (decimal) to `RRGGBB`.
    colors: BTreeMap<u8, String>,
}

#[derive(Deserialize)]
struct BrightnessBody {
    level: u8,
}

#[derive(Deserialize)]
struct HeadsetBody {
    value: u8,
    /// Keep the value in `config.toml`, where the daemon re-applies it whenever the headset powers on. `false`
    /// removes a saved value: the page's checkbox shows whether one is saved.
    #[serde(default)]
    persist: bool,
}

#[derive(Deserialize)]
struct MouseValueBody {
    value: u16,
}

#[derive(Deserialize)]
struct MouseDpiBody {
    value: u16,
    /// The page's acknowledgement that the mouse may keep the value, like `ssgg mouse dpi --yes`; needed only on a
    /// mouse with `can_keep_dpi_without_save` (or one no table knows).
    #[serde(default)]
    confirm: bool,
    /// One DPI preset, 1-based, as `ssgg mouse dpi --preset`; absent sends what `ssgg mouse dpi <value>` sends.
    #[serde(default)]
    preset: Option<u8>,
}

#[derive(Deserialize)]
struct MouseColorBody {
    color: String,
    /// LED zones, 1-based as in `ssgg mouse color --zone`; absent sets every zone, as `ssgg mouse color` without `--zone`.
    #[serde(default)]
    zones: Option<Vec<u8>>,
}

#[derive(Deserialize)]
struct MouseSaveBody {
    /// The page's acknowledgement that the mouse keeps its running settings, like `ssgg mouse save --yes`.
    #[serde(default)]
    confirm: bool,
}

const SAVE_NEEDS_CONFIRM: &str = "saving writes the mouse's running settings to its on-board memory; if a colour was \
     sent, the save replaces the lighting effect stored by GG, which ssgg cannot write back. Nothing was sent; confirm \
     the save to send it";

const DPI_NEEDS_CONFIRM: &str = "a DPI change may be stored on the mouse and replace DPI settings that cannot be \
     read back first. Nothing was sent; confirm the change to send it";

enum MouseSetting {
    Dpi(u16),
    /// A 1-based preset, already checked against the model's preset count, and its DPI.
    DpiPreset(u8, u16),
    PollRate(u16),
    Color(Color),
    /// 0-based zones, already checked against the model's zone count, sorted and without repeats.
    ZoneColors(Vec<u8>, Color),
    Save,
}

impl MouseSetting {
    fn apply(self, mouse: &mut dyn Mouse) -> Result<()> {
        match self {
            Self::Dpi(dpi) => mouse.set_dpi(dpi),
            Self::DpiPreset(preset, dpi) => mouse.set_dpi_preset(preset, dpi),
            Self::PollRate(hz) => mouse.set_poll_rate(hz),
            Self::Color(color) => mouse.set_color(color),
            Self::ZoneColors(zones, color) => {
                // One frame per zone; a failure names the zones that were already set.
                for (sent, &zone) in zones.iter().enumerate() {
                    if let Err(e) = mouse.set_zone_color(zone, color) {
                        if sent == 0 {
                            return Err(e);
                        }
                        let done: Vec<String> = zones[..sent].iter().map(|zone| (zone + 1).to_string()).collect();
                        return Err(Error::DeviceCommunication(format!(
                            "zone {}: {e}; zone(s) {} were set before it",
                            zone + 1,
                            done.join(", ")
                        )));
                    }
                }
                Ok(())
            }
            Self::Save => mouse.save_settings(),
        }
    }
}

#[derive(Clone, Copy)]
enum HeadsetSetting {
    Sidetone,
    MicVolume,
    AutoOff,
}

impl HeadsetSetting {
    fn apply(self, headset: &mut dyn Headset, value: u8) -> Result<()> {
        match self {
            Self::Sidetone => headset.set_sidetone(value),
            Self::MicVolume => headset.set_mic_volume(value),
            Self::AutoOff => headset.set_auto_off(value),
        }
    }

    fn slot(self, config: &mut HeadsetConfig) -> &mut Option<u8> {
        match self {
            Self::Sidetone => &mut config.sidetone,
            Self::MicVolume => &mut config.mic_volume,
            Self::AutoOff => &mut config.auto_off,
        }
    }

    /// Sidetone and mic volume are 0-100 levels; auto-off is minutes, any byte.
    fn accepts(self, value: u8) -> bool {
        matches!(self, Self::AutoOff) || value <= 100
    }
}

enum LightingOp {
    Color(Color),
    Brightness(u8),
    /// Keys checked against `direct_frame_keys()`; merged onto the saved frame.
    Keys(Vec<(KeyAddress, Color)>),
}

impl LightingOp {
    /// With an effect running, a brightness change only keeps the level for the effect's next frame, so the saved
    /// frame from before the effect does not flash over it.
    async fn apply(&self, keyboard: &mut dyn Keyboard, effect_running: bool) -> Result<()> {
        match self {
            Self::Color(color) => {
                keyboard.set_color(*color).await?;
                keyboard.apply().await
            }
            Self::Brightness(level) if effect_running => keyboard.set_brightness_without_redraw(*level).await,
            Self::Brightness(level) => keyboard.set_brightness(*level).await,
            Self::Keys(colors) => keyboard.set_key_colors_direct(colors).await,
        }
    }

    /// Whether the call replaces what a running effect shows; a brightness change scales it instead.
    fn stops_effect(&self) -> bool {
        !matches!(self, Self::Brightness(_))
    }

    /// Keep the result for the daemon, as `ssgg rgb` does.
    fn persist(&self, store: &DeviceStateStore, id: DeviceId) -> Result<()> {
        match self {
            Self::Color(color) if *color == Color::BLACK => store.update_keyboard_effect(id, Effect::Off),
            Self::Color(color) => store.update_keyboard_effect(id, Effect::Static { color: *color }),
            Self::Brightness(level) => store.update_keyboard_brightness(id, *level),
            Self::Keys(_) => store.update_keyboard_effect(id, Effect::SavedFrame),
        }
    }
}

/// The effect a Lighting tab name stands for, from GG's list: `off`, `single` (one colour), `breathe`, `colorshift`,
/// `wave`. Unlike `ssgg rgb effect`, an unknown name is refused rather than shown as white.
fn named_effect(body: &EffectBody) -> std::result::Result<Effect, String> {
    if !(0.1..=5.0).contains(&body.speed) {
        return Err(format!("speed {} is out of range (0.1-5.0)", body.speed));
    }
    let color = match body.color.as_deref() {
        Some(text) => Some(Color::parse(text.trim().trim_start_matches('#')).ok_or(format!("Invalid color: {text}"))?),
        None => None,
    };
    let speed = body.speed;
    match body.name.as_str() {
        "off" => Ok(Effect::Off),
        "single" => Ok(Effect::Static {
            color: color.ok_or("a single colour needs a colour")?,
        }),
        "breathe" => Ok(Effect::Breathing {
            color: color.unwrap_or(Color::PURPLE),
            speed,
        }),
        "colorshift" => Ok(Effect::Spectrum { speed }),
        "wave" => Ok(Effect::Wave {
            colors: Color::DEFAULT_COLORS.to_vec(),
            speed,
            direction: WaveDirection::LeftToRight,
        }),
        other => Err(format!("unknown effect: {other}")),
    }
}

/// Open the first keyboard for the Lighting tab; `None` leaves the tab hidden.
pub fn open_first_keyboard(manager: &DeviceManager) -> Option<KeyboardHandle> {
    let info = manager.first_device_of_type(DeviceType::Keyboard)?;
    let mut device = match manager.open_keyboard(info) {
        Ok(device) => device,
        Err(e) => {
            warn!("live lighting unavailable, could not open {}: {e}", info.name);
            return None;
        }
    };
    if let Err(e) = device.initialize() {
        warn!("live lighting unavailable, could not initialise {}: {e}", info.name);
        return None;
    }
    Some(KeyboardHandle {
        name: info.name.to_string(),
        device_id: Some(DeviceId::from(info)),
        has_screen: crate::devices::keyboards::models::keyboard_model(info.product_id)
            .is_some_and(|model| model.screen.is_some()),
        device: Mutex::new(device),
    })
}

/// Open the first headset for the headset tab; `None` leaves the tab hidden.
pub fn open_first_headset(manager: &DeviceManager) -> Option<HeadsetHandle> {
    let info = manager.first_device_of_type(DeviceType::Headset)?;
    let mut device = match manager.open_headset(info) {
        Ok(device) => device,
        Err(e) => {
            warn!("headset tab unavailable, could not open {}: {e}", info.name);
            return None;
        }
    };
    if let Err(e) = device.initialize() {
        warn!("headset tab unavailable, could not initialise {}: {e}", info.name);
        return None;
    }
    Some(HeadsetHandle {
        name: info.name.to_string(),
        product_id: info.product_id,
        capabilities: device.capabilities(),
        device: Mutex::new(device),
    })
}

/// Open the first mouse for the mouse tab, as `ssgg mouse` picks it; `None` (tab hidden) when it is unsupported or does
/// not open.
pub fn open_first_mouse(manager: &DeviceManager) -> Option<MouseHandle> {
    let info = manager.first_device_of_type(DeviceType::Mouse)?;
    let mut device = match manager.open_mouse(info) {
        Ok(device) => device,
        Err(e) => {
            warn!("mouse tab unavailable, could not open {}: {e}", info.name);
            return None;
        }
    };
    if let Err(e) = device.initialize() {
        warn!("mouse tab unavailable, could not initialise {}: {e}", info.name);
        return None;
    }
    Some(MouseHandle {
        name: info.name.to_string(),
        product_id: info.product_id,
        device: Mutex::new(device),
    })
}

/// Serve the editor, the lighting API, the headset API and the mouse API on `listener` until the task is dropped
/// or the process stops.
pub async fn serve(
    listener: tokio::net::TcpListener,
    keyboard: Option<KeyboardHandle>,
    headset: Option<HeadsetHandle>,
    mouse: Option<MouseHandle>,
) -> Result<()> {
    serve_until(listener, keyboard, headset, mouse, std::future::pending()).await
}

/// [`serve`] until `shutdown` completes, then stop a running effect and wait until its last frame is saved.
pub async fn serve_until(
    listener: tokio::net::TcpListener,
    keyboard: Option<KeyboardHandle>,
    headset: Option<HeadsetHandle>,
    mouse: Option<MouseHandle>,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> Result<()> {
    let port = listener.local_addr()?.port();
    let token = new_token()?;
    let meta = format!("<meta name=\"ssgg-live-token\" content=\"{token}\">\n</head>");
    let state = Arc::new(GuiState {
        port,
        index: INDEX_HTML.replacen("</head>", &meta, 1),
        token,
        keyboard,
        headset,
        mouse,
        lighting: tokio::sync::Mutex::new(None),
        writing: AtomicBool::new(false),
        stats: Mutex::new(None),
    });
    info!("profile editor on 127.0.0.1:{port}");
    // Stop the effect as soon as `shutdown` fires, not after open connections drain; and again after, for an
    // effect a request in flight started meanwhile.
    let stopping = Arc::clone(&state);
    let shutdown = async move {
        shutdown.await;
        stop_effect(&mut *stopping.lighting.lock().await).await;
    };
    axum::serve(listener, router(Arc::clone(&state)))
        .with_graceful_shutdown(shutdown)
        .await?;
    stop_effect(&mut *state.lighting.lock().await).await;
    Ok(())
}

fn router(state: Arc<GuiState>) -> Router {
    Router::new()
        .route("/api/status", get(status))
        .route("/api/rgb/color", post(color))
        .route("/api/rgb/brightness", post(brightness))
        .route("/api/rgb/off", post(off))
        .route("/api/rgb/effect", post(effect))
        .route("/api/rgb/frame", get(frame))
        .route("/api/rgb/keys", post(keys))
        .route("/api/keyboard", get(keyboard::info))
        .route(
            "/api/keyboard/profile",
            get(keyboard::read_profile).post(keyboard::write_profile),
        )
        .route("/api/keyboard/actuation", post(keyboard::actuation))
        .route("/api/settings", get(settings::get).post(settings::post))
        .route("/api/settings/autostart", post(settings::set_autostart))
        .route("/api/oled/show", post(oled::show))
        .route("/api/oled/animation", post(oled::animation))
        .route("/api/oled/reset", post(oled::reset))
        .route("/api/oled/monitor", get(oled::monitor))
        .route("/api/daemon/start", post(daemon::start))
        .route("/api/headset", get(headset_info))
        .route("/api/headset/status", get(headset_status))
        .route("/api/headset/sidetone", post(headset_sidetone))
        .route("/api/headset/mic-volume", post(headset_mic_volume))
        .route("/api/headset/auto-off", post(headset_auto_off))
        .route("/api/mouse", get(mouse_info))
        .route("/api/mouse/dpi", post(mouse_dpi))
        .route("/api/mouse/poll-rate", post(mouse_poll_rate))
        .route("/api/mouse/color", post(mouse_color))
        .route("/api/mouse/save", post(mouse_save))
        .route("/api/cli", post(cli))
        .fallback_service(get(asset).with_state(state.clone()))
        .with_state(state)
}

/// 128 bits from the operating system's random number generator (`getrandom`), as hex. The token guards the
/// lighting, headset and CLI calls, and the CLI calls can write to a device's on-board memory, so it must not be
/// predictable; std's `RandomState` keys carry no such guarantee.
fn new_token() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|e| Error::Other(format!("could not read random bytes for the editor token: {e}")))?;
    let mut token = String::with_capacity(32);
    for byte in bytes {
        // Writing to a String cannot fail.
        let _ = write!(token, "{byte:02x}");
    }
    Ok(token)
}

/// The request names this server, under this port, and was not sent from another origin.
fn same_origin(headers: &HeaderMap, port: u16) -> bool {
    let allowed = |host: &str| {
        host.eq_ignore_ascii_case(&format!("127.0.0.1:{port}"))
            || host.eq_ignore_ascii_case(&format!("localhost:{port}"))
    };
    let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    if !allowed(host) {
        return false;
    }
    match headers.get(header::ORIGIN) {
        None => true,
        Some(origin) => origin
            .to_str()
            .ok()
            .and_then(|o| o.strip_prefix("http://"))
            .is_some_and(allowed),
    }
}

fn token_matches(headers: &HeaderMap, token: &str) -> bool {
    let Some(given) = headers.get(TOKEN_HEADER).map(|v| v.as_bytes()) else {
        return false;
    };
    let expected = token.as_bytes();
    given.len() == expected.len() && given.iter().zip(expected).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

fn authorized(state: &GuiState, headers: &HeaderMap) -> bool {
    same_origin(headers, state.port) && token_matches(headers, &state.token)
}

fn error_response(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(serde_json::json!({ "error": message.into() }))).into_response()
}

async fn asset(State(state): State<Arc<GuiState>>, headers: HeaderMap, uri: Uri) -> Response {
    if !same_origin(&headers, state.port) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let (content_type, body) = match uri.path() {
        "/" | "/index.html" => ("text/html; charset=utf-8", state.index.as_str()),
        "/app.js" => (JS, APP_JS),
        "/control.js" => (JS, CONTROL_JS),
        "/headset.js" => (JS, HEADSET_JS),
        "/mouse.js" => (JS, MOUSE_JS),
        "/lighting.js" => (JS, LIGHTING_JS),
        "/main.js" => (JS, MAIN_JS),
        "/shell.js" => (JS, SHELL_JS),
        "/keyboard.js" => (JS, KEYBOARD_JS),
        "/devices.js" => (JS, DEVICES_JS),
        "/settings.js" => (JS, SETTINGS_JS),
        "/oled.js" => (JS, OLED_JS),
        "/products.generated.js" => (JS, PRODUCTS_JS),
        "/style.css" => ("text/css; charset=utf-8", STYLE_CSS),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    // The index carries the token, so nothing here may be cached.
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "no-store"),
            // The page holds the lighting token: no frames, plugins or <base> rewrites inside it.
            (
                header::CONTENT_SECURITY_POLICY,
                "frame-src 'none'; object-src 'none'; base-uri 'none'",
            ),
        ],
        body.to_owned(),
    )
        .into_response()
}

async fn status(State(state): State<Arc<GuiState>>, headers: HeaderMap) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let (daemon_running, gg_running) = daemon::running_flags().await;
    Json(serde_json::json!({
        "daemon_running": daemon_running,
        "gg_running": gg_running,
        "keyboard": state.keyboard.as_ref().map(|k| k.name.as_str()),
        "headset": state.headset.as_ref().map(|h| h.name.as_str()),
        "mouse": state.mouse.as_ref().map(|m| m.name.as_str()),
        "oled_screen": state.keyboard.as_ref().is_some_and(|k| k.has_screen),
    }))
    .into_response()
}

const NO_HEADSET: &str = "no headset is connected";

/// The headset's model, what it supports and the values saved for the daemon.
async fn headset_info(State(state): State<Arc<GuiState>>, headers: HeaderMap) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(headset) = state.headset.as_ref() else {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, NO_HEADSET);
    };
    let saved = match Config::load_async().await {
        Ok(config) => Some(config.headset),
        Err(e) => {
            warn!("could not read the saved headset settings: {e}");
            None
        }
    };
    Json(serde_json::json!({
        "name": headset.name,
        "product_id": headset.product_id,
        "capabilities": headset.capabilities,
        "saved": saved,
    }))
    .into_response()
}

async fn headset_status(State(state): State<Arc<GuiState>>, headers: HeaderMap) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if state.headset.is_none() {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, NO_HEADSET);
    }
    let outcome = tokio::task::spawn_blocking(move || {
        let headset = state
            .headset
            .as_ref()
            .ok_or_else(|| Error::DeviceNotFound(NO_HEADSET.to_string()))?;
        headset.device.lock().status()
    })
    .await;
    match outcome {
        Ok(Ok(status)) => Json(status).into_response(),
        Ok(Err(e)) => error_response(StatusCode::BAD_GATEWAY, e.to_string()),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, format!("headset task failed: {e}")),
    }
}

async fn headset_sidetone(state: State<Arc<GuiState>>, headers: HeaderMap, body: Json<HeadsetBody>) -> Response {
    set_headset(state, headers, body, HeadsetSetting::Sidetone).await
}

async fn headset_mic_volume(state: State<Arc<GuiState>>, headers: HeaderMap, body: Json<HeadsetBody>) -> Response {
    set_headset(state, headers, body, HeadsetSetting::MicVolume).await
}

async fn headset_auto_off(state: State<Arc<GuiState>>, headers: HeaderMap, body: Json<HeadsetBody>) -> Response {
    set_headset(state, headers, body, HeadsetSetting::AutoOff).await
}

/// Send one setting to the headset, then save or forget it for the daemon. `config.toml` changes only after the
/// headset took the value, so it never holds a value the headset refused, and is written only when it changes.
async fn set_headset(
    State(state): State<Arc<GuiState>>,
    headers: HeaderMap,
    Json(body): Json<HeadsetBody>,
    setting: HeadsetSetting,
) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !setting.accepts(body.value) {
        return error_response(
            StatusCode::BAD_REQUEST,
            format!("{} is out of range (0-100)", body.value),
        );
    }
    if state.headset.is_none() {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, NO_HEADSET);
    }
    let outcome = tokio::task::spawn_blocking(move || -> std::result::Result<(), (StatusCode, String)> {
        let headset = state
            .headset
            .as_ref()
            .ok_or((StatusCode::SERVICE_UNAVAILABLE, NO_HEADSET.to_string()))?;
        // Held through the config update as well: every headset request takes this lock, so two overlapping
        // requests cannot both load config.toml and have the later save drop the other's value.
        let mut device = headset.device.lock();
        setting
            .apply(device.as_mut(), body.value)
            .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?;
        let wanted = body.persist.then_some(body.value);
        let save = Config::load().and_then(|mut config| {
            let slot = setting.slot(&mut config.headset);
            if *slot == wanted {
                return Ok(());
            }
            *slot = wanted;
            config.save()
        });
        save.map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("the headset took the value, but updating the saved value in config failed: {e}"),
            )
        })?;
        Ok(())
    })
    .await;
    match outcome {
        Ok(Ok(())) => Json(serde_json::json!({ "ok": true, "saved": body.persist })).into_response(),
        Ok(Err((status, message))) => error_response(status, message),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, format!("headset task failed: {e}")),
    }
}

const NO_MOUSE: &str = "no supported mouse is connected";

/// The mouse's name, product ID, `capabilities` and battery level (`null` without a battery or a readable reply). A
/// failed battery query (a sleeping wireless mouse, a receiver with no mouse) is logged and answered as `null`, so the
/// tab still offers the settings that do not need it.
async fn mouse_info(State(state): State<Arc<GuiState>>, headers: HeaderMap) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if state.mouse.is_none() {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, NO_MOUSE);
    }
    let outcome = tokio::task::spawn_blocking(move || {
        let mouse = state
            .mouse
            .as_ref()
            .ok_or_else(|| Error::DeviceNotFound(NO_MOUSE.to_string()))?;
        let battery = mouse.device.lock().battery_level().unwrap_or_else(|e| {
            warn!("could not read the battery of {}: {e}", mouse.name);
            None
        });
        // Behaviour properties from the protocol, so the page needs no product ID checks and no per-model text.
        let protocol = crate::devices::mice::protocol_for(mouse.product_id);
        Ok::<_, Error>(serde_json::json!({
            "name": mouse.name,
            "product_id": mouse.product_id,
            "battery_percent": battery,
            "capabilities": {
                "dpi_preset": protocol.and_then(|protocol| protocol.dpi_preset()),
                "dpi_preset_count": protocol.map_or(0, |protocol| protocol.dpi_preset_count()),
                "can_keep_dpi_without_save": protocol.is_none_or(|protocol| protocol.can_keep_dpi_without_save()),
                "zone_count": protocol.map_or(0, |protocol| protocol.zone_count()),
                "can_save_settings": protocol.is_some_and(|protocol| protocol.can_save_settings()),
                "zone_places": protocol.map_or_else(Vec::new, |protocol| {
                    protocol.zone_places().iter().map(|place| place.key()).collect()
                }),
            },
        }))
    })
    .await;
    match outcome {
        Ok(Ok(info)) => Json(info).into_response(),
        Ok(Err(e)) => error_response(StatusCode::BAD_GATEWAY, e.to_string()),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, format!("mouse task failed: {e}")),
    }
}

async fn mouse_dpi(state: State<Arc<GuiState>>, headers: HeaderMap, Json(body): Json<MouseDpiBody>) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if state.mouse.is_none() {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, NO_MOUSE);
    }
    let protocol = mouse_protocol(&state);
    if !body.confirm && protocol.is_none_or(|protocol| protocol.can_keep_dpi_without_save()) {
        return error_response(StatusCode::BAD_REQUEST, DPI_NEEDS_CONFIRM);
    }
    let Some(preset) = body.preset else {
        return set_mouse(state, headers, MouseSetting::Dpi(body.value)).await;
    };
    let count = protocol.map_or(0, |protocol| protocol.dpi_preset_count());
    if preset == 0 || preset > count {
        return error_response(
            StatusCode::BAD_REQUEST,
            format!("DPI preset {preset} is out of range: this mouse has {count} preset(s). Nothing was sent"),
        );
    }
    set_mouse(state, headers, MouseSetting::DpiPreset(preset, body.value)).await
}

async fn mouse_poll_rate(
    state: State<Arc<GuiState>>,
    headers: HeaderMap,
    Json(body): Json<MouseValueBody>,
) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    set_mouse(state, headers, MouseSetting::PollRate(body.value)).await
}

async fn mouse_color(state: State<Arc<GuiState>>, headers: HeaderMap, Json(body): Json<MouseColorBody>) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(color) = Color::parse(body.color.trim().trim_start_matches('#')) else {
        return error_response(
            StatusCode::BAD_REQUEST,
            Error::Other(format!("Invalid color: {}", body.color)).to_string(),
        );
    };
    let Some(mut zones) = body.zones else {
        return set_mouse(state, headers, MouseSetting::Color(color)).await;
    };
    if state.mouse.is_none() {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, NO_MOUSE);
    }
    let count = mouse_protocol(&state).map_or(0, |protocol| protocol.zone_count());
    if zones.is_empty() {
        return error_response(StatusCode::BAD_REQUEST, "no zone picked. Nothing was sent");
    }
    if let Some(zone) = zones.iter().find(|&&zone| zone == 0 || zone > count) {
        return error_response(
            StatusCode::BAD_REQUEST,
            format!("zone {zone} is out of range: this mouse has {count} LED zone(s). Nothing was sent"),
        );
    }
    zones.sort_unstable();
    zones.dedup();
    let zones = zones.into_iter().map(|zone| zone - 1).collect();
    set_mouse(state, headers, MouseSetting::ZoneColors(zones, color)).await
}

/// Write the running settings to the mouse's on-board memory, like `ssgg mouse save --yes`. The confirmation and the
/// capability are checked before anything is sent.
async fn mouse_save(state: State<Arc<GuiState>>, headers: HeaderMap, Json(body): Json<MouseSaveBody>) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !body.confirm {
        return error_response(StatusCode::BAD_REQUEST, SAVE_NEEDS_CONFIRM);
    }
    if state.mouse.is_none() {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, NO_MOUSE);
    }
    if !mouse_protocol(&state).is_some_and(|protocol| protocol.can_save_settings()) {
        return error_response(
            StatusCode::BAD_REQUEST,
            "saving the settings to on-board memory is not supported on this mouse; nothing was sent",
        );
    }
    set_mouse(state, headers, MouseSetting::Save).await
}

fn mouse_protocol(state: &GuiState) -> Option<crate::devices::mice::MouseProtocol> {
    state
        .mouse
        .as_ref()
        .and_then(|mouse| crate::devices::mice::protocol_for(mouse.product_id))
}

/// Send one setting to the mouse. A value the model rejects (a DPI off its grid, an unknown polling rate) is a
/// bad request; a failed HID write is a bad gateway.
async fn set_mouse(State(state): State<Arc<GuiState>>, headers: HeaderMap, setting: MouseSetting) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if state.mouse.is_none() {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, NO_MOUSE);
    }
    let outcome = tokio::task::spawn_blocking(move || {
        let mouse = state
            .mouse
            .as_ref()
            .ok_or_else(|| Error::DeviceNotFound(NO_MOUSE.to_string()))?;
        setting.apply(mouse.device.lock().as_mut())
    })
    .await;
    match outcome {
        Ok(Ok(())) => Json(serde_json::json!({ "ok": true })).into_response(),
        Ok(Err(e @ Error::InvalidConfig(_))) => error_response(StatusCode::BAD_REQUEST, e.to_string()),
        Ok(Err(e)) => error_response(StatusCode::BAD_GATEWAY, e.to_string()),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, format!("mouse task failed: {e}")),
    }
}

async fn color(State(state): State<Arc<GuiState>>, headers: HeaderMap, Json(body): Json<ColorBody>) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    match Color::parse(body.color.trim().trim_start_matches('#')) {
        Some(color) => run_lighting(state, LightingOp::Color(color)).await,
        None => error_response(
            StatusCode::BAD_REQUEST,
            Error::Other(format!("Invalid color: {}", body.color)).to_string(),
        ),
    }
}

async fn brightness(
    State(state): State<Arc<GuiState>>,
    headers: HeaderMap,
    Json(body): Json<BrightnessBody>,
) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    run_lighting(state, LightingOp::Brightness(body.level.min(100))).await
}

async fn off(State(state): State<Arc<GuiState>>, headers: HeaderMap) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    run_lighting(state, LightingOp::Color(Color::BLACK)).await
}

const NO_KEYBOARD: &str = "no keyboard is connected";
const NO_DIRECT_FRAMES: &str = "this keyboard takes no per-key frames; animated effects need the daemon";

/// Start a Lighting tab effect. One colour and off are sent once, like `/api/rgb/color` and `/api/rgb/off`.
async fn effect(State(state): State<Arc<GuiState>>, headers: HeaderMap, Json(body): Json<EffectBody>) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    match named_effect(&body) {
        Err(message) => error_response(StatusCode::BAD_REQUEST, message),
        Ok(Effect::Static { color }) => run_lighting(state, LightingOp::Color(color)).await,
        Ok(Effect::Off) => run_lighting(state, LightingOp::Color(Color::BLACK)).await,
        Ok(animated) => start_effect(state, animated).await,
    }
}

/// Stop any running effect and stream `effect` from a blocking task until the next lighting call.
async fn start_effect(state: Arc<GuiState>, effect: Effect) -> Response {
    if let Some(reply) = keyboard::busy(&state) {
        return reply;
    }
    let Some(keyboard) = state.keyboard.as_ref() else {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, NO_KEYBOARD);
    };
    let Some(keys) = keyboard.device.lock().direct_frame_keys() else {
        return error_response(StatusCode::BAD_REQUEST, NO_DIRECT_FRAMES);
    };
    let mut running = state.lighting.lock().await;
    stop_effect(&mut running).await;
    let stop = Arc::new(AtomicBool::new(false));
    let task = tokio::task::spawn_blocking({
        let (state, stop, effect) = (Arc::clone(&state), Arc::clone(&stop), effect.clone());
        let runtime = tokio::runtime::Handle::current();
        move || stream_effect(&state, effect, keys, &stop, &runtime)
    });
    *running = Some(RunningEffect { stop, task });
    persist_response(&state, |store, id| store.update_keyboard_effect(id, effect)).await
}

/// Stream `effect` at 25 fps until `stop` is set or a frame fails, then keep the last frame as the base of later
/// per-key changes, as `ssgg rgb effect` does on Ctrl-C.
fn stream_effect(
    state: &GuiState,
    effect: Effect,
    keys: &'static [u8],
    stop: &AtomicBool,
    runtime: &tokio::runtime::Handle,
) {
    let Some(keyboard) = state.keyboard.as_ref() else {
        return;
    };
    let mut controller = RgbController::new(0);
    controller.set_effect(effect);
    let mut last = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        let frame = controller.compute_key_colors(keys);
        if let Err(e) = runtime.block_on(keyboard.device.lock().stream_direct_frame(&frame, None)) {
            warn!("lighting effect stopped, a frame failed: {e}");
            break;
        }
        last = frame;
        std::thread::sleep(DIRECT_FRAME_INTERVAL);
    }
    if !last.is_empty() {
        keyboard.device.lock().remember_direct_frame(&last);
    }
}

/// Stop the running effect, if any, and wait until its last frame is saved.
async fn stop_effect(running: &mut Option<RunningEffect>) {
    if let Some(effect) = running.take() {
        effect.stop.store(true, Ordering::Relaxed);
        if let Err(e) = effect.task.await {
            warn!("lighting effect task failed: {e}");
        }
    }
}

/// The keys one direct frame carries, the colours ssgg last sent them (`RRGGBB` by HID usage, empty when none
/// was saved) and the software brightness, so the Lighting tab draws only this board's keys.
async fn frame(State(state): State<Arc<GuiState>>, headers: HeaderMap) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if let Some(reply) = keyboard::busy(&state) {
        return reply;
    }
    let Some(keyboard) = state.keyboard.as_ref() else {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, NO_KEYBOARD);
    };
    let device = keyboard.device.lock();
    let Some(keys) = device.direct_frame_keys() else {
        return error_response(StatusCode::BAD_REQUEST, NO_DIRECT_FRAMES);
    };
    let brightness = device.direct_brightness();
    let colors: BTreeMap<u8, String> = device
        .saved_direct_frame()
        .unwrap_or_default()
        .into_iter()
        .map(|(hid, c)| (hid, format!("{:02X}{:02X}{:02X}", c.r, c.g, c.b)))
        .collect();
    Json(serde_json::json!({ "keys": keys, "colors": colors, "brightness": brightness })).into_response()
}

/// Colour single keys, merged onto the saved frame; `000000` turns a key off. Every key must be one the frame carries.
async fn keys(State(state): State<Arc<GuiState>>, headers: HeaderMap, Json(body): Json<KeysBody>) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(keyboard) = state.keyboard.as_ref() else {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, NO_KEYBOARD);
    };
    let Some(frame_keys) = keyboard.device.lock().direct_frame_keys() else {
        return error_response(StatusCode::BAD_REQUEST, NO_DIRECT_FRAMES);
    };
    if body.colors.is_empty() {
        return error_response(StatusCode::BAD_REQUEST, "no keys given");
    }
    let mut colors = Vec::new();
    for (hid, text) in &body.colors {
        if !frame_keys.contains(hid) {
            return error_response(
                StatusCode::BAD_REQUEST,
                format!("HID usage {hid} is not a key of this board"),
            );
        }
        let Some(color) = Color::parse(text.trim().trim_start_matches('#')) else {
            return error_response(StatusCode::BAD_REQUEST, format!("Invalid color: {text}"));
        };
        colors.push((KeyAddress::new(*hid), color));
    }
    run_lighting(state, LightingOp::Keys(colors)).await
}

/// Run one lighting call on the keyboard's own thread of the blocking pool: the HID writes block, and the
/// keyboard is behind a lock because a call takes `&mut`. A call that replaces the picture stops a running effect
/// first, so the effect cannot paint over it.
async fn run_lighting(state: Arc<GuiState>, op: LightingOp) -> Response {
    if let Some(reply) = keyboard::busy(&state) {
        return reply;
    }
    if state.keyboard.is_none() {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, NO_KEYBOARD);
    }
    let mut running = state.lighting.lock().await;
    if op.stops_effect() {
        stop_effect(&mut running).await;
    }
    let effect_running = running.is_some();
    let runtime = tokio::runtime::Handle::current();
    let task_state = Arc::clone(&state);
    let outcome = tokio::task::spawn_blocking(move || -> Result<LightingOp> {
        let keyboard = task_state
            .keyboard
            .as_ref()
            .ok_or_else(|| Error::DeviceNotFound(NO_KEYBOARD.to_string()))?;
        let mut device = keyboard.device.lock();
        runtime.block_on(op.apply(device.as_mut(), effect_running))?;
        Ok(op)
    })
    .await;
    match outcome {
        Ok(Ok(op)) => persist_response(&state, |store, id| op.persist(store, id)).await,
        Ok(Err(e)) => error_response(StatusCode::BAD_GATEWAY, e.to_string()),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, format!("lighting task failed: {e}")),
    }
}

/// Keep a change the keyboard took in the device state store, where the daemon restores it, and answer the page.
async fn persist_response(
    state: &GuiState,
    update: impl FnOnce(&DeviceStateStore, DeviceId) -> Result<()>,
) -> Response {
    let Some(id) = state.keyboard.as_ref().and_then(|k| k.device_id.clone()) else {
        return Json(serde_json::json!({ "ok": true })).into_response();
    };
    let saved = match DeviceStateStore::new_async().await {
        Ok(store) => update(&store, id),
        Err(e) => Err(e),
    };
    match saved {
        Ok(()) => Json(serde_json::json!({ "ok": true })).into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("the keyboard took the change, but saving it for the daemon failed: {e}"),
        ),
    }
}

#[derive(Deserialize)]
struct CliBody {
    args: Vec<String>,
}

fn cli_allowed(args: &[String]) -> bool {
    match args.first().map(String::as_str) {
        Some("remap") => matches!(args.get(1).map(String::as_str), Some("list" | "run")),
        Some(command) => CLI_COMMANDS.contains(&command),
        None => false,
    }
}

/// The CLI file stem that ships beside a GUI stem in the release assets: `ssgg-gui-windows-x86_64-v3` pairs with
/// `ssgg-windows-x86_64-v3`. A bare `ssgg-gui` has no suffix to carry over.
fn release_cli_stem(gui_stem: &str) -> Option<String> {
    let rest = gui_stem.strip_prefix("ssgg-gui")?;
    (!rest.is_empty()).then(|| format!("ssgg{rest}"))
}

/// The `ssgg` binary. Tried in order: this process, the sibling of `ssgg-gui` under its release name (the
/// Windows download is not renamed) or as plain `ssgg`, then `PATH` (the README tells users to move a renamed
/// `ssgg.exe` there).
fn ssgg_exe() -> Option<PathBuf> {
    let me = std::env::current_exe().ok()?;
    let stem = me.file_stem()?.to_str();
    if stem == Some("ssgg") {
        return Some(me);
    }
    let with_ext = |name: &str| {
        let mut path = me.with_file_name(name);
        path.set_extension(std::env::consts::EXE_EXTENSION);
        path
    };
    let release = stem.and_then(release_cli_stem).map(|s| with_ext(&s));
    let plain = with_ext("ssgg");
    let on_path = std::env::var_os("PATH")
        .into_iter()
        .flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
        .map(|dir| dir.join(plain.file_name().unwrap_or_default()));
    release
        .into_iter()
        .chain(std::iter::once(plain.clone()))
        .chain(on_path)
        .find(|candidate| candidate.is_file())
}

fn drain(pipe: impl std::io::Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        // A read error keeps what arrived so far; the exit status carries the verdict.
        let _ = pipe.take(CLI_OUTPUT_MAX).read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

/// Run `ssgg <args>` to completion or kill it after `timeout`.
fn run_cli(exe: &Path, args: &[String], timeout: Duration) -> std::io::Result<serde_json::Value> {
    let mut command = Command::new(exe);
    command
        .args(args)
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        // CREATE_NO_WINDOW: the windowed desktop app must not flash a console per call.
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn()?;
    let stdout = child.stdout.take().map(drain);
    let stderr = child.stderr.take().map(drain);
    let started = Instant::now();
    let (code, timed_out) = loop {
        if let Some(status) = child.try_wait()? {
            break (status.code(), false);
        }
        if started.elapsed() >= timeout {
            // Already exited between the check and the kill is fine: wait() reaps it either way.
            let _ = child.kill();
            let _ = child.wait();
            break (None, true);
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let text = |handle: Option<std::thread::JoinHandle<String>>| handle.and_then(|h| h.join().ok()).unwrap_or_default();
    Ok(serde_json::json!({
        "ok": code == Some(0),
        "code": code,
        "timed_out": timed_out,
        "stdout": text(stdout),
        "stderr": text(stderr),
    }))
}

/// Run one `ssgg` command for the control panel, so the GUI offers whatever the CLI does.
async fn cli(State(state): State<Arc<GuiState>>, headers: HeaderMap, Json(body): Json<CliBody>) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !cli_allowed(&body.args) {
        return error_response(StatusCode::BAD_REQUEST, "that command is not available from the GUI");
    }
    let Some(exe) = ssgg_exe() else {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, "the ssgg binary was not found");
    };
    match tokio::task::spawn_blocking(move || run_cli(&exe, &body.args, CLI_TIMEOUT)).await {
        Ok(Ok(result)) => Json(result).into_response(),
        Ok(Err(e)) => error_response(StatusCode::BAD_GATEWAY, format!("could not run ssgg: {e}")),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, format!("command task failed: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_listed_subcommands_and_known_remap_actions_run() {
        let args = |parts: &[&str]| parts.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(cli_allowed(&args(&["actuation", "set", "1.0"])));
        assert!(cli_allowed(&args(&["remap", "list"])));
        assert!(cli_allowed(&args(&["remap", "run"])));
        for long_running in ["daemon", "server", "status"] {
            assert!(cli_allowed(&args(&[long_running])), "{long_running}");
        }
        for blocked in ["gui", "fuzz", "--debug", "remap", "hid-logs"] {
            assert!(!cli_allowed(&args(&[blocked])), "{blocked}");
        }
        assert!(!cli_allowed(&args(&["remap", "stop"])));
        assert!(!cli_allowed(&[]));
    }

    #[test]
    fn the_release_gui_name_maps_to_the_release_cli_name() {
        assert_eq!(
            release_cli_stem("ssgg-gui-windows-x86_64-v3").as_deref(),
            Some("ssgg-windows-x86_64-v3")
        );
        assert_eq!(
            release_cli_stem("ssgg-gui-windows-x86_64").as_deref(),
            Some("ssgg-windows-x86_64")
        );
        assert_eq!(release_cli_stem("ssgg-gui"), None);
        assert_eq!(release_cli_stem("other"), None);
    }

    use axum::http::HeaderValue;
    use std::io::{Read, Write};
    use std::net::TcpStream;

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.insert(*name, HeaderValue::from_str(value).expect("header value"));
        }
        map
    }

    #[test]
    fn same_origin_accepts_only_this_server_under_this_port() {
        assert!(same_origin(&headers(&[("host", "127.0.0.1:8765")]), 8765));
        assert!(same_origin(
            &headers(&[("host", "localhost:8765"), ("origin", "http://localhost:8765")]),
            8765
        ));
        assert!(!same_origin(&headers(&[]), 8765), "no Host");
        assert!(
            !same_origin(&headers(&[("host", "evil.example:8765")]), 8765),
            "DNS rebinding"
        );
        assert!(
            !same_origin(&headers(&[("host", "127.0.0.1:9999")]), 8765),
            "another port"
        );
        assert!(!same_origin(
            &headers(&[("host", "127.0.0.1:8765"), ("origin", "https://evil.example")]),
            8765
        ));
        assert!(
            !same_origin(&headers(&[("host", "127.0.0.1:8765"), ("origin", "null")]), 8765),
            "file:// page"
        );
    }

    #[test]
    fn embedded_index_keeps_the_token_slot_and_every_asset() {
        assert_eq!(INDEX_HTML.matches("</head>").count(), 1);
        for asset in [
            "style.css",
            "products.generated.js",
            "app.js",
            "main.js",
            "lighting.js",
            "shell.js",
            "keyboard.js",
            "devices.js",
            "settings.js",
            "oled.js",
            "control.js",
            "headset.js",
            "mouse.js",
        ] {
            assert!(INDEX_HTML.contains(asset), "{asset}");
        }
    }

    #[test]
    fn token_must_match_exactly() {
        assert!(token_matches(&headers(&[(TOKEN_HEADER, "abc")]), "abc"));
        assert!(!token_matches(&headers(&[(TOKEN_HEADER, "abd")]), "abc"));
        assert!(!token_matches(&headers(&[(TOKEN_HEADER, "ab")]), "abc"));
        assert!(!token_matches(&headers(&[]), "abc"));
    }

    #[test]
    fn tokens_are_32_hex_digits_and_differ() {
        let (a, b) = (new_token().expect("token"), new_token().expect("token"));
        assert_eq!(a.len(), 32);
        assert!(a.bytes().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    fn request(port: u16, head: &str, body: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        let text = format!(
            "{head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(text.as_bytes()).expect("send");
        let mut reply = String::new();
        stream.read_to_string(&mut reply).expect("read");
        reply
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_api_needs_the_token_the_page_is_served_with_and_a_keyboard() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.expect("bind");
        let port = listener.local_addr().expect("addr").port();
        tokio::spawn(serve(listener, None, None, None));
        let host = format!("Host: 127.0.0.1:{port}");

        let (page, foreign, no_token, ok_token, bad_color) = tokio::task::spawn_blocking(move || {
            let page = request(port, &format!("GET / HTTP/1.1\r\n{host}"), "");
            let token = page
                .split("name=\"ssgg-live-token\" content=\"")
                .nth(1)
                .and_then(|rest| rest.split('"').next())
                .unwrap_or_default()
                .to_string();
            let json = "Content-Type: application/json";
            let foreign = request(port, "GET /api/status HTTP/1.1\r\nHost: evil.example", "");
            let no_token = request(port, &format!("POST /api/rgb/off HTTP/1.1\r\n{host}\r\n{json}"), "");
            let ok_token = request(
                port,
                &format!("POST /api/rgb/off HTTP/1.1\r\n{host}\r\n{json}\r\n{TOKEN_HEADER}: {token}"),
                "",
            );
            let bad_color = request(
                port,
                &format!("POST /api/rgb/color HTTP/1.1\r\n{host}\r\n{json}\r\n{TOKEN_HEADER}: {token}"),
                "{\"color\":\"not-a-colour\"}",
            );
            (page, foreign, no_token, ok_token, bad_color)
        })
        .await
        .expect("requests");

        assert!(page.starts_with("HTTP/1.1 200"), "{page}");
        assert!(page.contains("ssgg-live-token"));
        assert!(foreign.starts_with("HTTP/1.1 403"), "{foreign}");
        assert!(no_token.starts_with("HTTP/1.1 403"), "{no_token}");
        assert!(
            ok_token.starts_with("HTTP/1.1 503"),
            "authorised, but no keyboard: {ok_token}"
        );
        assert!(bad_color.starts_with("HTTP/1.1 400"), "{bad_color}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_headset_api_needs_the_token_a_level_in_range_and_a_headset() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.expect("bind");
        let port = listener.local_addr().expect("addr").port();
        tokio::spawn(serve(listener, None, None, None));
        let host = format!("Host: 127.0.0.1:{port}");

        let replies = tokio::task::spawn_blocking(move || {
            let page = request(port, &format!("GET / HTTP/1.1\r\n{host}"), "");
            let token = page
                .split("name=\"ssgg-live-token\" content=\"")
                .nth(1)
                .and_then(|rest| rest.split('"').next())
                .unwrap_or_default()
                .to_string();
            let json = "Content-Type: application/json";
            let authed = format!("{host}\r\n{json}\r\n{TOKEN_HEADER}: {token}");
            [
                request(
                    port,
                    &format!("POST /api/headset/sidetone HTTP/1.1\r\n{host}\r\n{json}"),
                    "{\"value\":0}",
                ),
                request(
                    port,
                    &format!("POST /api/headset/sidetone HTTP/1.1\r\n{authed}"),
                    "{\"value\":101}",
                ),
                request(
                    port,
                    &format!("POST /api/headset/mic-volume HTTP/1.1\r\n{authed}"),
                    "{\"value\":50}",
                ),
                request(
                    port,
                    &format!("POST /api/headset/auto-off HTTP/1.1\r\n{authed}"),
                    "{\"value\":200}",
                ),
                request(port, &format!("GET /api/headset HTTP/1.1\r\n{authed}"), ""),
                request(port, &format!("GET /api/headset/status HTTP/1.1\r\n{authed}"), ""),
                request(port, &format!("GET /api/status HTTP/1.1\r\n{authed}"), ""),
            ]
        })
        .await
        .expect("requests");
        let [no_token, too_loud, mic, auto_off, info, status, overview] = replies;

        assert!(no_token.starts_with("HTTP/1.1 403"), "{no_token}");
        assert!(too_loud.starts_with("HTTP/1.1 400"), "sidetone is 0-100: {too_loud}");
        for reply in [&mic, &auto_off, &info, &status] {
            assert!(reply.starts_with("HTTP/1.1 503"), "authorised, but no headset: {reply}");
        }
        assert!(overview.contains("\"headset\":null"), "{overview}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_mouse_api_needs_the_token_a_valid_colour_and_a_mouse() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.expect("bind");
        let port = listener.local_addr().expect("addr").port();
        tokio::spawn(serve(listener, None, None, None));
        let host = format!("Host: 127.0.0.1:{port}");

        let replies = tokio::task::spawn_blocking(move || {
            let page = request(port, &format!("GET / HTTP/1.1\r\n{host}"), "");
            let token = page
                .split("name=\"ssgg-live-token\" content=\"")
                .nth(1)
                .and_then(|rest| rest.split('"').next())
                .unwrap_or_default()
                .to_string();
            let json = "Content-Type: application/json";
            let authed = format!("{host}\r\n{json}\r\n{TOKEN_HEADER}: {token}");
            [
                request(port, &format!("GET /mouse.js HTTP/1.1\r\n{host}"), ""),
                request(
                    port,
                    &format!("POST /api/mouse/dpi HTTP/1.1\r\n{host}\r\n{json}"),
                    "{\"value\":800}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/color HTTP/1.1\r\n{host}\r\n{json}"),
                    "{\"color\":\"not-a-colour\"}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/color HTTP/1.1\r\n{authed}"),
                    "{\"color\":\"not-a-colour\"}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/dpi HTTP/1.1\r\n{authed}"),
                    "{\"value\":800}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/dpi HTTP/1.1\r\n{authed}"),
                    "{\"value\":800,\"confirm\":true}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/poll-rate HTTP/1.1\r\n{authed}"),
                    "{\"value\":1000}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/color HTTP/1.1\r\n{authed}"),
                    "{\"color\":\"ff8000\"}",
                ),
                request(port, &format!("GET /api/mouse HTTP/1.1\r\n{authed}"), ""),
                request(port, &format!("GET /api/status HTTP/1.1\r\n{authed}"), ""),
                request(port, &format!("POST /api/mouse/save HTTP/1.1\r\n{authed}"), "{}"),
                request(
                    port,
                    &format!("POST /api/mouse/save HTTP/1.1\r\n{authed}"),
                    "{\"confirm\":true}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/color HTTP/1.1\r\n{authed}"),
                    "{\"color\":\"ff8000\",\"zones\":[0]}",
                ),
            ]
        })
        .await
        .expect("requests");
        let [
            script,
            no_token,
            no_token_bad_colour,
            bad_colour,
            unconfirmed_dpi,
            dpi,
            poll,
            colour,
            info,
            overview,
            unconfirmed_save,
            save,
            zone_colour,
        ] = replies;

        assert!(script.starts_with("HTTP/1.1 200"), "{script}");
        assert!(no_token.starts_with("HTTP/1.1 403"), "{no_token}");
        assert!(
            no_token_bad_colour.starts_with("HTTP/1.1 403"),
            "the token is checked before the body's content: {no_token_bad_colour}"
        );
        assert!(bad_colour.starts_with("HTTP/1.1 400"), "{bad_colour}");
        assert!(
            unconfirmed_dpi.starts_with("HTTP/1.1 503"),
            "whether a DPI change needs confirm depends on the mouse, so no mouse is a 503: {unconfirmed_dpi}"
        );
        assert!(
            unconfirmed_save.starts_with("HTTP/1.1 400") && unconfirmed_save.contains("Nothing was sent"),
            "a save needs confirm, checked before the mouse: {unconfirmed_save}"
        );
        for reply in [&dpi, &poll, &colour, &info, &save, &zone_colour] {
            assert!(reply.starts_with("HTTP/1.1 503"), "authorised, but no mouse: {reply}");
        }
        assert!(overview.contains("\"mouse\":null"), "{overview}");
    }
    /// What a test mouse received: DPI frames, saves and the 0-based zones of one-zone colour frames, in order.
    #[derive(Default)]
    struct Frames {
        dpi: std::sync::atomic::AtomicUsize,
        saves: std::sync::atomic::AtomicUsize,
        zones: Mutex<Vec<u8>>,
        presets: Mutex<Vec<(u8, u16)>>,
    }

    /// A wireless mouse that is asleep: every setting works, the battery query fails.
    struct SleepyMouse(crate::devices::DeviceInfo, std::sync::Arc<Frames>);

    impl crate::devices::Device for SleepyMouse {
        fn info(&self) -> &crate::devices::DeviceInfo {
            &self.0
        }
        fn device_type(&self) -> DeviceType {
            DeviceType::Mouse
        }
        fn initialize(&mut self) -> Result<()> {
            Ok(())
        }
        fn close(&mut self) -> Result<()> {
            Ok(())
        }
        fn is_connected(&self) -> bool {
            true
        }
        fn send_raw(&mut self, _data: &[u8]) -> Result<()> {
            Ok(())
        }
        fn receive_raw(&mut self, _buf: &mut [u8]) -> Result<usize> {
            Ok(0)
        }
    }

    impl Mouse for SleepyMouse {
        fn set_dpi(&mut self, _dpi: u16) -> Result<()> {
            self.1.dpi.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }
        fn set_zone_color(&mut self, zone: u8, color: Color) -> Result<()> {
            if (color.r, color.g, color.b) == (0, 0, 2) && zone == 2 {
                return Err(Error::DeviceCommunication("write failed".to_string()));
            }
            self.1.zones.lock().push(zone);
            Ok(())
        }
        fn set_dpi_preset(&mut self, preset: u8, dpi: u16) -> Result<()> {
            self.1.presets.lock().push((preset, dpi));
            Ok(())
        }
        fn save_settings(&mut self) -> Result<()> {
            self.1.saves.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }
        fn set_poll_rate(&mut self, hz: u16) -> Result<()> {
            if hz == 300 {
                return Err(Error::InvalidConfig(format!("{hz} Hz is not a polling rate")));
            }
            Ok(())
        }
        fn set_color(&mut self, color: Color) -> Result<()> {
            if (color.r, color.g, color.b) == (0, 0, 1) {
                return Err(Error::DeviceCommunication("write failed".to_string()));
            }
            Ok(())
        }
        fn battery_level(&mut self) -> Result<Option<u8>> {
            Err(Error::DeviceCommunication("no answer from the receiver".to_string()))
        }
    }

    /// Serve the editor with a [`SleepyMouse`] of this product ID; answers the port and what the mouse receives.
    async fn serve_test_mouse(name: &'static str, product_id: u16) -> (u16, std::sync::Arc<Frames>) {
        let frames = std::sync::Arc::new(Frames::default());
        let info = crate::devices::DeviceInfo {
            name: std::borrow::Cow::Borrowed(name),
            device_type: DeviceType::Mouse,
            vendor_id: 0x1038,
            product_id,
            interface_number: 3,
            usage_page: 0xFFC0,
            usage: 0x01,
            serial_number: None,
            manufacturer: None,
            path: "/test/sleepy".to_string(),
        };
        let mouse = MouseHandle {
            name: info.name.to_string(),
            product_id: info.product_id,
            device: Mutex::new(Box::new(SleepyMouse(info, std::sync::Arc::clone(&frames)))),
        };
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.expect("bind");
        let port = listener.local_addr().expect("addr").port();
        tokio::spawn(serve(listener, None, None, Some(mouse)));
        (port, frames)
    }

    /// The editor's token, read from the page as the browser gets it.
    fn page_token(port: u16, host: &str) -> String {
        let page = request(port, &format!("GET / HTTP/1.1\r\n{host}"), "");
        page.split("name=\"ssgg-live-token\" content=\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .unwrap_or_default()
            .to_string()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_failed_battery_query_still_offers_the_mouse_tab() {
        let (port, frames) = serve_test_mouse("Sleepy Aerox", 0x1852).await;
        let zones = crate::devices::mice::protocol_for(0x1852).map_or(0, |protocol| protocol.zone_count());
        assert!(zones > 1, "the test mouse is a Modern-family PID with several zones");
        let host = format!("Host: 127.0.0.1:{port}");

        let [
            info,
            poll,
            no_token_info,
            no_token_poll,
            unconfirmed_dpi,
            dpi,
            refused_poll,
            colour,
            failed_colour,
            last_zone_colour,
            zone_zero,
            zone_past_last,
            unsupported_save,
            several_zones,
            no_zones,
            failed_third_zone,
            modern_preset,
        ] = tokio::task::spawn_blocking(move || {
            let page = request(port, &format!("GET / HTTP/1.1\r\n{host}"), "");
            let token = page
                .split("name=\"ssgg-live-token\" content=\"")
                .nth(1)
                .and_then(|rest| rest.split('"').next())
                .unwrap_or_default()
                .to_string();
            let json = "Content-Type: application/json";
            let authed = format!("{host}\r\n{json}\r\n{TOKEN_HEADER}: {token}");
            [
                request(port, &format!("GET /api/mouse HTTP/1.1\r\n{authed}"), ""),
                request(
                    port,
                    &format!("POST /api/mouse/poll-rate HTTP/1.1\r\n{authed}"),
                    "{\"value\":1000}",
                ),
                request(port, &format!("GET /api/mouse HTTP/1.1\r\n{host}"), ""),
                request(
                    port,
                    &format!("POST /api/mouse/poll-rate HTTP/1.1\r\n{host}\r\n{json}"),
                    "{\"value\":1000}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/dpi HTTP/1.1\r\n{authed}"),
                    "{\"value\":800,\"confirm\":false}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/dpi HTTP/1.1\r\n{authed}"),
                    "{\"value\":800,\"confirm\":true}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/poll-rate HTTP/1.1\r\n{authed}"),
                    "{\"value\":300}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/color HTTP/1.1\r\n{authed}"),
                    "{\"color\":\"ff8000\"}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/color HTTP/1.1\r\n{authed}"),
                    "{\"color\":\"000001\"}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/color HTTP/1.1\r\n{authed}"),
                    &format!("{{\"color\":\"00ff00\",\"zones\":[{zones}]}}"),
                ),
                request(
                    port,
                    &format!("POST /api/mouse/color HTTP/1.1\r\n{authed}"),
                    "{\"color\":\"00ff00\",\"zones\":[1,0]}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/color HTTP/1.1\r\n{authed}"),
                    &format!("{{\"color\":\"00ff00\",\"zones\":[1,{}]}}", zones + 1),
                ),
                request(
                    port,
                    &format!("POST /api/mouse/save HTTP/1.1\r\n{authed}"),
                    "{\"confirm\":true}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/color HTTP/1.1\r\n{authed}"),
                    "{\"color\":\"00ff00\",\"zones\":[3,1,1]}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/color HTTP/1.1\r\n{authed}"),
                    "{\"color\":\"00ff00\",\"zones\":[]}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/color HTTP/1.1\r\n{authed}"),
                    "{\"color\":\"000002\",\"zones\":[1,2,3]}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/dpi HTTP/1.1\r\n{authed}"),
                    "{\"value\":800,\"preset\":1,\"confirm\":true}",
                ),
            ]
        })
        .await
        .expect("requests");

        assert!(info.starts_with("HTTP/1.1 200"), "{info}");
        assert!(info.contains("\"battery_percent\":null"), "{info}");
        assert!(info.contains("Sleepy Aerox"), "{info}");
        assert!(
            info.contains(&format!(
                "\"capabilities\":{{\"can_keep_dpi_without_save\":true,\"can_save_settings\":false,\"dpi_preset\":null,\
                 \"dpi_preset_count\":0,\"zone_count\":{zones},\"zone_places\":[]}}"
            )),
            "the Modern family's capabilities: {info}"
        );
        assert!(!info.contains("notice"), "no per-model text goes to the page: {info}");
        assert!(poll.starts_with("HTTP/1.1 200"), "settings still work: {poll}");
        assert!(no_token_info.starts_with("HTTP/1.1 403"), "{no_token_info}");
        assert!(no_token_poll.starts_with("HTTP/1.1 403"), "{no_token_poll}");
        assert!(unconfirmed_dpi.starts_with("HTTP/1.1 400"), "{unconfirmed_dpi}");
        assert!(dpi.starts_with("HTTP/1.1 200"), "{dpi}");
        assert!(colour.starts_with("HTTP/1.1 200"), "{colour}");
        assert!(
            failed_colour.starts_with("HTTP/1.1 502"),
            "a failed HID write is a bad gateway: {failed_colour}"
        );
        assert_eq!(
            frames.dpi.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "confirm: false never reaches the mouse"
        );
        assert!(last_zone_colour.starts_with("HTTP/1.1 200"), "{last_zone_colour}");
        assert!(several_zones.starts_with("HTTP/1.1 200"), "{several_zones}");
        for reply in [&zone_zero, &zone_past_last, &no_zones] {
            assert!(
                reply.starts_with("HTTP/1.1 400") && reply.contains("Nothing was sent"),
                "a zone outside 1..=zone_count, or no zone, never reaches the mouse: {reply}"
            );
        }
        assert!(
            failed_third_zone.starts_with("HTTP/1.1 502")
                && failed_third_zone.contains("zone 3: ")
                && failed_third_zone.contains("zone(s) 1, 2 were set before it"),
            "a failed frame names the zones already set: {failed_third_zone}"
        );
        assert_eq!(
            *frames.zones.lock(),
            [zones - 1, 0, 2, 0, 1],
            "1-based zones reach the mouse 0-based, sorted and once each; a request with a bad zone sends nothing"
        );
        assert!(
            unsupported_save.starts_with("HTTP/1.1 400") && unsupported_save.contains("nothing was sent"),
            "a mouse without can_save_settings gets no save: {unsupported_save}"
        );
        assert_eq!(frames.saves.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert!(
            modern_preset.starts_with("HTTP/1.1 400") && modern_preset.contains("0 preset(s)"),
            "a mouse without presets takes no preset: {modern_preset}"
        );
        assert!(frames.presets.lock().is_empty());
        assert!(
            refused_poll.starts_with("HTTP/1.1 400") && refused_poll.contains("300 Hz is not a polling rate"),
            "a value the mouse refuses is a 400 with its message: {refused_poll}"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_save_needs_confirm_and_reaches_a_mouse_that_can_save() {
        let pid = crate::devices::product_ids::RIVAL_600;
        assert!(crate::devices::mice::protocol_for(pid).is_some_and(|protocol| protocol.can_save_settings()));
        let (port, frames) = serve_test_mouse("Any mouse", pid).await;
        let host = format!("Host: 127.0.0.1:{port}");
        let [
            info,
            no_token,
            unconfirmed,
            saved,
            dpi_without_confirm,
            preset_2,
            preset_3,
            preset_0,
        ] = tokio::task::spawn_blocking(move || {
            let token = page_token(port, &host);
            let json = "Content-Type: application/json";
            let authed = format!("{host}\r\n{json}\r\n{TOKEN_HEADER}: {token}");
            [
                request(port, &format!("GET /api/mouse HTTP/1.1\r\n{authed}"), ""),
                request(
                    port,
                    &format!("POST /api/mouse/save HTTP/1.1\r\n{host}\r\n{json}"),
                    "{\"confirm\":true}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/save HTTP/1.1\r\n{authed}"),
                    "{\"confirm\":false}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/save HTTP/1.1\r\n{authed}"),
                    "{\"confirm\":true}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/dpi HTTP/1.1\r\n{authed}"),
                    "{\"value\":800}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/dpi HTTP/1.1\r\n{authed}"),
                    "{\"value\":1600,\"preset\":2}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/dpi HTTP/1.1\r\n{authed}"),
                    "{\"value\":1600,\"preset\":3}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/dpi HTTP/1.1\r\n{authed}"),
                    "{\"value\":1600,\"preset\":0,\"confirm\":true}",
                ),
            ]
        })
        .await
        .expect("requests");

        assert!(info.contains("\"can_save_settings\":true"), "{info}");
        assert!(
            info.contains("\"can_keep_dpi_without_save\":false") && info.contains("\"dpi_preset_count\":2"),
            "{info}"
        );
        assert!(
            dpi_without_confirm.starts_with("HTTP/1.1 200") && preset_2.starts_with("HTTP/1.1 200"),
            "a mouse that drops DPI on a replug needs no confirm: {dpi_without_confirm} {preset_2}"
        );
        for reply in [&preset_3, &preset_0] {
            assert!(
                reply.starts_with("HTTP/1.1 400") && reply.contains("Nothing was sent"),
                "{reply}"
            );
        }
        assert_eq!(frames.dpi.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(
            *frames.presets.lock(),
            [(2, 1600)],
            "only the valid preset reaches the mouse"
        );
        assert!(
            info.contains(
                "\"zone_places\":[\"wheel\",\"logo\",\"left-top\",\"right-top\",\"left-middle\",\"right-middle\",\
                 \"left-bottom\",\"right-bottom\"]"
            ),
            "the drawing's places come from the model table: {info}"
        );
        assert!(no_token.starts_with("HTTP/1.1 403"), "{no_token}");
        assert!(
            unconfirmed.starts_with("HTTP/1.1 400") && unconfirmed.contains("Nothing was sent"),
            "{unconfirmed}"
        );
        assert!(saved.starts_with("HTTP/1.1 200"), "{saved}");
        assert_eq!(
            frames.saves.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "only the confirmed, authorised save reaches the mouse"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_mouse_no_table_knows_needs_confirm_for_dpi() {
        let (port, frames) = serve_test_mouse("Unknown mouse", 0x0001).await;
        assert!(crate::devices::mice::protocol_for(0x0001).is_none());
        let host = format!("Host: 127.0.0.1:{port}");
        let [unconfirmed, confirmed] = tokio::task::spawn_blocking(move || {
            let token = page_token(port, &host);
            let authed = format!("{host}\r\nContent-Type: application/json\r\n{TOKEN_HEADER}: {token}");
            [
                request(
                    port,
                    &format!("POST /api/mouse/dpi HTTP/1.1\r\n{authed}"),
                    "{\"value\":800}",
                ),
                request(
                    port,
                    &format!("POST /api/mouse/dpi HTTP/1.1\r\n{authed}"),
                    "{\"value\":800,\"confirm\":true}",
                ),
            ]
        })
        .await
        .expect("requests");
        assert!(
            unconfirmed.starts_with("HTTP/1.1 400") && unconfirmed.contains("Nothing was sent"),
            "{unconfirmed}"
        );
        assert!(confirmed.starts_with("HTTP/1.1 200"), "{confirmed}");
        assert_eq!(frames.dpi.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    const TEST_KEYS: &[u8] = &[0x04, 0x1A];

    /// What a test keyboard received: the number of streamed effect frames, and the other calls in order.
    #[derive(Default)]
    struct KeyboardLog {
        streamed: std::sync::atomic::AtomicUsize,
        calls: Mutex<Vec<String>>,
    }

    /// A direct-mode keyboard whose frame carries [`TEST_KEYS`].
    struct DirectKeyboard(crate::devices::DeviceInfo, std::sync::Arc<KeyboardLog>);

    impl crate::devices::Device for DirectKeyboard {
        fn info(&self) -> &crate::devices::DeviceInfo {
            &self.0
        }
        fn device_type(&self) -> DeviceType {
            DeviceType::Keyboard
        }
        fn initialize(&mut self) -> Result<()> {
            Ok(())
        }
        fn close(&mut self) -> Result<()> {
            Ok(())
        }
        fn is_connected(&self) -> bool {
            true
        }
        fn send_raw(&mut self, _data: &[u8]) -> Result<()> {
            Ok(())
        }
        fn receive_raw(&mut self, _buf: &mut [u8]) -> Result<usize> {
            Ok(0)
        }
    }

    #[async_trait::async_trait]
    impl Keyboard for DirectKeyboard {
        async fn set_color(&mut self, color: Color) -> Result<()> {
            self.1.calls.lock().push(format!("color {color}"));
            Ok(())
        }
        async fn set_key_colors_direct(&mut self, key_colors: &[(KeyAddress, Color)]) -> Result<()> {
            let keys: Vec<String> = key_colors.iter().map(|(a, c)| format!("{}={c}", a.hid_code)).collect();
            self.1.calls.lock().push(format!("keys {}", keys.join(",")));
            Ok(())
        }
        fn direct_frame_keys(&self) -> Option<&'static [u8]> {
            Some(TEST_KEYS)
        }
        fn send_analog_setting(
            &mut self,
            setting: &crate::devices::keyboards::apex_pro_tkl_2023::AnalogSetting,
        ) -> Result<Option<Vec<u8>>> {
            use crate::devices::keyboards::apex_pro_tkl_2023::AnalogSetting;
            let line = match setting {
                AnalogSetting::Actuation { layer, tenths_mm } => format!("actuation {layer:?} all {tenths_mm:?}"),
                AnalogSetting::Thresholds { layer, keys } => format!("actuation {layer:?} {} keys", keys.len()),
                other => format!("{other:?}"),
            };
            self.1.calls.lock().push(line);
            Ok(None)
        }
        async fn stream_direct_frame(&mut self, _colors: &[(u8, Color)], _brightness: Option<f32>) -> Result<()> {
            self.1.streamed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }
        fn remember_direct_frame(&mut self, colors: &[(u8, Color)]) {
            self.1.calls.lock().push(format!("remember {}", colors.len()));
        }
    }

    /// Serve the editor with a [`DirectKeyboard`] that keeps nothing in the state store.
    async fn serve_test_keyboard() -> (u16, std::sync::Arc<KeyboardLog>) {
        serve_test_keyboard_as(0x1628).await
    }

    async fn serve_test_keyboard_as(product_id: u16) -> (u16, std::sync::Arc<KeyboardLog>) {
        let log = std::sync::Arc::new(KeyboardLog::default());
        let info = crate::devices::DeviceInfo {
            name: std::borrow::Cow::Borrowed("Test board"),
            device_type: DeviceType::Keyboard,
            vendor_id: 0x1038,
            product_id,
            interface_number: 1,
            usage_page: 0xFFC0,
            usage: 0x01,
            serial_number: None,
            manufacturer: None,
            path: "/test/board".to_string(),
        };
        let keyboard = KeyboardHandle {
            name: info.name.to_string(),
            device_id: None,
            has_screen: false,
            device: Mutex::new(Box::new(DirectKeyboard(info, std::sync::Arc::clone(&log)))),
        };
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.expect("bind");
        let port = listener.local_addr().expect("addr").port();
        tokio::spawn(serve(listener, Some(keyboard), None, None));
        (port, log)
    }

    /// POST `body` to `path` with the page's token; answers the raw reply.
    fn post(port: u16, path: &str, body: &str) -> String {
        let host = format!("Host: 127.0.0.1:{port}");
        let token = page_token(port, &host);
        request(
            port,
            &format!("POST {path} HTTP/1.1\r\n{host}\r\nContent-Type: application/json\r\n{TOKEN_HEADER}: {token}"),
            body,
        )
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_keys_and_effect_api_refuse_what_the_board_cannot_show() {
        let (port, log) = serve_test_keyboard().await;
        let replies = tokio::task::spawn_blocking(move || {
            [
                post(port, "/api/rgb/keys", r#"{"colors":{"5":"FF0000"}}"#),
                post(port, "/api/rgb/keys", r#"{"colors":{"4":"not-a-colour"}}"#),
                post(port, "/api/rgb/keys", r#"{"colors":{}}"#),
                post(port, "/api/rgb/effect", r#"{"name":"rainbow"}"#),
                post(port, "/api/rgb/effect", r#"{"name":"wave","speed":9}"#),
                post(port, "/api/rgb/effect", r#"{"name":"single"}"#),
            ]
        })
        .await
        .expect("requests");
        for reply in &replies {
            assert!(reply.starts_with("HTTP/1.1 400"), "{reply}");
        }
        assert!(log.calls.lock().is_empty(), "nothing reaches the board");

        let ok = tokio::task::spawn_blocking(move || {
            post(port, "/api/rgb/keys", r#"{"colors":{"4":"000000","26":"C400FF"}}"#)
        })
        .await
        .expect("request");
        assert!(ok.starts_with("HTTP/1.1 200"), "{ok}");
        assert_eq!(*log.calls.lock(), ["keys 4=#000000,26=#C400FF"]);
    }

    /// GET `path` with the page's token; answers the raw reply.
    fn get_with_token(port: u16, path: &str) -> String {
        let host = format!("Host: 127.0.0.1:{port}");
        let token = page_token(port, &host);
        request(
            port,
            &format!(
                "GET {path} HTTP/1.1
{host}
{TOKEN_HEADER}: {token}"
            ),
            "",
        )
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_keyboard_api_checks_the_slot_the_confirmation_and_the_keys_before_the_board() {
        let (port, log) = serve_test_keyboard().await;
        let all_keys = crate::devices::keyboards::apex_pro_tkl_2023::WIRED_2023_PROFILE_SLOTS
            .iter()
            .map(|hid| format!("\"{hid}\":12"))
            .collect::<Vec<_>>()
            .join(",");
        let full = format!(r#"{{"layer":0,"keys":{{{all_keys}}}}}"#);
        let (refused, accepted) = tokio::task::spawn_blocking(move || {
            let host = format!("Host: 127.0.0.1:{port}");
            let refused = [
                request(
                    port,
                    &format!(
                        "GET /api/keyboard HTTP/1.1
{host}"
                    ),
                    "",
                ),
                get_with_token(port, "/api/keyboard/profile?slot=5"),
                post(port, "/api/keyboard/profile", r#"{"slot":0,"profile":{}}"#),
                post(
                    port,
                    "/api/keyboard/profile",
                    r#"{"slot":7,"profile":{},"confirm":true}"#,
                ),
                post(
                    port,
                    "/api/keyboard/profile",
                    r#"{"slot":0,"profile":{"name":"x"},"confirm":true}"#,
                ),
                post(port, "/api/keyboard/actuation", r#"{"layer":1,"all":10}"#),
                post(port, "/api/keyboard/actuation", r#"{"layer":2,"all":10}"#),
                post(port, "/api/keyboard/actuation", r#"{"layer":0,"keys":{"26":10}}"#),
                post(port, "/api/keyboard/actuation", r#"{"layer":0,"all":41}"#),
                post(port, "/api/keyboard/actuation", r#"{"layer":0,"keys":{"232":10}}"#),
                post(port, "/api/keyboard/actuation", r#"{"layer":0,"keys":{"26":0}}"#),
                post(port, "/api/keyboard/actuation", r#"{"layer":0}"#),
            ];
            let accepted = [
                get_with_token(port, "/api/keyboard"),
                post(port, "/api/keyboard/actuation", r#"{"layer":0,"all":10}"#),
                post(port, "/api/keyboard/actuation", &full),
            ];
            (refused, accepted)
        })
        .await
        .expect("requests");
        assert!(refused[0].starts_with("HTTP/1.1 403"), "{}", refused[0]);
        for reply in &refused[1..] {
            assert!(reply.starts_with("HTTP/1.1 400"), "{reply}");
        }
        assert!(refused[2].contains("Nothing was sent"), "{}", refused[2]);
        for reply in &accepted {
            assert!(reply.starts_with("HTTP/1.1 200"), "{reply}");
        }
        assert!(accepted[0].contains("\"can_write_profile\":true"), "{}", accepted[0]);
        assert_eq!(
            *log.calls.lock(),
            ["actuation Primary 68 keys", "actuation Primary 68 keys"]
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_keyboard_without_on_board_profiles_refuses_the_keyboard_api() {
        // The original Apex Pro: no model-table row, so no Gen3 profile commands and no live actuation.
        let (port, log) = serve_test_keyboard_as(0x1610).await;
        let replies = tokio::task::spawn_blocking(move || {
            [
                get_with_token(port, "/api/keyboard/profile?slot=0"),
                post(
                    port,
                    "/api/keyboard/profile",
                    r#"{"slot":0,"profile":{},"confirm":true}"#,
                ),
                post(port, "/api/keyboard/actuation", r#"{"layer":0,"all":10}"#),
            ]
        })
        .await
        .expect("requests");
        for reply in &replies {
            assert!(reply.starts_with("HTTP/1.1 400"), "{reply}");
        }
        assert!(log.calls.lock().is_empty());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_frame_keys_and_effect_api_need_the_token_and_the_frame_lists_the_board_keys() {
        let (port, log) = serve_test_keyboard().await;
        let (refused, frame) = tokio::task::spawn_blocking(move || {
            let host = format!("Host: 127.0.0.1:{port}");
            let json = "Content-Type: application/json";
            let refused = [
                request(
                    port,
                    &format!("POST /api/rgb/effect HTTP/1.1\r\n{host}\r\n{json}"),
                    r#"{"name":"wave"}"#,
                ),
                request(port, &format!("GET /api/rgb/frame HTTP/1.1\r\n{host}"), ""),
                request(
                    port,
                    &format!("POST /api/rgb/keys HTTP/1.1\r\n{host}\r\n{json}"),
                    r#"{"colors":{"4":"FF0000"}}"#,
                ),
            ];
            let token = page_token(port, &host);
            let frame = request(
                port,
                &format!("GET /api/rgb/frame HTTP/1.1\r\n{host}\r\n{TOKEN_HEADER}: {token}"),
                "",
            );
            (refused, frame)
        })
        .await
        .expect("requests");
        for reply in &refused {
            assert!(reply.starts_with("HTTP/1.1 403"), "{reply}");
        }
        assert!(
            log.calls.lock().is_empty(),
            "nothing reaches the board without the token"
        );
        assert!(frame.starts_with("HTTP/1.1 200"), "{frame}");
        let body = frame.split("\r\n\r\n").nth(1).unwrap_or_default();
        let reply: serde_json::Value = serde_json::from_str(body).expect("frame JSON");
        assert_eq!(reply["keys"], serde_json::json!(TEST_KEYS));
        assert!(
            reply["brightness"].is_null(),
            "the test board dims in hardware: {reply}"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_colour_stops_the_running_effect_before_it_is_sent() {
        let (port, log) = serve_test_keyboard().await;
        let started = tokio::task::spawn_blocking(move || post(port, "/api/rgb/effect", r#"{"name":"wave"}"#))
            .await
            .expect("request");
        assert!(started.starts_with("HTTP/1.1 200"), "{started}");
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(
            log.streamed.load(std::sync::atomic::Ordering::SeqCst) > 0,
            "the effect streams"
        );

        let color = tokio::task::spawn_blocking(move || post(port, "/api/rgb/color", r#"{"color":"C400FF"}"#))
            .await
            .expect("request");
        assert!(color.starts_with("HTTP/1.1 200"), "{color}");
        assert_eq!(
            *log.calls.lock(),
            ["remember 2", "color #C400FF"],
            "the effect saves its last frame and stops before the colour"
        );
        let after = log.streamed.load(std::sync::atomic::Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert_eq!(
            log.streamed.load(std::sync::atomic::Ordering::SeqCst),
            after,
            "nothing streams any more"
        );
    }
}
