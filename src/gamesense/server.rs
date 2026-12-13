//! GameSense HTTP server implementation.

use axum::{
    Json, Router,
    extract::State,
    http::{HeaderValue, Method, StatusCode, header},
    routing::{get, post},
};
use parking_lot::RwLock;
use std::collections::HashMap;
#[cfg(unix)]
use std::fs;
use std::net::SocketAddr;
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::sync::Arc;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tracing::{debug, info};

use super::*;
use crate::{Error, Result};

/// Type alias for RGB callback functions.
type RgbCallback = Box<dyn Fn(&str, u8, u8, u8) + Send + Sync>;

/// Per-key colours from one event, as `(hid_usage, r, g, b)`.
type KeyCallback = Box<dyn Fn(&[(u8, u8, u8, u8)]) + Send + Sync>;

/// Columns of the GameSense `bitmap` grid (22 x 6, row-major, top left first).
const BITMAP_COLUMNS: usize = 22;

/// Shared server state.
struct ServerState {
    /// Registered games - pre-allocate capacity for typical usage
    games: HashMap<Arc<String>, GameMetadata>,

    /// Event bindings per game - use nested HashMap with better initial capacity
    bindings: HashMap<Arc<String>, HashMap<Arc<String>, EventBinding>>,

    /// Last event values - optimize for frequent access
    event_values: HashMap<Arc<String>, HashMap<Arc<String>, i32>>,

    /// Callback for RGB updates.
    rgb_callback: Option<RgbCallback>,

    /// Callback for per-key colours (context colours and bitmaps).
    key_callback: Option<KeyCallback>,

    /// File the registered games and bindings are kept in, so they outlive a server restart.
    store: Option<Arc<Store>>,
}

/// The store file, and what serialises writes to it.
struct Store {
    path: std::path::PathBuf,
    /// A save is queued and has not taken its snapshot yet, so further changes ride along with it.
    pending: std::sync::atomic::AtomicBool,
    write_lock: parking_lot::Mutex<()>,
}

impl Store {
    fn new(path: std::path::PathBuf) -> Self {
        Self {
            path,
            pending: std::sync::atomic::AtomicBool::new(false),
            write_lock: parking_lot::Mutex::new(()),
        }
    }

    /// Replace the file atomically: write a sibling temp file, sync it, rename it over the target, so a daemon
    /// killed mid-save leaves the previous file intact.
    fn write(&self, stored: &Stored) -> Result<()> {
        let tmp = self.path.with_extension("json.tmp");
        GameSenseServer::write_secure_json(&tmp, &serde_json::to_value(stored)?)?;
        // Write access: Windows refuses `sync_all` on a read-only handle.
        std::fs::OpenOptions::new().write(true).open(&tmp)?.sync_all()?;
        std::fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

/// Save the games and bindings off the request path: the snapshot is taken on a blocking thread under the store's
/// write lock, so the state lock is never held across disk IO and the newest snapshot is always written last.
fn schedule_save(state: &AppState) {
    use std::sync::atomic::Ordering;
    let Some(store) = state.read().store.clone() else {
        return;
    };
    if store.pending.swap(true, Ordering::SeqCst) {
        return;
    }
    let state = Arc::clone(state);
    tokio::task::spawn_blocking(move || {
        let _guard = store.write_lock.lock();
        store.pending.store(false, Ordering::SeqCst);
        let stored = state.read().snapshot();
        if let Err(e) = store.write(&stored) {
            tracing::warn!("Failed to save GameSense bindings to {:?}: {}", store.path, e);
        }
    });
}

/// What the store file holds. Games send their bindings once at startup, so losing them on a restart would leave
/// a running game's events with nothing to drive.
#[derive(Default, Deserialize, Serialize)]
struct Stored {
    games: Vec<GameMetadata>,
    bindings: Vec<EventBinding>,
}

impl ServerState {
    /// Load a store file written by [`Self::save`]; a missing or unreadable file leaves the state empty.
    fn load(&mut self, path: &std::path::Path) {
        let stored: Stored = match std::fs::read(path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(stored) => stored,
                Err(e) => {
                    tracing::warn!("Ignoring unreadable GameSense store {:?}: {}", path, e);
                    return;
                }
            },
            Err(_) => return,
        };
        for game in stored.games {
            self.games.insert(Arc::new(game.game.clone()), game);
        }
        for binding in stored.bindings {
            self.bindings
                .entry(Arc::new(binding.game.clone()))
                .or_default()
                .insert(Arc::new(binding.event.clone()), binding);
        }
    }

    /// The games and bindings, as the store file holds them.
    fn snapshot(&self) -> Stored {
        Stored {
            games: self.games.values().cloned().collect(),
            bindings: self
                .bindings
                .values()
                .flat_map(|events| events.values().cloned())
                .collect(),
        }
    }
}

impl Default for ServerState {
    fn default() -> Self {
        Self {
            // Pre-allocate reasonable capacity for typical gaming scenarios
            games: HashMap::with_capacity(8),
            bindings: HashMap::with_capacity(8),
            event_values: HashMap::with_capacity(8),
            rgb_callback: None,
            key_callback: None,
            store: None,
        }
    }
}

/// GameSense-compatible HTTP server.
pub struct GameSenseServer {
    state: Arc<RwLock<ServerState>>,
    bind_addr: SocketAddr,
}

impl GameSenseServer {
    pub fn new(host: &str, port: u16) -> Result<Self> {
        let addr: SocketAddr = format!("{}:{}", host, port)
            .parse()
            .map_err(|e| Error::GameSense(format!("Invalid bind address: {}", e)))?;

        Ok(Self {
            state: Arc::new(RwLock::new(ServerState::default())),
            bind_addr: addr,
        })
    }

    /// Keep registered games and bindings in `path`, loading what an earlier run left there.
    pub fn with_store(self, path: std::path::PathBuf) -> Self {
        {
            let mut state = self.state.write();
            state.load(&path);
            state.store = Some(Arc::new(Store::new(path)));
        }
        self
    }

    /// Set a callback for RGB color changes.
    pub async fn set_rgb_callback<F>(&self, callback: F)
    where
        F: Fn(&str, u8, u8, u8) + Send + Sync + 'static,
    {
        let mut state = self.state.write();
        state.rgb_callback = Some(Box::new(callback));
    }

    /// Set a callback for per-key colours, called with `(hid_usage, r, g, b)` for each key an event lights.
    pub async fn set_key_callback<F>(&self, callback: F)
    where
        F: Fn(&[(u8, u8, u8, u8)]) + Send + Sync + 'static,
    {
        self.state.write().key_callback = Some(Box::new(callback));
    }

    /// Build the router.
    fn router(&self) -> Router {
        let state = self.state.clone();

        Router::new()
            // GameSense SDK endpoints
            .route("/game_metadata", post(register_game))
            .route("/bind_game_event", post(bind_event))
            .route("/register_game_event", post(bind_event))
            .route("/game_event", post(game_event))
            .route("/game_heartbeat", post(heartbeat))
            .route("/remove_game", post(remove_game))
            .route("/remove_game_event", post(remove_event))
            // Info endpoint
            .route("/", get(server_info))
            .layer(
                CorsLayer::new()
                    .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
                    .allow_headers([header::CONTENT_TYPE])
                    .allow_origin(AllowOrigin::predicate(|origin: &HeaderValue, _parts: &_| {
                        is_origin_allowed(origin)
                    })),
            )
            .with_state(state)
    }

    /// Start the server.
    pub async fn run(&self) -> Result<()> {
        let router = self.router();

        info!("GameSense server listening on {}", self.bind_addr);

        // Write the coreProps.json file for game discovery
        self.write_core_props().await?;

        let listener = tokio::net::TcpListener::bind(self.bind_addr).await?;
        axum::serve(listener, router).await?;

        Ok(())
    }

    /// Write coreProps.json for game SDK discovery.
    async fn write_core_props(&self) -> Result<()> {
        let props = serde_json::json!({
            "address": format!("127.0.0.1:{}", self.bind_addr.port())
        });

        // Standard location for SteelSeries Engine
        #[cfg(target_os = "linux")]
        let path = std::path::PathBuf::from("/tmp/steelseries-engine/coreProps.json");

        #[cfg(target_os = "windows")]
        let path = {
            let programdata = std::env::var("PROGRAMDATA").unwrap_or_default();
            std::path::PathBuf::from(programdata)
                .join("SteelSeries")
                .join("SteelSeries Engine 3")
                .join("coreProps.json")
        };

        #[cfg(target_os = "macos")]
        let path = std::path::PathBuf::from("/Library/Application Support/SteelSeries Engine 3/coreProps.json");

        Self::write_secure_json(&path, &props)
    }

    /// Securely write JSON content to a file, ensuring correct permissions and ownership.
    fn write_secure_json(path: &std::path::Path, content: &serde_json::Value) -> Result<()> {
        #[cfg(unix)]
        {
            // Secure directory creation for /tmp usage
            if let Some(parent) = path.parent() {
                if parent.exists() {
                    let metadata = fs::symlink_metadata(parent)?;

                    // Verify it is a directory and not a symlink
                    if !metadata.is_dir() {
                        return Err(Error::GameSense(format!(
                            "Security error: {:?} is not a directory",
                            parent
                        )));
                    }

                    // Verify ownership (must be owned by us)
                    if metadata.uid() != rustix::process::getuid().as_raw() {
                        return Err(Error::GameSense(format!(
                            "Security error: {:?} is not owned by the current user",
                            parent
                        )));
                    }
                } else {
                    // Create with strict permissions (rwx------)
                    fs::DirBuilder::new().recursive(true).mode(0o700).create(parent)?;
                }
            }

            // Secure file write
            let mut options = fs::OpenOptions::new();
            options.write(true).create(true).truncate(true);

            // Set file creation mode to 600 (rw-------)
            options.mode(0o600);

            // Do not follow symlinks for the file itself
            options.custom_flags(libc::O_NOFOLLOW);

            let file = options.open(path)?;

            // Ensure file permissions are 600 (rw-------) even if file already existed
            let mut perms = file.metadata()?.permissions();
            perms.set_mode(0o600);
            file.set_permissions(perms)?;

            // Write content
            serde_json::to_writer_pretty(file, content)?;
            debug!("Wrote secure JSON to {:?}", path);
        }

        #[cfg(not(unix))]
        {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }

            // Fallback for non-unix platforms
            let json = serde_json::to_string_pretty(content)?;
            crate::fs_utils::secure_write(path, json.as_bytes())?;

            debug!("Wrote JSON to {:?}", path);
        }

        Ok(())
    }

    /// Get the server address.
    pub fn address(&self) -> SocketAddr {
        self.bind_addr
    }
}

type AppState = Arc<RwLock<ServerState>>;

/// Check if an origin is allowed for GameSense API.
fn is_origin_allowed(origin: &HeaderValue) -> bool {
    // Origin header must be valid UTF-8 and a valid URI
    let Ok(origin_str) = origin.to_str() else {
        return false;
    };

    // Parse as URI to safely extract host
    let Ok(uri) = origin_str.parse::<axum::http::Uri>() else {
        return false;
    };

    // Strictly validate host and ensure it doesn't contain a colon (port bypass)
    // Note: URI parser might sometimes treat 'localhost:evil.com' as host='localhost'
    // with a non-numeric port that it then ignores or misinterprets.
    // We also check for any characters that shouldn't be in a clean hostname.
    match uri.host() {
        Some(host) => {
            // Check for standard local hosts.
            // Note: uri.host() typically strips brackets from IPv6 addresses, but we check both
            // to be safe across different versions/implementations.
            let is_allowed_host = host == "localhost" || host == "127.0.0.1" || host == "::1" || host == "[::1]";

            // Additional check: ensure the full authority doesn't have suspicious characters
            // and if a port is present, it must be numeric.
            let is_clean = if let Some(auth) = uri.authority() {
                let auth_str = auth.as_str();
                // Find the port separator, taking into account IPv6 brackets
                let port_start = if auth_str.starts_with('[') {
                    auth_str.find("]:").map(|i| i + 1)
                } else {
                    auth_str.find(':')
                };

                if let Some(port_idx) = port_start {
                    let port_part = &auth_str[port_idx + 1..];
                    !port_part.is_empty() && port_part.chars().all(|c| c.is_ascii_digit())
                } else {
                    true
                }
            } else {
                true
            };

            is_allowed_host && is_clean
        }
        None => false,
    }
}

/// Server info endpoint.
async fn server_info() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "address": "127.0.0.1",
        "encrypted_address": null,
        "sse_address": null,
        "version": "4.0.0"
    }))
}

/// Register a game.
async fn register_game(
    State(state): State<AppState>,
    Json(metadata): Json<GameMetadata>,
) -> (StatusCode, Json<ApiResponse>) {
    let app = Arc::clone(&state);
    let mut state = state.write();

    info!("Registering game: {} ({})", metadata.game_display_name, metadata.game);

    state.games.insert(Arc::new(metadata.game.clone()), metadata);
    drop(state);
    schedule_save(&app);

    (StatusCode::OK, Json(ApiResponse::success()))
}

/// Bind or register an event handler.
async fn bind_event(
    State(state): State<AppState>,
    Json(binding): Json<EventBinding>,
) -> (StatusCode, Json<ApiResponse>) {
    let app = Arc::clone(&state);
    let mut state = state.write();

    debug!("Binding event: {}:{}", binding.game, binding.event);

    // Reuse existing Arc<String> keys to avoid allocations on hot paths
    let game_key = state
        .games
        .get_key_value(&binding.game)
        .map(|(k, _)| Arc::clone(k))
        .or_else(|| state.bindings.get_key_value(&binding.game).map(|(k, _)| Arc::clone(k)))
        .unwrap_or_else(|| Arc::new(binding.game.clone()));

    let game_bindings = state.bindings.entry(game_key).or_default();

    let event_key = game_bindings
        .get_key_value(&binding.event)
        .map(|(k, _)| Arc::clone(k))
        .unwrap_or_else(|| Arc::new(binding.event.clone()));

    game_bindings.insert(event_key, binding);
    drop(state);
    schedule_save(&app);

    (StatusCode::OK, Json(ApiResponse::success()))
}

/// Handle a game event.
async fn game_event(State(state): State<AppState>, Json(event): Json<GameEvent>) -> (StatusCode, Json<ApiResponse>) {
    debug!("Game event: {}:{} = {}", event.game, event.event, event.data.value);

    // Store the event value with write lock (brief critical section)
    {
        let mut state_write = state.write();

        let game_key = state_write
            .bindings
            .get_key_value(&event.game)
            .map(|(k, _)| Arc::clone(k))
            .or_else(|| state_write.games.get_key_value(&event.game).map(|(k, _)| Arc::clone(k)))
            .unwrap_or_else(|| Arc::new(event.game.clone()));

        let game_events = state_write.event_values.entry(game_key).or_default();

        let event_key = game_events
            .get_key_value(&event.event)
            .map(|(k, _)| Arc::clone(k))
            .unwrap_or_else(|| Arc::new(event.event.clone()));

        game_events.insert(event_key, event.data.value);
    } // Write lock released here

    // Process handlers with read lock to allow concurrent event handling
    let state_read = state.read();
    if let Some(game_bindings) = state_read.bindings.get(&event.game)
        && let Some(binding) = game_bindings.get(&event.event)
    {
        for handler in &binding.handlers {
            process_handler(handler, event.data.value, &state_read);
            if let Some(ref callback) = state_read.key_callback {
                let keys = key_colors(handler, event.data.frame.as_ref(), game_bindings);
                if !keys.is_empty() {
                    callback(&keys);
                }
            }
        }
    }

    (StatusCode::OK, Json(ApiResponse::success()))
}

/// Process a handler with the given value.
fn process_handler(handler: &Handler, value: i32, state: &ServerState) {
    match handler {
        Handler::RgbPerKeyZones {
            zone: Some(zone),
            color: Some(color),
            ..
        }
        | Handler::Keyboard { zone, color, .. } => {
            if let Some((r, g, b)) = compute_color(color, value) {
                debug!("Setting {} to RGB({}, {}, {})", zone, r, g, b);
                if let Some(ref callback) = state.rgb_callback {
                    callback(zone, r, g, b);
                }
            }
        }
        Handler::Screen { zone, datas } => {
            debug!("Screen update for zone {}: {:?}", zone, datas);
        }
        Handler::Tactile { zone, mode } => {
            debug!("Tactile event for zone {}: {:?}", zone, mode);
        }
        Handler::RgbPerKeyZones { .. } | Handler::Unsupported => {}
    }
}

/// Per-key colours a `context-color`, `bitmap` or `partial-bitmap` handler draws from an event's context frame.
fn key_colors(
    handler: &Handler,
    frame: Option<&HashMap<String, serde_json::Value>>,
    game_bindings: &HashMap<Arc<String>, EventBinding>,
) -> Vec<(u8, u8, u8, u8)> {
    let (
        Handler::RgbPerKeyZones {
            mode: Some(mode),
            custom_zone_keys,
            context_frame_key,
            excluded_events,
            ..
        },
        Some(frame),
    ) = (handler, frame)
    else {
        return Vec::new();
    };
    match mode.as_str() {
        "context-color" => context_color_keys(custom_zone_keys, context_frame_key.as_deref(), frame),
        "bitmap" => bitmap_frame_keys(frame, &[]),
        "partial-bitmap" => {
            // The frame's own `excluded-events` overrides the handler's.
            let excluded: Vec<&str> = match frame.get("excluded-events").and_then(serde_json::Value::as_array) {
                Some(events) => events.iter().filter_map(serde_json::Value::as_str).collect(),
                None => excluded_events.iter().map(String::as_str).collect(),
            };
            bitmap_frame_keys(frame, &bound_keys(&excluded, game_bindings))
        }
        _ => Vec::new(),
    }
}

/// `keys` in the `{red, green, blue}` colour the frame holds under `frame_key`.
fn context_color_keys(
    keys: &[u8],
    frame_key: Option<&str>,
    frame: &HashMap<String, serde_json::Value>,
) -> Vec<(u8, u8, u8, u8)> {
    let Some(color) = frame_key.and_then(|key| frame.get(key)) else {
        return Vec::new();
    };
    let channel = |name: &str| {
        color
            .get(name)
            .and_then(serde_json::Value::as_u64)
            .map(|v| v.min(255) as u8)
    };
    match (channel("red"), channel("green"), channel("blue")) {
        (Some(r), Some(g), Some(b)) => keys.iter().map(|&hid| (hid, r, g, b)).collect(),
        _ => Vec::new(),
    }
}

/// The `custom-zone-keys` bound to `events`.
fn bound_keys(events: &[&str], game_bindings: &HashMap<Arc<String>, EventBinding>) -> Vec<u8> {
    events
        .iter()
        .filter_map(|event| game_bindings.get(&event.to_string()))
        .flat_map(|binding| &binding.handlers)
        .flat_map(|handler| match handler {
            Handler::RgbPerKeyZones { custom_zone_keys, .. } => custom_zone_keys.as_slice(),
            _ => &[],
        })
        .copied()
        .collect()
}

/// The frame's `bitmap` mapped onto keys, leaving out `skipped`.
fn bitmap_frame_keys(frame: &HashMap<String, serde_json::Value>, skipped: &[u8]) -> Vec<(u8, u8, u8, u8)> {
    match frame.get("bitmap").and_then(serde_json::Value::as_array) {
        Some(bitmap) => bitmap_keys(bitmap, skipped),
        None => Vec::new(),
    }
}

/// Map a GameSense 22 x 6 bitmap onto keys, leaving out `skipped`.
///
/// shortcut: positions come from the TKL grid, so the bitmap's numpad columns (18-21) light nothing; give
/// full-size boards their own grid when one gets per-key frames.
fn bitmap_keys(bitmap: &[serde_json::Value], skipped: &[u8]) -> Vec<(u8, u8, u8, u8)> {
    let mut keys = Vec::new();
    for (row, usages) in crate::devices::key_mapping::TKL_KEY_GRID.iter().enumerate() {
        for (column, &hid) in usages.iter().enumerate() {
            if hid == 0 || skipped.contains(&hid) {
                continue;
            }
            let Some(rgb) = bitmap
                .get(row * BITMAP_COLUMNS + column)
                .and_then(serde_json::Value::as_array)
            else {
                continue;
            };
            let channel = |i: usize| rgb.get(i).and_then(serde_json::Value::as_u64).map(|v| v.min(255) as u8);
            if let (Some(r), Some(g), Some(b)) = (channel(0), channel(1), channel(2)) {
                keys.push((hid, r, g, b));
            }
        }
    }
    keys
}

/// Compute color from handler and value.
fn compute_color(color: &ColorHandler, value: i32) -> Option<(u8, u8, u8)> {
    match color {
        ColorHandler::Static { red, green, blue } => Some((*red, *green, *blue)),

        ColorHandler::Gradient { gradient } => {
            let val = value.clamp(0, 100);
            let r = gradient.zero.red as i32 + ((gradient.hundred.red as i32 - gradient.zero.red as i32) * val) / 100;
            let g =
                gradient.zero.green as i32 + ((gradient.hundred.green as i32 - gradient.zero.green as i32) * val) / 100;
            let b =
                gradient.zero.blue as i32 + ((gradient.hundred.blue as i32 - gradient.zero.blue as i32) * val) / 100;
            Some((r as u8, g as u8, b as u8))
        }

        ColorHandler::Range { color: ranges } => {
            for range in ranges {
                if value >= range.low && value <= range.high {
                    return Some((range.color.red, range.color.green, range.color.blue));
                }
            }
            None
        }
    }
}

/// Handle heartbeat.
async fn heartbeat(State(_state): State<AppState>, Json(hb): Json<Heartbeat>) -> (StatusCode, Json<ApiResponse>) {
    debug!("Heartbeat from: {}", hb.game);
    (StatusCode::OK, Json(ApiResponse::success()))
}

/// Remove a game.
async fn remove_game(State(state): State<AppState>, Json(req): Json<RemoveGame>) -> (StatusCode, Json<ApiResponse>) {
    let app = Arc::clone(&state);
    let mut state = state.write();

    info!("Removing game: {}", req.game);

    state.games.remove(&req.game);
    state.bindings.remove(&req.game);
    state.event_values.remove(&req.game);
    drop(state);
    schedule_save(&app);

    (StatusCode::OK, Json(ApiResponse::success()))
}

/// Remove an event.
async fn remove_event(State(state): State<AppState>, Json(req): Json<RemoveEvent>) -> (StatusCode, Json<ApiResponse>) {
    let app = Arc::clone(&state);
    let mut state = state.write();

    debug!("Removing event: {}:{}", req.game, req.event);

    if let Some(game_bindings) = state.bindings.get_mut(&req.game) {
        game_bindings.remove(&req.event);
    }
    drop(state);
    schedule_save(&app);

    (StatusCode::OK, Json(ApiResponse::success()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bindings shaped like Terraria's (captured from tModLoader): a per-key context colour on W and the
    /// partial bitmap background that excludes it.
    fn terraria_bindings() -> HashMap<Arc<String>, EventBinding> {
        let up: EventBinding = serde_json::from_str(
            r#"{"game":"TERRARIA","event":"KEY_UP","min_value":0,"max_value":10,"icon_id":0,"handlers":[{"mode":"context-color","device-type":"rgb-per-key-zones","custom-zone-keys":[26],"context-frame-key":"Up","value_optional":true,"$type":"SteelSeries.GameSense.ContextColorEventHandlerType"}],"default_display_name":"Up","$type":"SteelSeries.GameSense.Bind_Event"}"#,
        )
        .unwrap();
        let rainbows: EventBinding = serde_json::from_str(
            r#"{"game":"TERRARIA","event":"DO_RAINBOWS","min_value":0,"max_value":10,"icon_id":0,"handlers":[{"device-type":"rgb-per-key-zones","mode":"partial-bitmap","value_optional":true,"excluded-events":["KEY_UP"]}],"$type":"SteelSeries.GameSense.Bind_Event"}"#,
        )
        .unwrap();
        [up, rainbows]
            .into_iter()
            .map(|b| (Arc::new(b.event.clone()), b))
            .collect()
    }

    #[test]
    fn bindings_survive_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gamesense.json");
        let mut first = ServerState::default();
        for (event, binding) in terraria_bindings() {
            first
                .bindings
                .entry(Arc::new("TERRARIA".to_string()))
                .or_default()
                .insert(event, binding);
        }
        Store::new(path.clone()).write(&first.snapshot()).unwrap();
        assert!(!path.with_extension("json.tmp").exists());

        let mut second = ServerState::default();
        second.load(&path);
        let events = &second.bindings[&"TERRARIA".to_string()];
        assert_eq!(events.len(), 2);
        assert!(matches!(
            &events[&"KEY_UP".to_string()].handlers[0],
            Handler::RgbPerKeyZones { custom_zone_keys, .. } if custom_zone_keys == &[0x1A]
        ));
    }

    #[tokio::test]
    async fn a_scheduled_save_writes_the_latest_state() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gamesense.json");
        let server = GameSenseServer::new("127.0.0.1", 0).unwrap().with_store(path.clone());
        for (event, binding) in terraria_bindings() {
            server
                .state
                .write()
                .bindings
                .entry(Arc::new("TERRARIA".to_string()))
                .or_default()
                .insert(event, binding);
            schedule_save(&server.state);
        }
        // Wait for the queued save; the write lock is free once it has finished.
        for _ in 0..100 {
            if path.exists()
                && !server
                    .state
                    .read()
                    .store
                    .as_ref()
                    .unwrap()
                    .pending
                    .load(std::sync::atomic::Ordering::SeqCst)
            {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        // A save still writing holds the write lock; wait it out.
        let store = server.state.read().store.clone().unwrap();
        drop(store.write_lock.lock());
        let mut reloaded = ServerState::default();
        reloaded.load(&path);
        assert_eq!(reloaded.bindings[&"TERRARIA".to_string()].len(), 2);
    }

    #[test]
    fn terraria_requests_parse() {
        let metadata: GameMetadata = serde_json::from_str(
            r#"{"game":"TERRARIA","game_display_name":"Terraria","icon_color_id":3,"$type":"SteelSeries.GameSense.Register_Game"}"#,
        )
        .unwrap();
        assert_eq!(metadata.developer, "");
        let zoned: EventBinding = serde_json::from_str(
            r#"{"game":"TERRARIA","event":"ZONE1","handlers":[{"mode":"context-color","device-type":"rgb-zoned-device","zone":"one","context-frame-key":"zone1","value_optional":true}]}"#,
        )
        .unwrap();
        assert!(matches!(zoned.handlers[0], Handler::Unsupported));
        let event: GameEvent = serde_json::from_str(
            r#"{"event":"KEY_UP","data":{"frame":{"Up":{"red":128,"green":128,"blue":128}}},"game":"TERRARIA"}"#,
        )
        .unwrap();
        assert_eq!(event.data.value, 0);
    }

    #[test]
    fn a_context_colour_lights_the_bound_keys() {
        let bindings = terraria_bindings();
        let frame: HashMap<String, serde_json::Value> =
            serde_json::from_str(r#"{"Up":{"red":10,"green":20,"blue":300}}"#).unwrap();
        let handler = &bindings[&"KEY_UP".to_string()].handlers[0];
        assert_eq!(key_colors(handler, Some(&frame), &bindings), vec![(0x1A, 10, 20, 255)]);
    }

    #[test]
    fn a_partial_bitmap_maps_the_grid_and_skips_excluded_keys() {
        let bindings = terraria_bindings();
        // Each cell's red channel is its index, so a key's colour names the cell it came from.
        let bitmap: Vec<[usize; 3]> = (0..132).map(|i| [i, 0, 0]).collect();
        let frame: HashMap<String, serde_json::Value> = [("bitmap".to_string(), serde_json::json!(bitmap))]
            .into_iter()
            .collect();
        let handler = &bindings[&"DO_RAINBOWS".to_string()].handlers[0];
        let keys = key_colors(handler, Some(&frame), &bindings);
        let red_of = |hid: u8| keys.iter().find(|k| k.0 == hid).map(|k| k.1);
        assert_eq!(red_of(0x29), Some(0)); // Esc: top left
        assert_eq!(red_of(0x14), Some((2 * BITMAP_COLUMNS + 1) as u8)); // Q: row 2, column 1
        assert_eq!(red_of(0x4F), Some((5 * BITMAP_COLUMNS + 17) as u8)); // Right arrow: bottom right of the TKL
        assert_eq!(red_of(0x1A), None, "W is bound to KEY_UP, which the bitmap excludes");

        // An `excluded-events` in the frame replaces the handler's list.
        let mut frame = frame;
        frame.insert("excluded-events".to_string(), serde_json::json!([]));
        assert!(key_colors(handler, Some(&frame), &bindings).iter().any(|k| k.0 == 0x1A));
    }

    /// Serve the router on an ephemeral port (without `run`, so coreProps.json is never written)
    /// and return the raw response head for a `GET /` carrying the given `Origin`.
    async fn get_with_origin(origin: &str) -> String {
        use std::io::{Read, Write};

        let server = GameSenseServer::new("127.0.0.1", 0).unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let router = server.router();
        let serve = tokio::spawn(async move { axum::serve(listener, router).await });

        let origin = origin.to_string();
        let response = tokio::task::spawn_blocking(move || {
            let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            let request =
                format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: {origin}\r\nConnection: close\r\n\r\n");
            stream.write_all(request.as_bytes()).unwrap();
            let mut response = String::new();
            stream.read_to_string(&mut response).unwrap();
            response
        })
        .await
        .unwrap();
        serve.abort();
        response.to_lowercase()
    }

    #[tokio::test]
    async fn test_cors_rejects_foreign_origin() {
        let response = get_with_origin("http://evil.example").await;
        assert!(response.starts_with("http/1.1 200"), "unexpected response: {response}");
        assert!(
            !response.contains("access-control-allow-origin"),
            "foreign origin must not receive CORS headers: {response}"
        );
    }

    #[tokio::test]
    async fn test_cors_allows_localhost_origins() {
        for origin in ["http://localhost:3000", "http://127.0.0.1:3000"] {
            let response = get_with_origin(origin).await;
            assert!(
                response.contains(&format!("access-control-allow-origin: {origin}")),
                "{origin} should be allowed: {response}"
            );
        }
    }

    #[test]
    fn test_compute_color_static() {
        let handler = ColorHandler::Static {
            red: 255,
            green: 0,
            blue: 0,
        };

        let (r, g, b) = compute_color(&handler, 50).unwrap();
        assert_eq!(r, 255);
        assert_eq!(g, 0);
        assert_eq!(b, 0);
    }

    #[test]
    fn test_server_new() {
        // Valid address
        let server = GameSenseServer::new("127.0.0.1", 0);
        assert!(server.is_ok());
        assert_eq!(server.unwrap().address().ip().to_string(), "127.0.0.1");

        // Valid IPv6 address
        let server_v6 = GameSenseServer::new("[::1]", 0);
        assert!(server_v6.is_ok());
        assert_eq!(server_v6.unwrap().address().ip().to_string(), "::1");
    }

    #[test]
    fn test_server_new_invalid_address() {
        // Invalid host
        let result = GameSenseServer::new("invalid_host", 8080);
        assert!(matches!(result, Err(Error::GameSense(ref m)) if m.contains("Invalid bind address")));

        // Empty host
        let result = GameSenseServer::new("", 8080);
        assert!(matches!(result, Err(Error::GameSense(ref m)) if m.contains("Invalid bind address")));

        // Invalid IP format
        let result = GameSenseServer::new("127.0.0.1.1", 8080);
        assert!(matches!(result, Err(Error::GameSense(ref m)) if m.contains("Invalid bind address")));
    }

    #[test]
    fn test_compute_color_gradient() {
        let handler = ColorHandler::Gradient {
            gradient: GradientSpec {
                zero: ColorSpec {
                    red: 255,
                    green: 0,
                    blue: 0,
                },
                hundred: ColorSpec {
                    red: 0,
                    green: 255,
                    blue: 0,
                },
            },
        };

        // At value 0, should be red
        let (r, g, b) = compute_color(&handler, 0).unwrap();
        assert_eq!(r, 255);
        assert_eq!(g, 0);
        assert_eq!(b, 0);

        // At value 100, should be green
        let (r, g, b) = compute_color(&handler, 100).unwrap();
        assert_eq!(r, 0);
        assert_eq!(g, 255);
        assert_eq!(b, 0);

        // At value 50, should be blend
        let (r, g, b) = compute_color(&handler, 50).unwrap();
        assert!(r > 100 && r < 150);
        assert!(g > 100 && g < 150);
        assert_eq!(b, 0);
    }

    #[test]
    fn test_compute_color_range() {
        let handler = ColorHandler::Range {
            color: vec![
                RangeColor {
                    low: 0,
                    high: 25,
                    color: ColorSpec {
                        red: 255,
                        green: 0,
                        blue: 0,
                    },
                },
                RangeColor {
                    low: 26,
                    high: 75,
                    color: ColorSpec {
                        red: 255,
                        green: 255,
                        blue: 0,
                    },
                },
                RangeColor {
                    low: 76,
                    high: 100,
                    color: ColorSpec {
                        red: 0,
                        green: 255,
                        blue: 0,
                    },
                },
            ],
        };

        // Test first range
        let (r, g, b) = compute_color(&handler, 10).unwrap();
        assert_eq!(r, 255);
        assert_eq!(g, 0);
        assert_eq!(b, 0);

        // Test second range
        let (r, g, b) = compute_color(&handler, 50).unwrap();
        assert_eq!(r, 255);
        assert_eq!(g, 255);
        assert_eq!(b, 0);

        // Test third range
        let (r, g, b) = compute_color(&handler, 90).unwrap();
        assert_eq!(r, 0);
        assert_eq!(g, 255);
        assert_eq!(b, 0);

        // Test value outside ranges
        assert!(compute_color(&handler, 150).is_none());
    }

    #[test]
    fn test_cors_origin_predicate() {
        use axum::http::HeaderValue;

        // Allowed origins
        assert!(is_origin_allowed(&HeaderValue::from_static("http://localhost")));
        assert!(is_origin_allowed(&HeaderValue::from_static("https://localhost")));
        assert!(is_origin_allowed(&HeaderValue::from_static("http://localhost:8080")));
        assert!(is_origin_allowed(&HeaderValue::from_static("http://127.0.0.1")));
        assert!(is_origin_allowed(&HeaderValue::from_static("http://127.0.0.1:3000")));
        assert!(is_origin_allowed(&HeaderValue::from_static("http://[::1]")));
        assert!(is_origin_allowed(&HeaderValue::from_static("http://[::1]:1234")));

        // Malicious or invalid origins
        assert!(!is_origin_allowed(&HeaderValue::from_static(
            "http://localhost.evil.com"
        )));
        assert!(!is_origin_allowed(&HeaderValue::from_static(
            "http://127.0.0.1.attacker.com"
        )));
        assert!(!is_origin_allowed(&HeaderValue::from_static(
            "http://localhost:evil.com"
        )));
        assert!(!is_origin_allowed(&HeaderValue::from_static("http://not-localhost")));
        assert!(!is_origin_allowed(&HeaderValue::from_static("http://192.168.1.1")));
        assert!(!is_origin_allowed(&HeaderValue::from_static("null")));
        assert!(!is_origin_allowed(&HeaderValue::from_static("")));
    }

    #[test]
    #[cfg(unix)]
    fn test_secure_json_write() -> Result<()> {
        let temp_dir = std::env::temp_dir().join("test_gamesense_secure");
        let target_path = temp_dir.join("coreProps.json");

        // Cleanup
        if temp_dir.exists() {
            std::fs::remove_dir_all(&temp_dir)?;
        }

        // Write content
        let props = serde_json::json!({ "test": true });

        // This should create the directory securely and write the file
        GameSenseServer::write_secure_json(&target_path, &props)?;

        // Verify directory
        let metadata = std::fs::symlink_metadata(&temp_dir)?;
        assert!(metadata.is_dir());
        assert_eq!(metadata.uid(), rustix::process::getuid().as_raw());
        // Verify secure permissions (0o700)
        assert_eq!(metadata.permissions().mode() & 0o777, 0o700);

        // Verify file
        let file_metadata = std::fs::symlink_metadata(&target_path)?;
        // Verify secure permissions (0o600)
        assert_eq!(file_metadata.permissions().mode() & 0o777, 0o600);
        assert!(!file_metadata.file_type().is_symlink());

        // Cleanup
        std::fs::remove_dir_all(&temp_dir)?;

        Ok(())
    }
}
