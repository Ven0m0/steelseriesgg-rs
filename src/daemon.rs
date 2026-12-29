use tracing::{debug, info, warn};

use crate::cli::parse_zone_number;
use crate::deduped_devices;

use steelseries_gg::Result;
use steelseries_gg::config::{Config, HeadsetConfig, OledConfig, OledMode};
use steelseries_gg::device_state::{DeviceId, DeviceStateStore, KeyboardState};
use steelseries_gg::devices::headsets::Headset;
use steelseries_gg::devices::hid_reports::Apex2022DisplayCommand;
use steelseries_gg::devices::keyboards::Keyboard;
use steelseries_gg::devices::keyboards::model_caps::model_caps;
use steelseries_gg::devices::keyboards::models::keyboard_model;
use steelseries_gg::devices::keyboards::oled::{self, OLED_FRAME_LEN};
use steelseries_gg::devices::{
    DeviceInfo, DeviceManager, DeviceType,
    discovery::{DeviceFingerprint, HotPlugEvent, print_device_summary},
};
use steelseries_gg::gamesense::GameSenseServer;
use steelseries_gg::profiles::ProfileManager;
use steelseries_gg::rgb::{Color, DIRECT_FRAME_INTERVAL, Effect, RgbController};
use steelseries_gg::stats::{self, MonitorPage, StatsCollector};

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

pub(crate) async fn cmd_server(port: u16) -> Result<()> {
    info!("Starting GameSense server on port {}", port);

    let server = GameSenseServer::new("127.0.0.1", port)?;
    server.run().await?;

    Ok(())
}

/// A headset with its own lock, so its slow HID round trips never hold the daemon-state lock.
type SharedHeadset = Arc<parking_lot::Mutex<Box<dyn Headset>>>;

/// Daemon state for managing connected devices and RGB controllers.
pub(crate) struct DaemonState {
    keyboards: HashMap<String, (Box<dyn Keyboard>, RgbController, DeviceInfo)>,
    headsets: HashMap<String, (SharedHeadset, DeviceInfo)>,
    gamesense_overlays: Arc<HashMap<String, (Color, std::time::Instant)>>, // zone -> (color, expiry)
    gamesense_keys: Arc<HashMap<u8, (Color, std::time::Instant)>>,         // HID usage -> (color, expiry)
    /// Device fingerprints for tracking devices across reconnections
    device_fingerprints: HashMap<String, DeviceFingerprint>,
    /// Profile manager for applying settings to reconnected devices
    profile_manager: Option<ProfileManager>,
    /// State store for persisting device states
    state_store: DeviceStateStore,
}

impl DaemonState {
    async fn new() -> Result<Self> {
        let state_store = DeviceStateStore::new_async().await?;
        let profile_manager = ProfileManager::new().await.ok(); // Optional - don't fail if profiles unavailable

        Ok(Self {
            keyboards: HashMap::new(),
            headsets: HashMap::new(),
            gamesense_overlays: Arc::new(HashMap::new()),
            gamesense_keys: Arc::new(HashMap::new()),
            device_fingerprints: HashMap::new(),
            profile_manager,
            state_store,
        })
    }

    /// Handle device addition event
    async fn handle_device_added(
        &mut self,
        device_manager: &DeviceManager,
        fingerprint: &DeviceFingerprint,
        info: &DeviceInfo,
    ) -> Result<()> {
        let serial = info.serial_number.clone().unwrap_or_else(|| "unknown".to_string());

        if steelseries_gg::devices::is_detect_only(info.product_id) {
            info!("Hot-plug: {} detected (detect-only, not opened)", info.name);
            return Ok(());
        }

        match info.device_type {
            DeviceType::Keyboard => {
                info!("Hot-plug: Adding keyboard: {} ({})", info.name, fingerprint.to_id());

                // Open the keyboard device
                match device_manager.open_keyboard(info) {
                    Ok(mut keyboard) => {
                        // Initialize the device
                        if let Err(e) = keyboard.initialize() {
                            warn!("Failed to initialize keyboard {}: {}", info.name, e);
                            return Err(e);
                        }

                        let zone_count = keyboard.zone_count();
                        let mut rgb_controller = RgbController::new(zone_count);

                        // Try to restore state from state store
                        let device_id = DeviceId::from(info);
                        if let Some(device_state) = self.state_store.get(&device_id) {
                            if let Some(ref keyboard_state) = device_state.keyboard {
                                rgb_controller.set_effect(keyboard_state.effect.clone());
                                rgb_controller.set_brightness(keyboard_state.brightness as f32 / 100.0);

                                apply_restored_effect(
                                    keyboard.as_mut(),
                                    &keyboard_state.effect,
                                    rgb_controller.brightness(),
                                    &info.name,
                                )
                                .await;

                                info!(
                                    "Restored state for {}: brightness={}%, effect={:?}",
                                    info.name, keyboard_state.brightness, keyboard_state.effect
                                );
                            }
                        } else if let Some(ref profile_manager) = self.profile_manager {
                            // Try to apply default profile
                            Self::apply_default_profile(profile_manager, keyboard.as_mut(), &mut rgb_controller, info)
                                .await;
                        }

                        // Store device information
                        self.keyboards
                            .insert(serial.clone(), (keyboard, rgb_controller, info.clone()));
                        self.device_fingerprints.insert(serial, fingerprint.clone());

                        info!("Successfully added keyboard: {} (zones: {})", info.name, zone_count);
                    }
                    Err(e) => {
                        warn!("Failed to open keyboard {}: {}", info.name, e);
                        return Err(e);
                    }
                }
            }
            DeviceType::Headset => {
                info!("Hot-plug: Adding headset: {} ({})", info.name, fingerprint.to_id());

                match device_manager.open_headset(info) {
                    Ok(mut headset) => {
                        // Initialize the device
                        if let Err(e) = headset.initialize() {
                            warn!("Failed to initialize headset {}: {}", info.name, e);
                            return Err(e);
                        }

                        // Store device information
                        self.headsets.insert(
                            serial.clone(),
                            (Arc::new(parking_lot::Mutex::new(headset)), info.clone()),
                        );
                        self.device_fingerprints.insert(serial, fingerprint.clone());

                        info!("Successfully added headset: {}", info.name);
                    }
                    Err(e) => {
                        warn!("Failed to open headset {}: {}", info.name, e);
                        return Err(e);
                    }
                }
            }
            DeviceType::Mouse => {
                debug!("Hot-plug: Ignoring mouse (not managed by the daemon): {}", info.name);
            }
            DeviceType::Unknown => {
                debug!("Hot-plug: Ignoring unknown device: {}", info.name);
            }
        }

        Ok(())
    }

    async fn apply_default_profile(
        profile_manager: &ProfileManager,
        keyboard: &mut dyn Keyboard,
        rgb_controller: &mut RgbController,
        info: &DeviceInfo,
    ) {
        let Some(default_profile) = profile_manager.get("default") else {
            return;
        };
        let Some(ref keyboard_profile) = default_profile.keyboard else {
            return;
        };

        rgb_controller.set_effect(keyboard_profile.effect.clone());
        rgb_controller.set_brightness(keyboard_profile.brightness as f32 / 100.0);

        match &keyboard_profile.effect {
            Effect::Static { color } => {
                if let Err(e) = keyboard.set_color(*color).await {
                    warn!("Failed to apply default profile color to {}: {}", info.name, e);
                }
            }
            Effect::Off => {
                if let Err(e) = keyboard.set_color(Color::BLACK).await {
                    warn!("Failed to turn off {} (default profile): {}", info.name, e);
                }
            }
            _ => {
                info!(
                    "Applied default animated profile for {} (will be handled by animation loop)",
                    info.name
                );
            }
        }

        info!(
            "Applied default profile to {}: brightness={}%, effect={:?}",
            info.name, keyboard_profile.brightness, keyboard_profile.effect
        );
    }

    /// Get current device count for monitoring
    fn device_count(&self) -> usize {
        self.keyboards.len() + self.headsets.len()
    }

    /// Get list of connected device names
    fn device_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .keyboards
            .values()
            .map(|(_, _, info)| info.name.to_string())
            .collect();

        names.extend(self.headsets.values().map(|(_, info)| info.name.to_string()));
        names
    }
}

pub(crate) async fn cmd_daemon(mut manager: DeviceManager) -> Result<()> {
    info!("Starting SteelSeries GG daemon");

    let config = Config::load_async().await?;

    // Apply saved polling rates
    apply_saved_poll_rates(&config).await;

    // Initialize daemon state
    let daemon_state = Arc::new(RwLock::new(DaemonState::new().await?));

    // Set up and start hot-plug monitoring
    let hotplug_stop_tx = setup_hotplug_monitoring(&mut manager, daemon_state.clone()).await?;

    // Discover and open devices initially
    if !initialize_devices(&manager, daemon_state.clone()).await {
        tokio::spawn(retry_unopened_devices(daemon_state.clone()));
    }

    // Start GameSense server in background if enabled
    start_gamesense_server(&config, daemon_state.clone());

    // Use provided device manager
    print_device_summary(&manager);

    // Load default profile if configured
    load_default_profile(&config, daemon_state.clone()).await;

    info!("Daemon running. Press Ctrl+C to stop.");

    // Spawn RGB animation loop with adaptive timing and performance monitoring
    let daemon_state_anim = daemon_state.clone();
    let animation_task = tokio::spawn(run_animation_loop(daemon_state_anim));
    let headset_task = tokio::spawn(run_headset_watch(daemon_state.clone()));
    let (oled_stop, oled_stopped) = tokio::sync::oneshot::channel();
    let oled_task = tokio::spawn(run_oled(daemon_state.clone(), config.oled.clone(), oled_stopped));

    // Set up graceful shutdown on SIGTERM (systemd stop) and SIGINT (Ctrl+C)
    wait_for_shutdown().await?;

    // Stop hot-plug monitoring
    if let Err(e) = hotplug_stop_tx.send(()).await {
        debug!("Hot-plug monitoring task already stopped: {}", e);
    } else {
        info!("Stopped hot-plug monitoring");
    }

    // Abort animation task, and wait for it so no frame follows the release below
    animation_task.abort();
    headset_task.abort();
    // The supervisor stops its child and hands the screen back before it returns, so no frame follows.
    if oled_stop.send(()).is_err() {
        debug!("OLED task already stopped");
    }
    if let Err(e) = oled_task.await {
        warn!("OLED task ended with an error: {e}");
    }
    if let Err(e) = animation_task.await
        && !e.is_cancelled()
    {
        warn!("Animation loop ended with an error: {e}");
    }
    release_direct_lighting(&daemon_state).await;

    // Save final device states
    save_final_device_states(daemon_state).await;

    info!("Daemon stopped.");
    Ok(())
}

async fn apply_saved_poll_rates(config: &Config) {
    use steelseries_gg::pollrate::{DeviceType, PollRate, set_poll_rate};

    if let Some(mouse_hz) = config.poll_rate.mouse_hz {
        match PollRate::from_hz(mouse_hz) {
            Ok(rate) => match set_poll_rate(DeviceType::Mouse, rate).await {
                Ok(()) => info!("Applied mouse poll rate: {} Hz", mouse_hz),
                Err(e) => tracing::warn!("Failed to set mouse poll rate: {}", e),
            },
            Err(e) => {
                tracing::warn!(
                    "Configured mouse poll rate {} Hz is invalid or unsupported: {}",
                    mouse_hz,
                    e
                );
            }
        }
    }

    if let Some(keyboard_hz) = config.poll_rate.keyboard_hz {
        match PollRate::from_hz(keyboard_hz) {
            Ok(rate) => match set_poll_rate(DeviceType::Keyboard, rate).await {
                Ok(()) => info!("Applied keyboard poll rate: {} Hz", keyboard_hz),
                Err(e) => tracing::warn!("Failed to set keyboard poll rate: {}", e),
            },
            Err(e) => {
                tracing::warn!(
                    "Configured keyboard poll rate {} Hz is invalid or unsupported: {}",
                    keyboard_hz,
                    e
                );
            }
        }
    }
}

/// How often the daemon asks each headset whether it is on. A wireless dongle stays enumerated while the
/// headset is off, so hot-plug never sees a power cycle.
const HEADSET_POLL_INTERVAL: Duration = Duration::from_secs(5);

/// An unchanged direct frame is resent this often, so a board that was replugged (and fell back to its stored
/// lighting) gets the frame back. A single frame holds with no resend (Apex Pro `0x1640`, `0x1614`).
const DIRECT_FRAME_REFRESH: Duration = Duration::from_secs(1);

/// A streamed direct frame: its `(usage, colour)` entries, its brightness and when it was sent.
type StreamedFrame = (Vec<(u8, Color)>, f32, Instant);

/// Re-apply the `[headset]` config section whenever a headset turns on, because headsets drop these
/// settings on power-off. A headset without a status query gets them once, when first seen.
async fn run_headset_watch(daemon_state: Arc<RwLock<DaemonState>>) {
    let mut connected: HashMap<String, bool> = HashMap::new();
    let mut interval = tokio::time::interval(HEADSET_POLL_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        interval.tick().await;

        // A status query to a headset that does not answer blocks for about a second, so it runs on a
        // blocking thread with only the headset's own lock held; animation and GameSense keep the state lock.
        let headsets: Vec<(String, SharedHeadset, DeviceInfo)> = daemon_state
            .read()
            .await
            .headsets
            .iter()
            .map(|(serial, (headset, info))| (serial.clone(), Arc::clone(headset), info.clone()))
            .collect();
        let polled = tokio::task::spawn_blocking(move || {
            headsets
                .into_iter()
                .map(|(serial, headset, info)| {
                    let status = headset.lock().status();
                    (serial, headset, info, status)
                })
                .collect::<Vec<_>>()
        })
        .await;
        let polled = match polled {
            Ok(polled) => polled,
            Err(e) => {
                warn!("Headset status task failed: {}", e);
                continue;
            }
        };

        let mut came_online = Vec::new();
        for (serial, headset, info, status) in polled {
            let now = match status {
                Ok(status) => status.connected.unwrap_or(true),
                Err(_) if !connected.contains_key(&serial) => true,
                Err(e) => {
                    debug!("Headset status of {} failed: {}", info.name, e);
                    continue;
                }
            };
            if now && !connected.get(&serial).copied().unwrap_or(false) {
                came_online.push((headset, info));
            }
            connected.insert(serial, now);
        }
        if came_online.is_empty() {
            continue;
        }

        let settings = match Config::load_async().await {
            Ok(config) => config.headset,
            Err(e) => {
                warn!("Could not load config to re-apply headset settings: {}", e);
                continue;
            }
        };
        let applied = tokio::task::spawn_blocking(move || {
            for (headset, info) in came_online {
                apply_headset_settings(headset.lock().as_mut(), &info, &settings);
            }
        })
        .await;
        if let Err(e) = applied {
            warn!("Headset settings task failed: {}", e);
        }
    }
}

fn apply_headset_settings(headset: &mut dyn Headset, info: &DeviceInfo, settings: &HeadsetConfig) {
    if let Some(level) = settings.sidetone {
        match headset.set_sidetone(level) {
            Ok(()) => info!("Applied saved sidetone {} to {}", level, info.name),
            Err(e) => warn!("Failed to apply saved sidetone to {}: {}", info.name, e),
        }
    }
    if let Some(level) = settings.mic_volume {
        match headset.set_mic_volume(level) {
            Ok(()) => info!("Applied saved microphone volume {} to {}", level, info.name),
            Err(e) => warn!("Failed to apply saved microphone volume to {}: {}", info.name, e),
        }
    }
    if let Some(minutes) = settings.auto_off {
        match headset.set_auto_off(minutes) {
            Ok(()) => info!("Applied saved auto-off {} min to {}", minutes, info.name),
            Err(e) => warn!("Failed to apply saved auto-off to {}: {}", info.name, e),
        }
    }
}

async fn setup_hotplug_monitoring(
    manager: &mut DeviceManager,
    daemon_state: Arc<RwLock<DaemonState>>,
) -> Result<tokio::sync::mpsc::Sender<()>> {
    let hotplug_daemon_state = daemon_state;
    manager.set_hotplug_callback(move |event| {
        let _state_clone = hotplug_daemon_state.clone();
        tokio::spawn(async move {
            // Handle hot-plug events without blocking
            match event {
                HotPlugEvent::DeviceAdded {
                    fingerprint,
                    info,
                    timestamp,
                } => {
                    info!(
                        "Hot-plug event: Device added at {:.3}s: {} ({})",
                        timestamp.elapsed().as_secs_f64(),
                        info.name,
                        fingerprint.to_id()
                    );

                    // Note: We can't access the DeviceManager here, so we'll log the event
                    // and let the periodic refresh handle actual device initialization
                    debug!("Deferring device initialization to refresh cycle");
                }
                HotPlugEvent::DeviceRemoved {
                    fingerprint,
                    last_seen,
                    timestamp,
                } => {
                    info!(
                        "Hot-plug event: Device removed at {:.3}s: {} (last seen {:.3}s ago)",
                        timestamp.elapsed().as_secs_f64(),
                        fingerprint.to_id(),
                        timestamp.duration_since(last_seen).as_secs_f64()
                    );

                    // Note: Similar to device addition, we rely on the periodic refresh cycle
                    // to reconcile state after device removal, instead of mutating daemon state
                    // directly from this hot-plug callback.
                    debug!("Deferring device removal handling to refresh cycle");
                }
            }
        });
    });

    // Start hot-plug monitoring
    manager.start_hotplug_monitoring().await
}

/// At login the service can start before udev gives the session access to the hidraw nodes, so the first open
/// fails with `Permission denied` and no hot-plug event follows (the device never went). Try again for a minute.
async fn retry_unopened_devices(daemon_state: Arc<RwLock<DaemonState>>) {
    const ATTEMPTS: u32 = 30;
    for _ in 0..ATTEMPTS {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let manager = match tokio::task::spawn_blocking(DeviceManager::new).await {
            Ok(Ok(manager)) => manager,
            _ => continue,
        };
        let mut state = daemon_state.write().await;
        let mut missing = false;
        for info in deduped_devices(&manager) {
            // The same key `handle_device_added` files devices under, so a second board of one model is retried too.
            let serial = info.serial_number.as_deref().unwrap_or("unknown");
            if state.keyboards.contains_key(serial) || state.headsets.contains_key(serial) {
                continue;
            }
            let fingerprint = DeviceFingerprint::from_device_info(info);
            let before = state.device_count();
            match state.handle_device_added(&manager, &fingerprint, info).await {
                Ok(()) if state.device_count() > before => info!("Opened {} on a later attempt", info.name),
                Ok(()) => {}
                Err(e) => {
                    debug!("Still cannot open {}: {e}", info.name);
                    missing = true;
                }
            }
        }
        if !missing {
            return;
        }
    }
    warn!("Some devices could not be opened: check the udev rules (assets/) and the hidraw permissions");
}

/// Open the plugged devices; `false` when one of them could not be opened.
async fn initialize_devices(manager: &DeviceManager, daemon_state: Arc<RwLock<DaemonState>>) -> bool {
    let mut all_opened = true;
    // Deduplicated, not manager.devices(): the raw list has one entry per HID collection (up to
    // 10 for a single Apex Pro TKL 2023 on Windows), which would open the same physical control
    // endpoint multiple times and register that many independent RgbController/DeviceId entries.
    let devices_info = deduped_devices(manager);
    if devices_info.is_empty() {
        info!("No SteelSeries devices found initially");
    } else {
        let mut state = daemon_state.write().await;
        for info in devices_info {
            let fingerprint = DeviceFingerprint::from_device_info(info);
            if let Err(e) = state.handle_device_added(manager, &fingerprint, info).await {
                warn!("Failed to add initial device {}: {}", info.name, e);
                all_opened = false;
            }
        }
        let device_count = state.device_count();
        let device_names = state.device_names();
        info!("Initialized {} device(s): {}", device_count, device_names.join(", "));
    }
    all_opened
}

fn start_gamesense_server(config: &Config, daemon_state: Arc<RwLock<DaemonState>>) {
    if config.gamesense.enabled {
        let gs_bind = config.gamesense.bind_address.clone();
        let gs_port = config.gamesense.port;
        let daemon_state_clone = daemon_state.clone();
        let daemon_state_clone_keys = daemon_state.clone();

        tokio::spawn(async move {
            match GameSenseServer::new(&gs_bind, gs_port) {
                Ok(server) => {
                    let server = match Config::config_dir() {
                        Some(dir) => server.with_store(dir.join("gamesense.json")),
                        None => server,
                    };
                    // Set RGB callback to update overlays with optimized async handling
                    server
                        .set_rgb_callback(move |zone: &str, r: u8, g: u8, b: u8| {
                            let state = &daemon_state_clone; // Use reference instead of double-cloning
                            let zone_owned = zone.to_string();

                            // Use a more efficient approach - avoid spawning tasks for simple operations
                            let color = Color::new(r, g, b);
                            let expiry = std::time::Instant::now() + Duration::from_secs(30);

                            // Use try_write to avoid blocking if the lock is busy
                            if let Ok(mut state_guard) = state.try_write() {
                                Arc::make_mut(&mut state_guard.gamesense_overlays)
                                    .insert(zone_owned.clone(), (color, expiry));
                                tracing::debug!("GameSense overlay: {} = {:?}", zone_owned, color);
                            } else {
                                // If we can't get the lock immediately, spawn a task
                                let state_clone = daemon_state_clone.clone();
                                let zone_deferred = zone_owned.clone();
                                tokio::spawn(async move {
                                    let mut state = state_clone.write().await;
                                    Arc::make_mut(&mut state.gamesense_overlays)
                                        .insert(zone_deferred.clone(), (color, expiry));
                                    tracing::debug!("GameSense overlay (deferred): {} = {:?}", zone_deferred, color);
                                });
                            }
                        })
                        .await;

                    let key_state = daemon_state_clone_keys;
                    server
                        .set_key_callback(move |keys: &[(u8, u8, u8, u8)]| {
                            let expiry = std::time::Instant::now() + Duration::from_secs(30);
                            let keys: Vec<(u8, Color)> =
                                keys.iter().map(|&(hid, r, g, b)| (hid, Color::new(r, g, b))).collect();
                            let apply = move |state: &mut DaemonState| {
                                let map = Arc::make_mut(&mut state.gamesense_keys);
                                for (hid, color) in keys {
                                    map.insert(hid, (color, expiry));
                                }
                            };
                            if let Ok(mut state_guard) = key_state.try_write() {
                                apply(&mut state_guard);
                            } else {
                                let state_clone = key_state.clone();
                                tokio::spawn(async move { apply(&mut *state_clone.write().await) });
                            }
                        })
                        .await;

                    if let Err(e) = server.run().await {
                        tracing::error!("GameSense server error: {}", e);
                    }
                }
                Err(e) => tracing::error!("Failed to create GameSense server: {}", e),
            }
        });

        info!(
            "GameSense server starting on {}:{}",
            config.gamesense.bind_address, config.gamesense.port
        );
    } else {
        info!("GameSense server disabled in config");
    }
}

async fn load_default_profile(config: &Config, daemon_state: Arc<RwLock<DaemonState>>) {
    if let Some(ref profile_name) = config.default_profile
        && let Ok(profile_manager) = ProfileManager::new().await
        && let Some(profile) = profile_manager.get(profile_name)
    {
        info!("Loading default profile: {}", profile.name);

        // Apply keyboard settings if present
        if let Some(ref keyboard_profile) = profile.keyboard {
            let keyboard_state = KeyboardState {
                effect: keyboard_profile.effect.clone(),
                brightness: keyboard_profile.brightness,
                zone_colors: None,
            };

            // Collect device info first to avoid borrow conflicts
            let device_infos: Vec<DeviceInfo> = {
                let mut state = daemon_state.write().await;
                let mut infos = Vec::new();

                for (_keyboard, controller, info) in state.keyboards.values_mut() {
                    controller.set_effect(keyboard_profile.effect.clone());
                    controller.set_brightness(keyboard_profile.brightness as f32 / 100.0);
                    infos.push(info.clone());
                    info!("Applied profile to keyboard: {}", info.name);
                }

                infos
            };

            // Update state store separately
            {
                let state = daemon_state.read().await;
                for info in device_infos {
                    let device_id = DeviceId::from(&info);
                    let _ = state.state_store.update_keyboard(device_id, keyboard_state.clone());
                }
            }
        }
    }
}

async fn run_animation_loop(daemon_state_anim: Arc<RwLock<DaemonState>>) {
    // We only need the monitor inside the animation loop
    let mut performance_monitor = steelseries_gg::performance::PerformanceMonitor::new();

    // Start with base interval (50ms for compatibility, will be adapted)
    let mut interval = tokio::time::interval(Duration::from_millis(50));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    // Frame timing tracking
    let mut last_frame_start = Instant::now();
    let mut frames_processed = 0u64;

    // Reusable buffer for RGB data to avoid allocations every frame
    // Stores (serial, colors) for each keyboard
    let mut frame_data_buffer: Vec<(String, Vec<Color>)> = Vec::new();
    // Direct-frame keyboards get one whole per-key frame per tick, capped at DIRECT_FRAME_INTERVAL.
    let mut direct_frames: Vec<(String, Vec<(u8, Color)>)> = Vec::new();
    let mut last_direct_frame: Option<Instant> = None;
    // The frame last streamed to each direct keyboard, with its brightness and send time, so an unchanged frame is
    // not resent every tick (a frame holds on the board until replaced).
    let mut last_streamed: HashMap<String, StreamedFrame> = HashMap::new();
    let mut degraded = false;

    loop {
        let frame_start = Instant::now();
        interval.tick().await;
        let direct_due = last_direct_frame.is_none_or(|t| t.elapsed() >= DIRECT_FRAME_INTERVAL);
        if direct_due {
            last_direct_frame = Some(Instant::now());
        }
        direct_frames.clear();

        // Determine current effect complexity by examining active effects
        let current_complexity = {
            let state = daemon_state_anim.read().await;
            let mut max_complexity = steelseries_gg::performance::EffectComplexity::Simple;

            for (_, controller, _) in state.keyboards.values() {
                let effect = controller.effect();
                let effect_complexity = steelseries_gg::performance::calculate_effect_complexity(effect);
                if effect_complexity as u8 > max_complexity as u8 {
                    max_complexity = effect_complexity;
                }
            }
            max_complexity
        };

        // Update performance monitor with current complexity
        performance_monitor.set_effect_complexity(current_complexity);

        // Track frame timing from previous iteration
        if frames_processed > 0 {
            let frame_duration = frame_start.duration_since(last_frame_start);
            // Estimate computation time (we'll measure actual computation below)
            let computation_start = Instant::now();

            // Update memory usage periodically
            if frames_processed.is_multiple_of(60) {
                performance_monitor.update_memory_usage(steelseries_gg::performance::estimate_memory_usage());
            }

            // Record performance metrics
            let computation_time = computation_start.elapsed(); // Will be updated with actual time
            performance_monitor.record_frame_timing(frame_duration, computation_time);

            // Log performance summary periodically
            if frames_processed.is_multiple_of(300) {
                // Every 5 seconds at 60fps
                tracing::debug!("RGB Performance: {}", performance_monitor.performance_summary());
            }
        }

        let computation_start = Instant::now();

        // Split the work: read operations first, then write operations
        let (processed_count, overlays, key_overlays, _now) = {
            let mut state = daemon_state_anim.write().await;

            // Clean up expired overlays while we have the lock
            let now = std::time::Instant::now();
            let has_expired = state.gamesense_overlays.iter().any(|(_, (_, expiry))| *expiry <= now);
            if has_expired {
                Arc::make_mut(&mut state.gamesense_overlays).retain(|_, (_, expiry)| *expiry > now);
            }
            if state.gamesense_keys.values().any(|(_, expiry)| *expiry <= now) {
                Arc::make_mut(&mut state.gamesense_keys).retain(|_, (_, expiry)| *expiry > now);
            }

            // Collect data needed for RGB computation to minimize lock time
            // Reuse frame_data_buffer to avoid allocations
            let needed_capacity = state.keyboards.len();
            if frame_data_buffer.len() < needed_capacity {
                frame_data_buffer.resize(needed_capacity, (String::new(), Vec::new()));
            }

            let mut count = 0;
            for (serial, (keyboard, controller, _)) in state.keyboards.iter_mut() {
                if let Some(keys) = keyboard.direct_frame_keys() {
                    if direct_due {
                        // Read every tick, so under `SavedFrame` a per-key change saved while the daemon runs is shown.
                        // No readable file (missing, or caught mid-write): send nothing, the board keeps its frame.
                        let frame = match controller.effect() {
                            Effect::SavedFrame => keyboard.saved_direct_frame(),
                            _ => Some(controller.compute_key_colors(keys)),
                        };
                        if let Some(frame) = frame {
                            direct_frames.push((serial.clone(), frame));
                        }
                    }
                    continue;
                }

                // Safety check, though resize above ensures capacity
                if count >= frame_data_buffer.len() {
                    break;
                }

                let (buf_serial, buf_colors) = &mut frame_data_buffer[count];

                // Update serial (reusing String allocation)
                buf_serial.clear();
                buf_serial.push_str(serial);

                // Update colors (reusing Vec allocation)
                // controller.compute_colors() returns &[Color]
                let colors = controller.compute_colors();
                buf_colors.clear();
                buf_colors.extend_from_slice(colors);

                count += 1;
            }

            // Fast atomic clone of the Arc
            let overlays = Arc::clone(&state.gamesense_overlays);
            let key_overlays = Arc::clone(&state.gamesense_keys);

            (count, overlays, key_overlays, now)
        };

        // Process RGB updates for each keyboard without holding the lock
        for (serial, colors) in frame_data_buffer.iter_mut().take(processed_count) {
            // Apply GameSense overlays using simple zone mapping
            if !overlays.is_empty() {
                let zone_count = colors.len();
                for (zone, (overlay_color, _)) in overlays.iter() {
                    match parse_zone_number(zone) {
                        None => {
                            // Apply to all zones
                            for c in colors.iter_mut() {
                                *c = *overlay_color;
                            }
                        }
                        Some(idx) if idx < zone_count => {
                            // Apply to specific zone
                            colors[idx] = *overlay_color;
                        }
                        Some(_) => {
                            // Index out of bounds, ignore
                        }
                    }
                }
            }

            // Apply colors to hardware without holding the global state lock across I/O
            // First, remove the keyboard entry from the map while holding the lock
            let keyboard_entry = {
                let mut state = daemon_state_anim.write().await;
                state.keyboards.remove_entry(serial.as_str())
            };

            if let Some((owned_serial, (mut keyboard, controller, other))) = keyboard_entry {
                if let Err(e) = keyboard.set_zone_colors(colors).await {
                    tracing::warn!("Failed to update keyboard {}: {}", serial, e);
                }

                // Reinsert the keyboard entry after the async operation completes
                let mut state = daemon_state_anim.write().await;
                state.keyboards.insert(owned_serial, (keyboard, controller, other));
            }
        }

        for (serial, key_colors) in direct_frames.iter_mut() {
            // A whole-board GameSense overlay recolours every key; numbered zones do not exist on these boards.
            for (zone, (overlay_color, _)) in overlays.iter() {
                if parse_zone_number(zone).is_none() {
                    key_colors.iter_mut().for_each(|(_, c)| *c = *overlay_color);
                }
            }
            for (hid, c) in key_colors.iter_mut() {
                if let Some((overlay_color, _)) = key_overlays.get(hid) {
                    *c = *overlay_color;
                }
            }

            let keyboard_entry = {
                let mut state = daemon_state_anim.write().await;
                state.keyboards.remove_entry(serial.as_str())
            };
            if let Some((owned_serial, (mut keyboard, controller, other))) = keyboard_entry {
                let brightness = controller.brightness();
                let unchanged = last_streamed.get(serial.as_str()).is_some_and(|(colors, level, sent)| {
                    colors == key_colors && *level == brightness && sent.elapsed() < DIRECT_FRAME_REFRESH
                });
                if !unchanged {
                    match keyboard.stream_direct_frame(key_colors, Some(brightness)).await {
                        Ok(()) => {
                            last_streamed.insert(serial.clone(), (key_colors.clone(), brightness, Instant::now()));
                        }
                        Err(e) => {
                            last_streamed.remove(serial.as_str());
                            tracing::warn!("Failed to update keyboard {}: {}", serial, e);
                        }
                    }
                }
                let mut state = daemon_state_anim.write().await;
                state.keyboards.insert(owned_serial, (keyboard, controller, other));
            }
        }

        if direct_due {
            last_streamed.retain(|serial, _| direct_frames.iter().any(|(s, _)| s == serial));
        }

        // Record actual computation time
        let computation_time = computation_start.elapsed();
        performance_monitor.record_frame_timing(frame_start.elapsed(), computation_time);

        // Calculate optimal timing for next iteration
        let optimal_interval = performance_monitor.calculate_optimal_timing();

        // Update interval if it has changed significantly (>2ms difference)
        let current_interval_ms = interval.period().as_millis() as u64;
        let optimal_interval_ms = optimal_interval.as_millis() as u64;

        if optimal_interval_ms.abs_diff(current_interval_ms) > 2 {
            // Create new interval with optimal timing; `interval_at` so the rebuild does not tick at once
            interval = tokio::time::interval_at(tokio::time::Instant::now() + optimal_interval, optimal_interval);
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

            tracing::debug!(
                "Adapted RGB timing: {}ms -> {}ms (complexity: {:?})",
                current_interval_ms,
                optimal_interval_ms,
                current_complexity
            );
        }

        // Performance degradation detection and recovery
        if performance_monitor.is_performance_degraded() {
            if degraded {
                tracing::debug!(
                    "RGB performance still degraded: {}",
                    performance_monitor.performance_summary()
                );
            } else {
                tracing::warn!(
                    "RGB performance degraded, applying recovery measures: {}",
                    performance_monitor.performance_summary()
                );
            }
            degraded = true;

            // Temporary graceful degradation - increase interval by 50%
            let degraded_interval = optimal_interval.mul_f32(1.5);
            interval = tokio::time::interval_at(tokio::time::Instant::now() + degraded_interval, degraded_interval);
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        } else {
            degraded = false;
        }

        last_frame_start = frame_start;
        frames_processed += 1;
    }
}

async fn wait_for_shutdown() -> Result<()> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};

        let mut sigterm = signal(SignalKind::terminate())?;
        let mut sigint = signal(SignalKind::interrupt())?;

        tokio::select! {
            _ = sigterm.recv() => {
                info!("Received SIGTERM, shutting down gracefully...");
            }
            _ = sigint.recv() => {
                info!("Received SIGINT, shutting down gracefully...");
            }
        }
    }

    #[cfg(not(unix))]
    {
        use tokio::signal;
        signal::ctrl_c().await?;
        info!("Received Ctrl+C, shutting down gracefully...");
    }

    Ok(())
}

/// Send a restored effect that the animation loop does not render: a static colour, off, or the saved per-key frame.
/// A failure is logged; the loop resends direct frames anyway.
async fn apply_restored_effect(keyboard: &mut dyn Keyboard, effect: &Effect, brightness: f32, name: &str) {
    let sent = match effect {
        Effect::Static { color } => keyboard.set_color(*color).await,
        Effect::Off => keyboard.set_color(Color::BLACK).await,
        Effect::SavedFrame => match keyboard.saved_direct_frame() {
            Some(frame) => keyboard.stream_direct_frame(&frame, Some(brightness)).await,
            None => {
                warn!("No saved per-key frame for {name}");
                Ok(())
            }
        },
        _ => {
            info!("Restored animated effect for {name} (will be applied by animation loop)");
            Ok(())
        }
    };
    if let Err(e) = sent {
        warn!("Failed to apply the restored lighting to {name}: {e}");
    }
}

/// Hand every keyboard that `can_restore_onboard_lighting` back to its own stored lighting, so it does not hold the
/// last streamed frame after the daemon exits. A failure is logged, not fatal. A direct keyboard that keeps the frame
/// gets it saved as the base of later per-key changes, so `ssgg rgb perkey` keeps the keys it does not name.
async fn release_direct_lighting(daemon_state: &RwLock<DaemonState>) {
    let mut state = daemon_state.write().await;
    for (keyboard, controller, info) in state.keyboards.values_mut() {
        if !model_caps(info.product_id).is_some_and(|caps| caps.can_restore_onboard_lighting) {
            // A saved frame is already on disk; the effect maths would render it black.
            if let Some(keys) = keyboard
                .direct_frame_keys()
                .filter(|_| controller.effect() != &Effect::SavedFrame)
            {
                keyboard.remember_direct_frame(&controller.compute_key_colors(keys));
            }
            continue;
        }
        match keyboard.send_display_command(Apex2022DisplayCommand::ClearDirect) {
            Ok(()) => info!("Released direct-mode lighting on {}", info.name),
            Err(e) => warn!("Could not release direct-mode lighting on {}: {}", info.name, e),
        }
    }
}

/// How often [`run_oled`] looks at `config.toml` and the saved picture for a change.
const OLED_WATCH_INTERVAL: Duration = Duration::from_secs(2);
/// How long a changed file must stay unchanged before [`run_oled`] reads it.
const OLED_SETTLE: Duration = Duration::from_millis(300);

/// Modification times of the two files that decide what the OLED shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct OledStamps {
    config: Option<std::time::SystemTime>,
    animation: Option<std::time::SystemTime>,
}

async fn oled_stamps() -> OledStamps {
    let modified =
        |path: Option<std::path::PathBuf>| async move { tokio::fs::metadata(path?).await.ok()?.modified().ok() };
    OledStamps {
        config: modified(Config::config_path()).await,
        animation: modified(Config::data_dir().map(|dir| dir.join(oled::ANIMATION_FILE))).await,
    }
}

/// Whether the running OLED task has to be replaced: `[oled]` changed, or the picture it shows was rewritten.
fn oled_needs_restart(running: &OledConfig, next: &OledConfig, animation_changed: bool) -> bool {
    running != next || (next.mode == OledMode::Image && animation_changed)
}

fn spawn_oled(daemon_state: &Arc<RwLock<DaemonState>>, oled: &OledConfig) -> Option<tokio::task::JoinHandle<()>> {
    match oled.mode {
        OledMode::Off => None,
        OledMode::Monitor => Some(tokio::spawn(run_oled_monitor(daemon_state.clone(), oled.clone()))),
        OledMode::Image => Some(tokio::spawn(run_oled_image(daemon_state.clone()))),
    }
}

/// Wait for the task to stop, so no frame follows what the caller does next.
async fn stop_oled_task(task: tokio::task::JoinHandle<()>) {
    task.abort();
    if let Err(e) = task.await
        && !e.is_cancelled()
    {
        warn!("OLED task ended with an error: {e}");
    }
}

/// `[EXPERIMENTAL]` Run what `[oled]` asks for and follow the config: every 2 s the modification times of
/// `config.toml` and `oled-animation.bin` are compared, and on a change the monitor or picture task is replaced (the
/// screen goes back to the firmware when the mode turns `off`). Returns after `stop` fired, with the screen handed
/// back. Untested on hardware.
async fn run_oled(
    daemon_state: Arc<RwLock<DaemonState>>,
    mut oled: OledConfig,
    mut stop: tokio::sync::oneshot::Receiver<()>,
) {
    let mut stamps = oled_stamps().await;
    let mut task = spawn_oled(&daemon_state, &oled);
    let mut ticker = tokio::time::interval(OLED_WATCH_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = &mut stop => break,
            _ = ticker.tick() => {}
        }
        let now = oled_stamps().await;
        if now == stamps {
            continue;
        }
        // `Config::save` truncates and then writes: a file still changing is read on a later tick, not half-written.
        tokio::time::sleep(OLED_SETTLE).await;
        if oled_stamps().await != now {
            continue;
        }
        let animation_changed = now.animation != stamps.animation;
        stamps = now;
        let next = match Config::load_async().await {
            Ok(config) => config.oled,
            Err(e) => {
                warn!("OLED settings not reloaded: {e}");
                continue;
            }
        };
        if !oled_needs_restart(&oled, &next, animation_changed) {
            continue;
        }
        info!("OLED mode is now {}", next.mode.as_str());
        if let Some(task) = task.take() {
            stop_oled_task(task).await;
        }
        if next.mode == OledMode::Off {
            reset_oled(&daemon_state).await;
        }
        task = spawn_oled(&daemon_state, &next);
        oled = next;
    }
    if let Some(task) = task {
        stop_oled_task(task).await;
        reset_oled(&daemon_state).await;
    }
}

/// `[EXPERIMENTAL]` Show the system monitor pages on the OLED of every keyboard that has a screen
/// (`[oled] mode = "monitor"` in the config). A failed write is logged once per keyboard and tried again next tick.
/// Untested on hardware.
async fn run_oled_monitor(daemon_state: Arc<RwLock<DaemonState>>, oled: OledConfig) {
    let mut collector = match StatsCollector::new() {
        Ok(collector) => collector,
        Err(e) => {
            warn!("OLED monitor not started: {e}");
            return;
        }
    };
    // GG redraws the OLED at start-up and on every profile switch, so it fights the monitor.
    crate::warn_if_gg_engine_running();
    let mut interval = tokio::time::interval(Duration::from_secs(oled.interval_secs.max(1)));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let started = Instant::now();
    let mut failed: std::collections::HashSet<String> = std::collections::HashSet::new();
    loop {
        interval.tick().await;
        let page = MonitorPage::at(oled.page, started.elapsed().as_secs() / oled.switch_secs.max(1));
        let snapshot = tokio::task::block_in_place(|| collector.snapshot());
        send_oled_frame(&daemon_state, &stats::render(page, &snapshot), &mut failed).await;
    }
}

/// How often a still picture is sent again, so it comes back after the firmware or GG drew over it.
const OLED_STILL_REFRESH: Duration = Duration::from_secs(5);

/// `[EXPERIMENTAL]` Play the picture or animation the editor saved (`oled-animation.bin`, `[oled] mode = "image"`)
/// on the OLED of every keyboard with a screen: an animation at 100 ms per frame in a loop, a still picture again
/// every 5 s. Untested on hardware.
async fn run_oled_image(daemon_state: Arc<RwLock<DaemonState>>) {
    let Some(path) = Config::data_dir().map(|dir| dir.join(oled::ANIMATION_FILE)) else {
        warn!("OLED image: no data directory");
        return;
    };
    let frames = match tokio::fs::read(&path).await {
        Ok(bytes) => match oled::animation_frames(&bytes) {
            Ok(frames) => frames,
            Err(e) => {
                warn!("OLED image not shown: {}: {e}", path.display());
                return;
            }
        },
        Err(e) => {
            warn!("OLED image not shown: {}: {e}", path.display());
            return;
        }
    };
    crate::warn_if_gg_engine_running();
    let pause = if frames.len() == 1 {
        OLED_STILL_REFRESH
    } else {
        oled::ANIMATION_FRAME_INTERVAL
    };
    let mut interval = tokio::time::interval(pause);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut failed: std::collections::HashSet<String> = std::collections::HashSet::new();
    for frame in frames.iter().cycle() {
        interval.tick().await;
        send_oled_frame(&daemon_state, frame, &mut failed).await;
    }
}

/// Send one row-major frame to the OLED of every keyboard with a screen; a failed write is logged once per keyboard
/// until it works again.
async fn send_oled_frame(
    daemon_state: &RwLock<DaemonState>,
    frame: &[u8; OLED_FRAME_LEN],
    failed: &mut std::collections::HashSet<String>,
) {
    let mut state = daemon_state.write().await;
    for (serial, (keyboard, _, info)) in state.keyboards.iter_mut() {
        if keyboard_model(info.product_id).and_then(|model| model.screen).is_none() {
            continue;
        }
        match keyboard.send_display_command(Apex2022DisplayCommand::Oled(frame)) {
            Ok(()) => {
                failed.remove(serial);
            }
            Err(e) => {
                if failed.insert(serial.clone()) {
                    warn!("OLED: could not write to {}: {}", info.name, e);
                }
            }
        }
    }
}

/// Hand the OLED of every keyboard with a screen back to its firmware, after the OLED task stopped.
async fn reset_oled(daemon_state: &RwLock<DaemonState>) {
    let mut state = daemon_state.write().await;
    for (keyboard, _, info) in state.keyboards.values_mut() {
        if keyboard_model(info.product_id).and_then(|model| model.screen).is_none() {
            continue;
        }
        if let Err(e) = keyboard.send_display_command(Apex2022DisplayCommand::OledReset) {
            warn!("Could not hand the OLED of {} back: {}", info.name, e);
        }
    }
}

async fn save_final_device_states(daemon_state: Arc<RwLock<DaemonState>>) {
    let state = daemon_state.read().await;

    let update_result = state.state_store.update_states_with(|states| {
        let mut changed = false;
        for (_keyboard, controller, info) in state.keyboards.values() {
            let brightness = (controller.brightness() * 100.0) as u8;
            let effect = controller.effect();

            // Find existing entry or create a new one. We only clone info to DeviceId if
            // we really need to insert a new entry, or if we find it easier to use the entry API.
            // Using loose match to avoid unnecessary DeviceId clones when possible.
            let device_id = DeviceId::from(info);
            let device_state = states.entry(device_id).or_default();

            if let Some(ref mut k_state) = device_state.keyboard {
                if k_state.brightness != brightness || &k_state.effect != effect {
                    // Zone colours saved by `ssgg rgb zones` no longer describe the board once the effect changed.
                    if &k_state.effect != effect {
                        k_state.zone_colors = None;
                    }
                    k_state.brightness = brightness;
                    k_state.effect = effect.clone();
                    changed = true;
                }
            } else {
                device_state.keyboard = Some(KeyboardState {
                    effect: effect.clone(),
                    brightness,
                    zone_colors: None,
                });
                changed = true;
            }
        }
        changed
    });

    if let Err(e) = update_result {
        warn!("Failed to batch update final states: {}", e);
    } else {
        debug!(
            "Successfully batched final states for {} device(s)",
            state.device_count()
        );
    }

    // Explicitly await the save operation to ensure data is persisted before shutdown.
    // This addresses the issue of the background task being aborted on drop.
    if let Err(e) = state.state_store.save().await {
        warn!("Failed to persist final states to disk: {}", e);
    } else {
        info!(
            "Successfully persisted final states for {} device(s)",
            state.device_count()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use steelseries_gg::devices::{Device, DeviceType};

    #[test]
    fn the_oled_task_restarts_on_an_oled_change_or_a_new_picture_in_image_mode_only() {
        let running = OledConfig::default();
        assert!(!oled_needs_restart(&running, &running, false));
        // A rewritten picture matters only while the picture is shown.
        assert!(!oled_needs_restart(&running, &running, true));
        let monitor = OledConfig {
            mode: OledMode::Monitor,
            ..running.clone()
        };
        assert!(oled_needs_restart(&running, &monitor, false));
        assert!(oled_needs_restart(&monitor, &running, false));
        let other_page = OledConfig {
            page: steelseries_gg::config::OledPage::Ram,
            ..monitor.clone()
        };
        assert!(oled_needs_restart(&monitor, &other_page, false));
        let image = OledConfig {
            mode: OledMode::Image,
            ..running
        };
        assert!(!oled_needs_restart(&image, &image, false));
        assert!(oled_needs_restart(&image, &image, true));
    }

    /// A direct-mode keyboard with a saved frame that records what it streams.
    struct SavedFrameKeyboard {
        info: DeviceInfo,
        /// `(frame, brightness)` of each streamed frame, as text.
        streamed: Vec<String>,
    }

    impl Device for SavedFrameKeyboard {
        fn info(&self) -> &DeviceInfo {
            &self.info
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
    impl Keyboard for SavedFrameKeyboard {
        fn saved_direct_frame(&self) -> Option<Vec<(u8, Color)>> {
            Some(vec![(0x04, Color::BLACK), (0x1A, Color::new(0xC4, 0x00, 0xFF))])
        }
        async fn stream_direct_frame(&mut self, colors: &[(u8, Color)], brightness: Option<f32>) -> Result<()> {
            self.streamed.push(format!("{colors:?} at {brightness:?}"));
            Ok(())
        }
    }

    #[tokio::test]
    async fn a_restored_saved_frame_is_resent_at_the_saved_brightness() {
        let mut keyboard = SavedFrameKeyboard {
            info: DeviceInfo {
                name: std::borrow::Cow::Borrowed("Test board"),
                device_type: DeviceType::Keyboard,
                vendor_id: 0x1038,
                product_id: 0x1628,
                interface_number: 1,
                usage_page: 0xFFC0,
                usage: 0x01,
                serial_number: None,
                manufacturer: None,
                path: "/test/board".to_string(),
            },
            streamed: Vec::new(),
        };
        apply_restored_effect(&mut keyboard, &Effect::SavedFrame, 0.5, "Test board").await;
        let frame = [(0x04, Color::BLACK), (0x1A, Color::new(0xC4, 0x00, 0xFF))];
        assert_eq!(keyboard.streamed, [format!("{frame:?} at {:?}", Some(0.5f32))]);
    }
}
