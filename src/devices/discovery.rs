use hidapi::HidApi;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{RwLock, mpsc};
use tracing::{debug, info, warn};

use super::headsets::nova7::{Nova7Headset, nova7_model};
use super::headsets::{GenericHeadset, Headset};
use super::hid_reports::ConnectionHealth;
use super::keyboards::apex::{Apex3, Apex3Tkl, ApexLegacy};
use super::keyboards::apex_m750::ApexM750;
use super::keyboards::apex_pro_tkl_2023::ApexProTkl2023;
pub use super::keyboards::models::KeyboardClass;
use super::keyboards::models::keyboard_model;
use super::keyboards::{GenericKeyboard, Keyboard};
use super::mice::modern::ModernMouse;
use super::mice::rival600::Rival600Mouse;
use super::mice::{self, Mouse, MouseProtocol};
use super::{
    DeviceInfo, DeviceType, STEELSERIES_CONTROL_USAGE_PAGE, device_name_from_product_id, device_type_from_product_id,
};
use crate::{Error, Result, STEELSERIES_VENDOR_ID};

/// Score a HID collection as a candidate control (RGB/actuation) endpoint. Higher scores win;
/// `None` means this collection is never a control endpoint.
///
/// Windows splits one USB HID interface into several device nodes (one per top-level
/// collection) that share the same interface number, so `interface_number` alone cannot
/// identify the control collection. Ranking is by usage page instead:
///
/// 1. `STEELSERIES_CONTROL_USAGE_PAGE` (`0xFFC0`) — the confirmed SteelSeries control page.
/// 2. Any other vendor-defined page (`>= 0xFF00`) — unconfirmed but plausible, tie-broken by
///    the lowest interface number so a deterministic choice is made when multiple exist.
/// 3. The legacy per-PID interface table, for hardware where no vendor-defined page was seen
///    (kept as a fallback since the wireless PIDs are unverified against this ranking).
/// 4. Standard OS-facing pages (Generic Desktop `0x0001`, Consumer `0x000C`) never qualify.
fn control_score(usage_page: u16, interface_number: i32, product_id: u16, device_type: DeviceType) -> Option<u32> {
    // A keyboard with one control interface (the M750: many interfaces, lighting on one) qualifies nowhere else,
    // vendor page or not.
    if let Some(only) = keyboard_model(product_id).and_then(|model| model.only_control_interface) {
        return (interface_number == only).then_some(if usage_page >= 0xFF00 { 3_000_000 } else { 1_000_000 });
    }
    // Supported mice take their commands on one interface per model (Modern family: community fork, interface 3
    // confirmed on a wired Rival 3 Gen 2, [EXPERIMENTAL] on other models; Rival 600: rivalcfg, interface 0
    // confirmed), so no other interface qualifies, vendor page or not.
    if device_type == DeviceType::Mouse {
        return (mice::control_interface(product_id) == Some(interface_number)).then_some(if usage_page >= 0xFF00 {
            3_000_000
        } else {
            1_000_000
        });
    }
    if usage_page == STEELSERIES_CONTROL_USAGE_PAGE {
        return Some(3_000_000 - interface_number.max(0) as u32);
    }
    if usage_page >= 0xFF00 {
        return Some(2_000_000 - interface_number.max(0) as u32);
    }

    let fallback_interface = match device_type {
        DeviceType::Keyboard => keyboard_model(product_id).map_or(1, |model| model.fallback_control_interface),
        DeviceType::Headset => 3,
        DeviceType::Mouse | DeviceType::Unknown => return None,
    };
    if interface_number == fallback_interface {
        Some(1_000_000)
    } else {
        None
    }
}

/// Pick one representative `DeviceInfo` per physical device of `device_type` from `devices`,
/// preferring the control-endpoint candidate recorded in `control_cache` for that
/// (vendor_id, product_id) when one exists.
///
/// Pure and side-effect free (no `HidApi` dependency) so it is directly testable, and so its
/// result does not depend on `devices`' `HashMap` iteration order — the source of the D1 bug
/// where the representative HID collection changed on every process restart.
fn pick_representatives<'a>(
    devices: &'a HashMap<String, DeviceInfo>,
    control_cache: &'a HashMap<(u16, u16), DeviceInfo>,
    device_type: DeviceType,
) -> Vec<&'a DeviceInfo> {
    let mut seen: std::collections::HashSet<(u16, Option<&str>)> = std::collections::HashSet::new();
    let mut result: Vec<&DeviceInfo> = devices
        .values()
        .filter(|d| d.device_type == device_type)
        .filter(|d| seen.insert((d.product_id, d.serial_number.as_deref())))
        .map(|d| control_cache.get(&(d.vendor_id, d.product_id)).unwrap_or(d))
        .collect();
    result.sort_unstable_by(|a, b| {
        a.product_id
            .cmp(&b.product_id)
            .then_with(|| a.serial_number.cmp(&b.serial_number))
    });
    result
}

/// Device fingerprint for tracking devices across disconnections
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DeviceFingerprint {
    pub vendor_id: u16,
    pub product_id: u16,
    pub serial_number: Option<String>,
    pub interface_number: i32,
}

impl DeviceFingerprint {
    /// Create a fingerprint from device info
    pub fn from_device_info(info: &DeviceInfo) -> Self {
        Self {
            vendor_id: info.vendor_id,
            product_id: info.product_id,
            serial_number: info.serial_number.clone(),
            interface_number: info.interface_number,
        }
    }

    /// Create a unique identifier string
    pub fn to_id(&self) -> String {
        match &self.serial_number {
            Some(serial) => format!(
                "{}:{:04x}:{:04x}:{}",
                self.vendor_id, self.product_id, self.interface_number, serial
            ),
            None => format!(
                "{}:{:04x}:{:04x}:{}",
                self.vendor_id, self.product_id, self.interface_number, "no_serial"
            ),
        }
    }
}

/// Hot-plug event types
#[derive(Debug, Clone)]
pub enum HotPlugEvent {
    /// Device was connected
    DeviceAdded {
        fingerprint: DeviceFingerprint,
        info: DeviceInfo,
        timestamp: Instant,
    },
    /// Device was disconnected
    DeviceRemoved {
        fingerprint: DeviceFingerprint,
        last_seen: Instant,
        timestamp: Instant,
    },
}

/// Hot-plug event callback type
pub type HotPlugCallback = Box<dyn Fn(HotPlugEvent) + Send + Sync>;

/// Device registry entry for tracking device lifecycle
#[derive(Debug, Clone)]
pub struct DeviceRegistryEntry {
    pub info: DeviceInfo,
    pub fingerprint: DeviceFingerprint,
    pub first_seen: Instant,
    pub last_seen: Instant,
    pub connection_count: u32,
    pub health: ConnectionHealth,
}

impl DeviceRegistryEntry {
    /// Create a new registry entry
    pub fn new(info: DeviceInfo, fingerprint: DeviceFingerprint) -> Self {
        let now = Instant::now();
        Self {
            info,
            fingerprint,
            first_seen: now,
            last_seen: now,
            connection_count: 1,
            health: ConnectionHealth::default(),
        }
    }

    /// Update the entry when device is seen again
    pub fn update_seen(&mut self) {
        self.last_seen = Instant::now();
    }

    /// Increment connection count
    pub fn increment_connection_count(&mut self) {
        self.connection_count += 1;
        self.last_seen = Instant::now();
    }
}

/// Hot-plug monitoring configuration
#[derive(Debug, Clone)]
pub struct HotPlugConfig {
    /// Polling interval for device enumeration
    pub poll_interval: Duration,
    /// Maximum rate of event processing (events per second)
    pub max_event_rate: u32,
    /// Enable device fingerprinting for reconnection tracking
    pub enable_fingerprinting: bool,
    /// Debounce time for rapid connect/disconnect cycles
    pub debounce_time: Duration,
}

impl Default for HotPlugConfig {
    fn default() -> Self {
        Self {
            poll_interval: Duration::from_secs(2),
            max_event_rate: 10, // 10 events per second max
            enable_fingerprinting: true,
            debounce_time: Duration::from_millis(500),
        }
    }
}

fn reject_detect_only(info: &DeviceInfo) -> Result<()> {
    if super::is_detect_only(info.product_id) {
        return Err(Error::DeviceCommunication(format!(
            "{} (PID {:#06x}) is detected but not supported yet: no protocol is known",
            info.name, info.product_id
        )));
    }
    Ok(())
}

/// Manages connected SteelSeries devices with hot-plug monitoring.
pub struct DeviceManager {
    api: HidApi,
    devices: HashMap<String, DeviceInfo>,
    /// Best-scoring control-endpoint path per (vendor_id, product_id), chosen via `control_score`.
    /// This is the single source of truth for "which HID collection is the control endpoint" —
    /// `open_device` and `devices_by_type` both read from it so they agree on the same device.
    control_cache: HashMap<(u16, u16), DeviceInfo>,
    /// Manual control-endpoint override, set via `set_device_override`. Empty by default.
    device_override: crate::config::DeviceConfig,
    /// Device registry for tracking device lifecycle across reconnections
    device_registry: Arc<RwLock<HashMap<String, DeviceRegistryEntry>>>,
    /// Hot-plug monitoring configuration
    hotplug_config: HotPlugConfig,
    /// Hot-plug event callback
    hotplug_callback: Option<Arc<HotPlugCallback>>,
    /// Event debounce tracking
    pending_events: Arc<RwLock<HashMap<DeviceFingerprint, Instant>>>,
}

impl DeviceManager {
    /// Create a new device manager with default hot-plug configuration.
    pub fn new() -> Result<Self> {
        Self::new_with_config(HotPlugConfig::default())
    }

    /// Create a new device manager with custom hot-plug configuration.
    pub fn new_with_config(config: HotPlugConfig) -> Result<Self> {
        let api = HidApi::new()?;
        let mut manager = Self {
            api,
            devices: HashMap::new(),
            control_cache: HashMap::new(),
            device_override: crate::config::DeviceConfig::default(),
            device_registry: Arc::new(RwLock::new(HashMap::new())),
            hotplug_config: config,
            hotplug_callback: None,
            pending_events: Arc::new(RwLock::new(HashMap::new())),
        };
        manager.refresh()?;
        Ok(manager)
    }

    /// Refresh the list of connected devices.
    pub fn refresh(&mut self) -> Result<()> {
        // Pre-allocate capacity based on previous discovery to reduce reallocations
        let prev_capacity = self.devices.capacity().max(8); // Minimum reasonable capacity
        self.devices.clear();
        self.devices.reserve(prev_capacity);
        self.control_cache.clear();

        self.api.refresh_devices()?;

        // Track the best-scoring candidate seen so far per (vendor_id, product_id).
        let mut best_scores: HashMap<(u16, u16), u32> = HashMap::new();

        for device in self.api.device_list() {
            if device.vendor_id() != STEELSERIES_VENDOR_ID {
                continue;
            }

            let product_id = device.product_id();
            let device_type = device_type_from_product_id(product_id);

            // Use static str and convert to String only once
            let name = std::borrow::Cow::Borrowed(device_name_from_product_id(product_id));

            // Avoid double allocation: to_string_lossy returns Cow, into_owned is more efficient
            let path = device.path().to_string_lossy().into_owned();

            let info = DeviceInfo {
                name,
                device_type,
                vendor_id: device.vendor_id(),
                product_id,
                interface_number: device.interface_number(),
                usage_page: device.usage_page(),
                usage: device.usage(),
                serial_number: device.serial_number().map(|s: &str| s.to_string()),
                manufacturer: device.manufacturer_string().map(|s: &str| s.to_string()),
                path: path.clone(),
            };

            debug!(
                "Found device: {} (PID: {:#06x}, Interface: {}, UsagePage: {:#06x}, Usage: {:#04x})",
                info.name, info.product_id, info.interface_number, info.usage_page, info.usage
            );

            let cache_key = (info.vendor_id, info.product_id);
            if let Some(score) = control_score(
                info.usage_page,
                info.interface_number,
                info.product_id,
                info.device_type,
            ) {
                let is_better = best_scores.get(&cache_key).is_none_or(|&best| score > best);
                if is_better {
                    best_scores.insert(cache_key, score);
                    self.control_cache.insert(cache_key, info.clone());
                }
            }

            self.devices.insert(path, info);
        }

        // `self.devices` is keyed by HID path, so this counts interfaces, not physical devices.
        info!("Found {} SteelSeries HID interface(s)", self.devices.len());
        Ok(())
    }

    /// Get all connected devices.
    pub fn devices(&self) -> Vec<&DeviceInfo> {
        self.devices.values().collect()
    }

    /// Get devices of a specific type, deduplicated by physical device.
    ///
    /// USB HID devices (e.g. Apex Pro TKL 2023) expose multiple HID interfaces
    /// under a single physical device.  Each interface appears as a separate entry
    /// from hidapi, all sharing the same product ID and serial number.  This method
    /// returns one representative `DeviceInfo` per physical device so callers don't
    /// accidentally open or list the same device multiple times.
    ///
    /// The representative is always the control-endpoint candidate chosen by `control_score`
    /// during `refresh` (falling back to whichever collection was seen first if none scored),
    /// so the result is deterministic across runs — unlike picking an arbitrary entry out of a
    /// `HashMap`, whose iteration order is randomized per process.
    pub fn devices_by_type(&self, device_type: DeviceType) -> Vec<&DeviceInfo> {
        pick_representatives(&self.devices, &self.control_cache, device_type)
    }

    /// Get all keyboards.
    pub fn keyboards(&self) -> Vec<&DeviceInfo> {
        self.devices_by_type(DeviceType::Keyboard)
    }

    /// Get all headsets.
    pub fn headsets(&self) -> Vec<&DeviceInfo> {
        self.devices_by_type(DeviceType::Headset)
    }

    /// Get a device by its path.
    pub fn device_by_path(&self, path: &str) -> Option<&DeviceInfo> {
        self.devices.get(path)
    }

    /// Get the first device of a specific type.
    pub fn first_device_of_type(&self, device_type: DeviceType) -> Option<&DeviceInfo> {
        self.devices_by_type(device_type)
            .into_iter()
            .find(|d| !super::is_detect_only(d.product_id))
    }

    /// Resolve the control-endpoint `DeviceInfo` for a (vendor_id, product_id) pair.
    ///
    /// Checks `device_override` first (from `config.toml`'s `[device]` section), then falls
    /// back to the `control_score`-ranked candidate computed during `refresh`.
    fn resolve_control(&self, vendor_id: u16, product_id: u16) -> Option<&DeviceInfo> {
        if let Some(path) = &self.device_override.control_path
            && let Some(d) = self.devices.get(path)
            && d.vendor_id == vendor_id
            && d.product_id == product_id
        {
            return Some(d);
        }
        if let Some(usage_page) = self.device_override.control_usage_page
            && let Some(d) = self
                .devices
                .values()
                .find(|d| d.vendor_id == vendor_id && d.product_id == product_id && d.usage_page == usage_page)
        {
            return Some(d);
        }
        self.control_cache.get(&(vendor_id, product_id))
    }

    /// Set a manual control-endpoint override (typically loaded from `config.toml`'s `[device]`
    /// section). Takes priority over `control_score`'s ranking when a match is found; falls back
    /// to automatic ranking otherwise.
    pub fn set_device_override(&mut self, device_config: crate::config::DeviceConfig) {
        self.device_override = device_config;
    }

    /// Path of the resolved control-endpoint collection for a (vendor_id, product_id) pair, if
    /// any was found. Used by `print_device_summary` to mark which of several HID collections
    /// is actually used for communication.
    pub fn control_path(&self, vendor_id: u16, product_id: u16) -> Option<&str> {
        self.resolve_control(vendor_id, product_id).map(|d| d.path.as_str())
    }

    /// Open a device for communication.
    pub fn open_device(&self, info: &DeviceInfo) -> Result<hidapi::HidDevice> {
        let control = self.resolve_control(info.vendor_id, info.product_id);

        let path = match control {
            Some(c) => &c.path,
            None => {
                return Err(Error::DeviceNotFound(format!(
                    "{} (no control-endpoint collection found for VID:{:#06x} PID:{:#06x})",
                    info.name, info.vendor_id, info.product_id
                )));
            }
        };

        debug!(
            "Opening device: {} (VID:{:#06x}, PID:{:#06x}, Interface:{}, UsagePage:{:#06x})",
            info.name,
            info.vendor_id,
            info.product_id,
            control.map(|c| c.interface_number).unwrap_or(-1),
            control.map(|c| c.usage_page).unwrap_or(0),
        );

        use std::ffi::CString;
        let c_path = CString::new(path.as_str())
            .map_err(|e| Error::DeviceCommunication(format!("Invalid device path: {}", e)))?;
        self.api.open_path(&c_path).map_err(Error::from)
    }

    /// Get a reference to the HID API.
    pub fn api(&self) -> &HidApi {
        &self.api
    }

    /// Open a keyboard device and return a boxed Keyboard trait object.
    /// This is a convenience wrapper around open_device that returns a properly
    /// initialized keyboard instance.
    pub fn open_keyboard(&self, info: &DeviceInfo) -> Result<Box<dyn Keyboard>> {
        if info.device_type != DeviceType::Keyboard {
            return Err(Error::DeviceCommunication(format!(
                "Device {} is not a keyboard",
                info.name
            )));
        }
        reject_detect_only(info)?;

        // Wireless Apex 2023 uses raw hidraw feature reports, not hidapi.
        // Try opening via hidapi; if it fails for wireless, create a dummy-device keyboard
        // that only works through the raw feature report path.
        let hid_device = match self.open_device(info) {
            Ok(dev) => dev,
            Err(e) if keyboard_model(info.product_id).is_some_and(|m| m.can_open_through_raw_hidraw) => {
                tracing::warn!("hidapi open failed for wireless keyboard (expected): {e}. Using raw hidraw path.");
                return Ok(Box::new(ApexProTkl2023::new_wireless_raw(info.clone())));
            }
            Err(e) => return Err(e),
        };
        let generic_keyboard = GenericKeyboard::new(info.clone(), hid_device);

        // Wrap in specific implementation if available. The class is what decides what the keyboard can
        // do beyond lighting - the on-board profile path is answered by the class, so the class a product
        // ID is built as is one decision, taken by [`keyboard_class`].
        match keyboard_class(info.product_id) {
            KeyboardClass::ApexLegacy => Ok(Box::new(ApexLegacy::new(generic_keyboard))),
            KeyboardClass::Apex3 => Ok(Box::new(Apex3::new(generic_keyboard))),
            KeyboardClass::Apex3Tkl => Ok(Box::new(Apex3Tkl::new(generic_keyboard))),
            KeyboardClass::ApexProTkl2023 => Ok(Box::new(ApexProTkl2023::new(generic_keyboard))),
            KeyboardClass::Apex7 => Ok(Box::new(super::keyboards::apex_7::Apex7::new(generic_keyboard))),
            KeyboardClass::ApexM750 => Ok(Box::new(ApexM750::new(generic_keyboard))),
            KeyboardClass::Generic => Ok(Box::new(generic_keyboard)),
        }
    }

    /// Open a keyboard to run an on-board profile read on, answering [`OnboardKeyboard`] for the selection.
    ///
    /// `product_id` is `ssgg onboard read --device`: the device's `idProduct` (every SteelSeries device
    /// answers the same vendor ID, so the product ID identifies it). With it, only keyboards carrying that
    /// product ID are candidates. Without it, every keyboard that answers [`Keyboard::onboard_codec`] is a
    /// candidate, and the read runs on it when exactly one keyboard - not a mouse, not a headset - qualifies;
    /// more than one answers [`OnboardKeyboard::Ambiguous`], which is what asks the caller for `--device` (and,
    /// for two keyboards of one model, to disconnect one).
    ///
    /// Candidates are opened to ask them, which sends nothing: answering the protocol is a product-ID check
    /// on the keyboard class discovery built. The read runs on the handle returned here, which is what
    /// `usbhid` needs for the firmware-poll answer and the pacing read after every pull: it polls an
    /// interrupt endpoint only while a descriptor on the node is open.
    ///
    /// # Errors
    ///
    /// Propagates a refresh failure or a candidate that cannot be opened.
    pub fn open_onboard_keyboard(&mut self, product_id: Option<u16>) -> Result<OnboardKeyboard> {
        self.refresh()?;
        let mut candidates: Vec<(u16, String, Box<dyn Keyboard>)> = Vec::new();
        for info in self.keyboards() {
            if product_id.is_some_and(|pid| info.product_id != pid) {
                continue;
            }
            // A named keyboard has to answer for its own open failure; a keyboard the caller never named is
            // skipped when it cannot be opened, the same way discovery skips a device it cannot open.
            let keyboard = match self.open_keyboard(info) {
                Ok(keyboard) => keyboard,
                Err(e) if product_id.is_some() => return Err(e),
                Err(e) => {
                    tracing::debug!("onboard: skipping {} ({:04X}): {e}", info.name, info.product_id);
                    continue;
                }
            };
            if !keyboard.can_use_onboard_profile() {
                continue;
            }
            candidates.push((info.product_id, info.name.to_string(), keyboard));
        }
        let listed: Vec<(u16, String)> = candidates
            .iter()
            .map(|(product_id, name, _)| (*product_id, name.clone()))
            .collect();
        match onboard_choice(&listed) {
            OnboardChoice::NotFound => Ok(OnboardKeyboard::NotFound { product_id }),
            OnboardChoice::Ambiguous => Ok(OnboardKeyboard::Ambiguous { keyboards: listed }),
            OnboardChoice::Use(index) => {
                let (_, _, keyboard) = candidates.swap_remove(index);
                Ok(OnboardKeyboard::Keyboard(keyboard))
            }
        }
    }

    /// Open a headset device and return a boxed Headset trait object.
    pub fn open_headset(&self, info: &DeviceInfo) -> Result<Box<dyn Headset>> {
        if info.device_type != DeviceType::Headset {
            return Err(Error::DeviceCommunication(format!(
                "Device {} is not a headset",
                info.name
            )));
        }
        reject_detect_only(info)?;

        let hid_device = self.open_device(info)?;
        Ok(match nova7_model(info.product_id) {
            Some(model) => Box::new(Nova7Headset::new(info.clone(), hid_device, model)),
            None => Box::new(GenericHeadset::new(info.clone(), hid_device)),
        })
    }

    /// Open a mouse device and return a boxed Mouse trait object. Modern family and Rival 600; status per model in
    /// `.claude/rules/experimental-protocol.md`.
    pub fn open_mouse(&self, info: &DeviceInfo) -> Result<Box<dyn Mouse>> {
        if info.device_type != DeviceType::Mouse {
            return Err(Error::DeviceCommunication(format!(
                "Device {} is not a mouse",
                info.name
            )));
        }
        reject_detect_only(info)?;
        let protocol = mice::protocol_for(info.product_id).ok_or(Error::UnsupportedDevice {
            vendor_id: info.vendor_id,
            product_id: info.product_id,
        })?;

        let hid_device = self.open_device(info)?;
        Ok(match protocol {
            MouseProtocol::Modern(model) => Box::new(ModernMouse::new(info.clone(), hid_device, model)),
            MouseProtocol::Rival600(_) => Box::new(Rival600Mouse::new(info.clone(), hid_device)),
        })
    }

    // === Hot-plug monitoring methods ===

    /// Set a callback for hot-plug events
    pub fn set_hotplug_callback<F>(&mut self, callback: F)
    where
        F: Fn(HotPlugEvent) + Send + Sync + 'static,
    {
        self.hotplug_callback = Some(Arc::new(Box::new(callback)));
    }

    /// Get the current hot-plug configuration
    pub fn hotplug_config(&self) -> &HotPlugConfig {
        &self.hotplug_config
    }

    /// Update hot-plug configuration
    pub fn set_hotplug_config(&mut self, config: HotPlugConfig) {
        self.hotplug_config = config;
    }

    /// Start hot-plug monitoring in the background
    /// Returns a channel sender that can be used to stop monitoring
    pub async fn start_hotplug_monitoring(&self) -> Result<mpsc::Sender<()>> {
        let (stop_tx, mut stop_rx) = mpsc::channel::<()>(1);

        // Clone necessary data for the monitoring task
        let device_registry = self.device_registry.clone();
        let pending_events = self.pending_events.clone();
        let callback = self.hotplug_callback.clone();
        let config = self.hotplug_config.clone();

        // Create a new HidApi instance for the monitoring thread
        let mut api = HidApi::new()?;

        tokio::spawn(async move {
            let mut interval = tokio::time::interval(config.poll_interval);
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

            let mut current_devices: HashMap<DeviceFingerprint, DeviceInfo> = HashMap::new();
            let mut last_event_time = Instant::now();

            debug!(
                "Started hot-plug monitoring with {}ms interval",
                config.poll_interval.as_millis()
            );

            loop {
                tokio::select! {
                    _ = interval.tick() => {
                        let (returned_api, res) = Self::poll_devices(api, &device_registry, &pending_events,
                                                         &callback, &config, &mut current_devices,
                                                         &mut last_event_time).await;
                        api = returned_api;
                        if let Err(e) = res {
                            warn!("Error during device polling: {}", e);
                        }
                    }
                    _ = stop_rx.recv() => {
                        debug!("Stopping hot-plug monitoring");
                        break;
                    }
                }
            }
        });

        Ok(stop_tx)
    }

    /// Poll for device changes (internal method for hot-plug monitoring)
    async fn poll_devices(
        mut api: HidApi,
        device_registry: &Arc<RwLock<HashMap<String, DeviceRegistryEntry>>>,
        pending_events: &Arc<RwLock<HashMap<DeviceFingerprint, Instant>>>,
        callback: &Option<Arc<HotPlugCallback>>,
        config: &HotPlugConfig,
        current_devices: &mut HashMap<DeviceFingerprint, DeviceInfo>,
        last_event_time: &mut Instant,
    ) -> (HidApi, Result<()>) {
        // Rate limiting
        let now = Instant::now();
        let time_since_last = now.duration_since(*last_event_time);
        let min_interval = Duration::from_millis(1000 / config.max_event_rate as u64);

        if time_since_last < min_interval {
            return (api, Ok(()));
        }

        let (returned_api, res) = tokio::task::spawn_blocking(move || {
            // Refresh device list
            if let Err(e) = api.refresh_devices() {
                warn!("Failed to refresh HID device list: {}", e);
                return (api, Ok(HashMap::new()));
            }

            let mut new_devices: HashMap<DeviceFingerprint, DeviceInfo> = HashMap::new();

            // Enumerate current devices
            for device in api.device_list() {
                if device.vendor_id() != crate::STEELSERIES_VENDOR_ID {
                    continue;
                }

                let product_id = device.product_id();
                let device_type = crate::devices::device_type_from_product_id(product_id);
                let interface_number = device.interface_number();
                let usage_page = device.usage_page();

                // Skip HID collections that are not a control endpoint (e.g. the OS-facing
                // Generic Desktop / Consumer collections Windows exposes alongside the vendor
                // control page), so hot-plug fires one event per physical device, not per
                // collection.
                if control_score(usage_page, interface_number, product_id, device_type).is_none() {
                    continue;
                }

                let name = std::borrow::Cow::Owned(crate::devices::device_name_from_product_id(product_id).to_string());
                let path = device.path().to_string_lossy().into_owned();

                let info = crate::devices::DeviceInfo {
                    name,
                    device_type,
                    vendor_id: device.vendor_id(),
                    product_id,
                    interface_number,
                    usage_page,
                    usage: device.usage(),
                    serial_number: device.serial_number().map(|s: &str| s.to_string()),
                    manufacturer: device.manufacturer_string().map(|s: &str| s.to_string()),
                    path,
                };

                let fingerprint = DeviceFingerprint::from_device_info(&info);
                new_devices.insert(fingerprint, info);
            }

            (api, Ok(new_devices))
        })
        .await
        .unwrap_or_else(|e| {
            warn!("Task panicked: {}", e);
            // Recreating HidApi is the only way to keep the hot-plug loop alive after a
            // panicked poll; if the HID subsystem itself is gone there is no recovery path,
            // so this is an explicitly fatal, documented panic (CLAUDE.md rule 8 exception).
            let fallback_api = hidapi::HidApi::new()
                .expect("HID subsystem unavailable after poll task panic; cannot continue hot-plug monitoring");
            (
                fallback_api,
                Err(crate::Error::DeviceCommunication("Blocking task panicked".into())),
            )
        });

        let new_devices = match res {
            Ok(d) => d,
            Err(e) => return (returned_api, Err(e)),
        };

        api = returned_api;

        // Process device changes
        let mut events_to_fire = Vec::new();

        // Check for new devices
        for (fingerprint, info) in &new_devices {
            if !current_devices.contains_key(fingerprint) {
                // Check debounce
                if Self::should_debounce_event(pending_events, fingerprint, config).await {
                    continue;
                }

                // Device added
                let event = HotPlugEvent::DeviceAdded {
                    fingerprint: fingerprint.clone(),
                    info: info.clone(),
                    timestamp: now,
                };
                events_to_fire.push(event);

                // Update registry
                Self::update_device_registry_added(device_registry, fingerprint, info).await;

                debug!(
                    "Hot-plug detected device added: {} ({})",
                    info.name,
                    fingerprint.to_id()
                );
            } else {
                // Device still present, update registry
                Self::update_device_registry_seen(device_registry, fingerprint).await;
            }
        }

        // Check for removed devices
        for (fingerprint, info) in current_devices.iter() {
            if !new_devices.contains_key(fingerprint) {
                // Check debounce
                if Self::should_debounce_event(pending_events, fingerprint, config).await {
                    continue;
                }

                // Device removed
                let last_seen = Self::get_device_last_seen(device_registry, fingerprint)
                    .await
                    .unwrap_or(now);

                let event = HotPlugEvent::DeviceRemoved {
                    fingerprint: fingerprint.clone(),
                    last_seen,
                    timestamp: now,
                };
                events_to_fire.push(event);

                debug!(
                    "Hot-plug detected device removed: {} ({})",
                    info.name,
                    fingerprint.to_id()
                );
            }
        }

        // Update current device list
        *current_devices = new_devices;

        // Fire events
        if let Some(callback_arc) = callback {
            for event in events_to_fire {
                callback_arc(event);
                *last_event_time = now;
            }
        }

        // Clean up expired pending events
        Self::cleanup_pending_events(pending_events, config).await;

        (api, Ok(()))
    }

    /// Check if an event should be debounced
    async fn should_debounce_event(
        pending_events: &Arc<RwLock<HashMap<DeviceFingerprint, Instant>>>,
        fingerprint: &DeviceFingerprint,
        config: &HotPlugConfig,
    ) -> bool {
        let now = Instant::now();
        let mut pending = pending_events.write().await;

        if let Some(last_event) = pending.get_mut(fingerprint) {
            let debounced = now.duration_since(*last_event) < config.debounce_time;
            // Update the timestamp to extend debounce and avoid cloning fingerprint
            *last_event = now;
            return debounced;
        }

        // Record this event time
        pending.insert(fingerprint.clone(), now);
        false
    }

    /// Clean up expired pending events
    async fn cleanup_pending_events(
        pending_events: &Arc<RwLock<HashMap<DeviceFingerprint, Instant>>>,
        config: &HotPlugConfig,
    ) {
        let now = Instant::now();
        let mut pending = pending_events.write().await;

        pending.retain(|_, &mut timestamp| now.duration_since(timestamp) < config.debounce_time * 2);
    }

    /// Update device registry when a device is added
    async fn update_device_registry_added(
        device_registry: &Arc<RwLock<HashMap<String, DeviceRegistryEntry>>>,
        fingerprint: &DeviceFingerprint,
        info: &DeviceInfo,
    ) {
        let mut registry = device_registry.write().await;
        let device_id = fingerprint.to_id();

        match registry.get_mut(&device_id) {
            Some(entry) => {
                // Device reconnected
                entry.increment_connection_count();
                entry.info = info.clone(); // Update info in case path changed
            }
            None => {
                // New device
                let entry = DeviceRegistryEntry::new(info.clone(), fingerprint.clone());
                registry.insert(device_id, entry);
            }
        }
    }

    /// Update device registry when a device is seen
    async fn update_device_registry_seen(
        device_registry: &Arc<RwLock<HashMap<String, DeviceRegistryEntry>>>,
        fingerprint: &DeviceFingerprint,
    ) {
        let mut registry = device_registry.write().await;
        let device_id = fingerprint.to_id();

        if let Some(entry) = registry.get_mut(&device_id) {
            entry.update_seen();
        }
    }

    /// Get the last seen time for a device
    async fn get_device_last_seen(
        device_registry: &Arc<RwLock<HashMap<String, DeviceRegistryEntry>>>,
        fingerprint: &DeviceFingerprint,
    ) -> Option<Instant> {
        let registry = device_registry.read().await;
        let device_id = fingerprint.to_id();

        registry.get(&device_id).map(|entry| entry.last_seen)
    }

    /// Get a snapshot of the device registry
    pub async fn get_device_registry(&self) -> HashMap<String, DeviceRegistryEntry> {
        self.device_registry.read().await.clone()
    }

    /// Get registry entry for a specific device
    pub async fn get_device_registry_entry(&self, fingerprint: &DeviceFingerprint) -> Option<DeviceRegistryEntry> {
        let registry = self.device_registry.read().await;
        registry.get(&fingerprint.to_id()).cloned()
    }

    /// Clear the device registry (for testing or reset)
    pub async fn clear_device_registry(&self) {
        self.device_registry.write().await.clear();
    }
}

/// Print a summary of connected devices.
pub fn print_device_summary(manager: &DeviceManager) {
    let devices = manager.devices();

    if devices.is_empty() {
        println!("No SteelSeries devices found.");
        return;
    }

    // Group by (vendor_id, product_id, serial_number) - use pre-allocated HashMap
    let mut grouped: HashMap<(u16, u16, Option<&str>), Vec<&DeviceInfo>> = HashMap::with_capacity(devices.len());

    for device in devices {
        let key = (device.vendor_id, device.product_id, device.serial_number.as_deref());
        grouped.entry(key).or_default().push(device);
    }

    // Convert to sorted vec with pre-allocated capacity
    let mut device_groups: Vec<_> = Vec::with_capacity(grouped.len());
    device_groups.extend(grouped);

    // Optimize sorting by sorting in-place with a single comparison
    device_groups.sort_unstable_by(|a, b| {
        let dev_a = &a.1[0]; // First device in group
        let dev_b = &b.1[0];
        dev_a
            .device_type
            .cmp(&dev_b.device_type)
            .then_with(|| dev_a.name.cmp(&dev_b.name))
            .then_with(|| dev_a.interface_number.cmp(&dev_b.interface_number))
    });

    println!("Found {} SteelSeries device(s):\n", device_groups.len());

    for (i, (_key, mut interfaces)) in device_groups.into_iter().enumerate() {
        // Sort interfaces within group - use unstable sort for better performance
        interfaces.sort_unstable_by_key(|d| d.interface_number);

        let device = &interfaces[0]; // Representative device

        println!("  {}. {} [{}]", i + 1, device.name, device.device_type);
        println!("     VID: {:#06x}, PID: {:#06x}", device.vendor_id, device.product_id);

        let control_path = manager.control_path(device.vendor_id, device.product_id);
        for interface in &interfaces {
            let marker = if control_path == Some(interface.path.as_str()) {
                " <- control endpoint"
            } else {
                ""
            };
            println!(
                "       Interface {}: usage_page={:#06x}, usage={:#04x}{}",
                interface.interface_number, interface.usage_page, interface.usage, marker
            );
        }

        if let Some(ref serial) = device.serial_number {
            println!("     Serial: {}", serial);
        }

        println!();
    }
}

/// The keyboard class a product ID is built as by [`DeviceManager::open_keyboard`], read from its
/// [`KeyboardModel`](super::keyboards::models::KeyboardModel) row; a PID without a row is `Generic`.
#[must_use]
pub fn keyboard_class(product_id: u16) -> KeyboardClass {
    keyboard_model(product_id).map_or(KeyboardClass::Generic, |m| m.class)
}

/// Which candidate an on-board profile read runs on. The decision is split out from
/// [`DeviceManager::open_onboard_keyboard`] so the rule is testable without hardware.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OnboardChoice {
    /// Use this candidate (index into the candidate list).
    Use(usize),
    /// No candidate: no keyboard of the selection answers the on-board profile protocol.
    NotFound,
    /// More than one keyboard answers the protocol: the caller has to name one by product ID, or, when they
    /// share a product ID, disconnect all but one.
    Ambiguous,
}

/// The selection rule, over the candidate list in the order the manager lists it. The list is already one entry
/// per physical keyboard (`DeviceManager::keyboards` dedupes the collections of a device), so more than one
/// entry is more than one keyboard and the write must not pick between them. `--device` narrows the list by
/// product ID before it gets here; two keyboards of one model survive that and stay ambiguous, because the
/// manager opens a model's control collection by product ID and cannot tell them apart.
#[must_use]
pub fn onboard_choice(candidates: &[(u16, String)]) -> OnboardChoice {
    match candidates {
        [] => OnboardChoice::NotFound,
        [_] => OnboardChoice::Use(0),
        _ => OnboardChoice::Ambiguous,
    }
}

/// What a keyboard selection for an on-board profile read answered. No `Debug`: the keyboard it carries
/// is a trait object.
pub enum OnboardKeyboard {
    /// The keyboard to read on.
    Keyboard(Box<dyn Keyboard>),
    /// No keyboard of the selection answers the on-board profile protocol. `product_id` is what was asked
    /// for; `None` when the caller asked for "the connected on-board keyboard".
    NotFound { product_id: Option<u16> },
    /// More than one keyboard answers the protocol: `keyboards` lists them (`product_id`, name) and the
    /// caller has to name one, which only a product ID can do between different models.
    Ambiguous { keyboards: Vec<(u16, String)> },
}

#[cfg(test)]
mod tests {
    use super::super::keyboards::apex_m750::CONTROL_INTERFACE as APEX_M750_CONTROL_INTERFACE;
    use super::super::product_ids::{APEX_M750, APEX_PRO_TKL_2023_WIRELESS};
    use super::*;
    use crate::devices::product_ids::{APEX_3, APEX_3_TKL, APEX_7, APEX_PRO, APEX_PRO_TKL_2023};

    fn create_test_device_info(serial: Option<String>) -> DeviceInfo {
        DeviceInfo {
            name: std::borrow::Cow::Borrowed("Test Device"),
            device_type: DeviceType::Keyboard,
            vendor_id: 0x1038,
            product_id: 0x1612,
            interface_number: 1,
            usage_page: STEELSERIES_CONTROL_USAGE_PAGE,
            usage: 0x01,
            serial_number: serial,
            manufacturer: Some("SteelSeries".to_string()),
            path: "path/to/device".to_string(),
        }
    }

    /// Apex Pro TKL 2023 (PID 0x1628) HID collection, as measured via `SetupDiEnumDeviceInterfaces`
    /// + `HidP_GetCaps` on Windows, 2026-08-18. Ten collections share one physical device.
    fn apex_pro_tkl_2023_collection(interface_number: i32, usage_page: u16, usage: u16, path: &str) -> DeviceInfo {
        DeviceInfo {
            name: std::borrow::Cow::Borrowed("Apex Pro TKL (2023)"),
            device_type: DeviceType::Keyboard,
            vendor_id: crate::STEELSERIES_VENDOR_ID,
            product_id: APEX_PRO_TKL_2023,
            interface_number,
            usage_page,
            usage,
            serial_number: None,
            manufacturer: Some("SteelSeries".to_string()),
            path: path.to_string(),
        }
    }

    /// The exact 10 collections measured for PID 0x1628, as `(interface, usage_page, usage, path)`.
    fn apex_pro_tkl_2023_table() -> Vec<(i32, u16, u16, &'static str)> {
        vec![
            (0, 0x0001, 0x02, "mi_00&col01"), // mouse
            (0, 0x0001, 0x06, "mi_00&col02"), // OS keyboard
            (0, 0x000C, 0x01, "mi_00&col03"), // consumer
            (1, 0xFFC0, 0x01, "mi_01"),       // control endpoint: out=65, feature=645
            (2, 0x0001, 0x02, "mi_02&col01"),
            (2, 0x0001, 0x06, "mi_02&col02"),
            (2, 0x000C, 0x01, "mi_02&col03"),
            (3, 0x000C, 0x01, "mi_03&col01"),
            (3, 0x0001, 0x02, "mi_03&col02"),
            (4, 0xFFC1, 0x01, "mi_04"), // vendor-defined but input-only (out=0, feature=0)
        ]
    }

    #[test]
    fn test_control_score_prefers_confirmed_vendor_page_over_other_vendor_pages() {
        let confirmed = control_score(0xFFC0, 1, APEX_PRO_TKL_2023, DeviceType::Keyboard).unwrap();
        let other_vendor = control_score(0xFFC1, 4, APEX_PRO_TKL_2023, DeviceType::Keyboard).unwrap();
        assert!(confirmed > other_vendor, "0xFFC0 must outrank 0xFFC1");
    }

    #[test]
    fn test_control_score_rejects_os_facing_pages_off_the_fallback_interface() {
        // Generic Desktop (mouse and OS keyboard) and Consumer pages never rank via the vendor-
        // page tiers; on any interface other than the legacy per-PID fallback (1, for a
        // non-wireless keyboard) they score None entirely. On the Apex Pro TKL 2023 this covers
        // mi_00, mi_02, and mi_03's collections (interfaces 0, 2, 3).
        assert_eq!(control_score(0x0001, 0, APEX_PRO_TKL_2023, DeviceType::Keyboard), None);
        assert_eq!(control_score(0x0001, 2, APEX_PRO_TKL_2023, DeviceType::Keyboard), None);
        assert_eq!(control_score(0x000C, 3, APEX_PRO_TKL_2023, DeviceType::Keyboard), None);
    }

    #[test]
    fn test_control_score_fallback_tier_is_usage_page_agnostic_on_the_fallback_interface() {
        // Tier 3 (the legacy per-PID interface table) matches by interface number alone, same as
        // the code it replaces — it does not know the difference between a vendor page and an
        // OS-facing page on that interface. This is only safe because, on every PID this crate
        // has verified, nothing OS-facing sits on the fallback interface (confirmed for the Apex
        // Pro TKL 2023: interface 1 carries only the 0xFFC0 control collection). A future PID
        // where that assumption doesn't hold would need a page check added to this tier.
        assert_eq!(
            control_score(0x0001, 1, APEX_PRO_TKL_2023, DeviceType::Keyboard),
            Some(1_000_000)
        );
    }

    #[test]
    fn test_control_score_falls_back_to_per_pid_interface_when_no_vendor_page() {
        // A hypothetical keyboard with no vendor-defined page at all still resolves via the
        // legacy per-PID interface table (interface 1 for a non-wireless keyboard).
        let other_pid = 0x9999;
        assert_eq!(
            control_score(0x0001, 1, other_pid, DeviceType::Keyboard),
            Some(1_000_000)
        );
        assert_eq!(control_score(0x0001, 0, other_pid, DeviceType::Keyboard), None);
    }

    #[test]
    fn test_control_score_wireless_fallback_uses_interface_3() {
        assert_eq!(
            control_score(0x0001, 3, APEX_PRO_TKL_2023_WIRELESS, DeviceType::Keyboard),
            Some(1_000_000)
        );
        assert_eq!(
            control_score(0x0001, 1, APEX_PRO_TKL_2023_WIRELESS, DeviceType::Keyboard),
            None
        );
    }

    #[test]
    fn test_control_score_picks_mi_01_from_full_apex_pro_tkl_2023_table() {
        let scores: Vec<(&str, Option<u32>)> = apex_pro_tkl_2023_table()
            .into_iter()
            .map(|(iface, usage_page, _usage, path)| {
                (
                    path,
                    control_score(usage_page, iface, APEX_PRO_TKL_2023, DeviceType::Keyboard),
                )
            })
            .collect();

        let best = scores.iter().max_by_key(|(_, score)| score.unwrap_or(0)).unwrap();
        assert_eq!(best.0, "mi_01", "mi_01 (0xFFC0) must outscore every other collection");

        // The eight Generic Desktop / Consumer collections never qualify (none of them sit on
        // interface 1, the per-PID fallback for a non-wireless keyboard); only mi_01 (0xFFC0)
        // and mi_04 (0xFFC1) score.
        let none_count = scores.iter().filter(|(_, s)| s.is_none()).count();
        assert_eq!(none_count, 8);
    }

    #[test]
    fn test_devices_by_type_returns_one_representative_for_ten_collections() {
        let mut devices: HashMap<String, DeviceInfo> = HashMap::new();
        for (iface, usage_page, usage, path) in apex_pro_tkl_2023_table() {
            devices.insert(
                path.to_string(),
                apex_pro_tkl_2023_collection(iface, usage_page, usage, path),
            );
        }

        let mut control_cache: HashMap<(u16, u16), DeviceInfo> = HashMap::new();
        control_cache.insert(
            (crate::STEELSERIES_VENDOR_ID, APEX_PRO_TKL_2023),
            apex_pro_tkl_2023_collection(1, 0xFFC0, 0x01, "mi_01"),
        );

        let result = pick_representatives(&devices, &control_cache, DeviceType::Keyboard);
        assert_eq!(
            result.len(),
            1,
            "ten collections of one physical device must dedupe to one entry"
        );
        assert_eq!(result[0].path, "mi_01");
        assert_eq!(result[0].usage_page, 0xFFC0);
    }

    #[test]
    fn test_devices_by_type_representative_is_stable_regardless_of_map_insertion_order() {
        // D1: representative selection must not depend on `HashMap` iteration order, which is
        // randomized per instance. Build the same 10 collections in forward and reverse
        // insertion order and confirm both pick the identical representative.
        let mut control_cache: HashMap<(u16, u16), DeviceInfo> = HashMap::new();
        control_cache.insert(
            (crate::STEELSERIES_VENDOR_ID, APEX_PRO_TKL_2023),
            apex_pro_tkl_2023_collection(1, 0xFFC0, 0x01, "mi_01"),
        );

        let table = apex_pro_tkl_2023_table();

        let mut forward: HashMap<String, DeviceInfo> = HashMap::new();
        for &(iface, usage_page, usage, path) in &table {
            forward.insert(
                path.to_string(),
                apex_pro_tkl_2023_collection(iface, usage_page, usage, path),
            );
        }

        let mut reversed: HashMap<String, DeviceInfo> = HashMap::new();
        for &(iface, usage_page, usage, path) in table.iter().rev() {
            reversed.insert(
                path.to_string(),
                apex_pro_tkl_2023_collection(iface, usage_page, usage, path),
            );
        }

        let rep_forward = pick_representatives(&forward, &control_cache, DeviceType::Keyboard);
        let rep_reversed = pick_representatives(&reversed, &control_cache, DeviceType::Keyboard);

        assert_eq!(rep_forward.len(), 1);
        assert_eq!(rep_reversed.len(), 1);
        assert_eq!(rep_forward[0].path, rep_reversed[0].path);

        // The regression this guards against: a stable representative means a stable DeviceId
        // key, so persisted RGB state/profiles are found again on the next launch.
        let key_forward = crate::device_state::DeviceId::from(rep_forward[0]).to_key();
        let key_reversed = crate::device_state::DeviceId::from(rep_reversed[0]).to_key();
        assert_eq!(key_forward, key_reversed, "DeviceId key must be stable across runs");
    }

    #[test]
    fn test_fingerprint_creation() {
        let info = create_test_device_info(Some("serial123".to_string()));
        let fingerprint = DeviceFingerprint::from_device_info(&info);

        assert_eq!(fingerprint.vendor_id, 0x1038);
        assert_eq!(fingerprint.product_id, 0x1612);
        assert_eq!(fingerprint.interface_number, 1);
        assert_eq!(fingerprint.serial_number, Some("serial123".to_string()));
    }

    #[test]
    fn test_fingerprint_to_id_with_serial() {
        let info = create_test_device_info(Some("serial123".to_string()));
        let fingerprint = DeviceFingerprint::from_device_info(&info);

        // format: vid(dec):pid(hex):iface(hex):serial
        // 4152 = 0x1038
        assert_eq!(fingerprint.to_id(), "4152:1612:0001:serial123");
    }

    #[test]
    fn test_fingerprint_to_id_no_serial() {
        let info = create_test_device_info(None);
        let fingerprint = DeviceFingerprint::from_device_info(&info);

        assert_eq!(fingerprint.to_id(), "4152:1612:0001:no_serial");
    }

    #[test]
    fn test_fingerprint_equality() {
        let info1 = create_test_device_info(Some("serial1".to_string()));
        let fp1 = DeviceFingerprint::from_device_info(&info1);
        let fp2 = DeviceFingerprint::from_device_info(&info1); // Same info

        let mut info2 = info1.clone();
        info2.serial_number = Some("serial2".to_string());
        let fp3 = DeviceFingerprint::from_device_info(&info2);

        assert_eq!(fp1, fp2);
        assert_ne!(fp1, fp3);

        // Test hashing
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};

        let mut hasher1 = DefaultHasher::new();
        fp1.hash(&mut hasher1);
        let hash1 = hasher1.finish();

        let mut hasher2 = DefaultHasher::new();
        fp2.hash(&mut hasher2);
        let hash2 = hasher2.finish();

        assert_eq!(hash1, hash2);
    }

    #[test]
    fn test_registry_entry_lifecycle() {
        let info = create_test_device_info(Some("serial1".to_string()));
        let fingerprint = DeviceFingerprint::from_device_info(&info);

        let mut entry = DeviceRegistryEntry::new(info.clone(), fingerprint.clone());

        assert_eq!(entry.connection_count, 1);
        let initial_seen = entry.last_seen;

        // Sleep briefly to ensure time passes
        std::thread::sleep(std::time::Duration::from_millis(10));

        entry.update_seen();
        assert!(entry.last_seen > initial_seen);
        assert_eq!(entry.connection_count, 1); // Count shouldn't change

        let after_update = entry.last_seen;
        std::thread::sleep(std::time::Duration::from_millis(10));

        entry.increment_connection_count();
        assert_eq!(entry.connection_count, 2);
        assert!(entry.last_seen > after_update);
    }

    #[test]
    fn open_keyboard_rejects_non_keyboard_device() {
        // HidApi init can fail on hosts without HID access; the type check is what is under test.
        let Ok(manager) = DeviceManager::new() else { return };
        let mut info = create_test_device_info(None);
        info.device_type = DeviceType::Headset;

        assert!(matches!(
            manager.open_keyboard(&info),
            Err(Error::DeviceCommunication(msg)) if msg.contains("not a keyboard")
        ));
    }

    #[test]
    fn nova7_pids_route_to_nova7_and_pick_the_0xffc0_collection() {
        use super::super::headsets::nova7::NOVA7_MODELS;
        use super::super::product_ids::{ARCTIS_NOVA_7_22A1, ARCTIS_NOVA_7_RX, ARCTIS_NOVA_PRO_OMNI};

        for m in NOVA7_MODELS {
            assert!(nova7_model(m.product_id).is_some(), "{:#06x}", m.product_id);
            assert!(!super::super::is_detect_only(m.product_id), "{:#06x}", m.product_id);
            let vendor = control_score(0xFFC0, 3, m.product_id, DeviceType::Headset).unwrap();
            let other_vendor = control_score(0xFFC1, 0, m.product_id, DeviceType::Headset).unwrap();
            let standard = control_score(0x000C, 0, m.product_id, DeviceType::Headset);
            assert!(vendor > other_vendor);
            assert_eq!(standard, None);
        }
        assert!(nova7_model(ARCTIS_NOVA_7_RX).is_none());
        assert!(nova7_model(ARCTIS_NOVA_PRO_OMNI).is_none());
        assert!(super::super::is_detect_only(ARCTIS_NOVA_PRO_OMNI));
        assert!(!super::super::is_detect_only(ARCTIS_NOVA_7_22A1));
    }

    #[test]
    fn open_headset_rejects_detect_only_omni() {
        let Ok(manager) = DeviceManager::new() else { return };
        let mut info = create_test_device_info(None);
        info.device_type = DeviceType::Headset;
        info.product_id = super::super::product_ids::ARCTIS_NOVA_PRO_OMNI;

        assert!(matches!(
            manager.open_headset(&info),
            Err(Error::DeviceCommunication(msg)) if msg.contains("not supported yet")
        ));
    }

    #[test]
    fn open_headset_rejects_non_headset_device() {
        let Ok(manager) = DeviceManager::new() else { return };
        let info = create_test_device_info(None);

        assert!(matches!(
            manager.open_headset(&info),
            Err(Error::DeviceCommunication(msg)) if msg.contains("not a headset")
        ));
    }

    #[test]
    fn onboard_choice_needs_a_candidate() {
        assert_eq!(onboard_choice(&[]), OnboardChoice::NotFound);
    }

    #[test]
    fn onboard_choice_accepts_the_only_keyboard() {
        let listed = vec![(0x1612, "Apex 7".to_string())];
        assert_eq!(onboard_choice(&listed), OnboardChoice::Use(0));
    }

    /// The candidate list is one entry per physical keyboard, so two entries of one model are two keyboards
    /// and a write must not pick one of them.
    #[test]
    fn onboard_choice_refuses_two_keyboards_of_one_model() {
        let listed = vec![(0x1612, "Apex 7".to_string()), (0x1612, "Apex 7".to_string())];
        assert_eq!(onboard_choice(&listed), OnboardChoice::Ambiguous);
    }

    #[test]
    fn onboard_choice_asks_for_a_product_id_between_two_models() {
        let listed = vec![(0x1612, "Apex 7".to_string()), (0x1616, "Apex 7 TKL".to_string())];
        assert_eq!(onboard_choice(&listed), OnboardChoice::Ambiguous);
    }

    #[test]
    fn keyboard_class_builds_the_board_the_onboard_protocol_is_measured_on() {
        // The class is the on-board scope: build anything else for 0x1612 and the read has no codec to answer.
        assert_eq!(keyboard_class(APEX_7), KeyboardClass::Apex7);
        assert_eq!(keyboard_class(APEX_3_TKL), KeyboardClass::Apex3Tkl);
        assert_eq!(keyboard_class(APEX_3), KeyboardClass::Apex3);
        assert_eq!(keyboard_class(APEX_PRO_TKL_2023), KeyboardClass::ApexProTkl2023);
        assert_eq!(
            keyboard_class(crate::devices::product_ids::APEX),
            KeyboardClass::ApexLegacy
        );
    }

    #[test]
    fn apex_legacy_zone_expansion_fills_missing_zones_with_the_last_colour() {
        use crate::devices::keyboards::apex::ApexLegacy;
        use crate::rgb::Color;
        let expanded = ApexLegacy::expand_zone_colors(&[Color::RED, Color::BLUE]).unwrap();
        assert_eq!(
            expanded,
            [Color::RED, Color::BLUE, Color::BLUE, Color::BLUE, Color::BLUE]
        );
        assert_eq!(ApexLegacy::expand_zone_colors(&[]).unwrap(), [Color::BLACK; 5]);
    }

    #[test]
    fn apex_legacy_zone_expansion_rejects_a_sixth_colour() {
        use crate::devices::keyboards::apex::ApexLegacy;
        use crate::rgb::Color;
        assert!(ApexLegacy::expand_zone_colors(&[Color::RED; 6]).is_err());
    }

    #[test]
    fn apex_3_zone_frame_fills_missing_zones_with_the_last_colour() {
        use crate::devices::hid_reports::Apex3Command;
        use crate::devices::keyboards::apex::Apex3;
        use crate::rgb::Color;
        let frame = Apex3::colors_frame(&[Color::RED, Color::BLUE]);
        let Apex3Command::Colors(colors) = frame else {
            panic!("a colour frame");
        };
        assert_eq!(colors[0], Color::RED);
        assert!(colors[1..].iter().all(|&c| c == Color::BLUE));
        assert_eq!(Apex3::colors_frame(&[]), Apex3Command::Colors([Color::BLACK; 10]));
    }

    #[test]
    fn keyboard_class_leaves_the_unmeasured_platform_siblings_on_lighting_only() {
        // 0x1614 and 0x1618 moved to the direct-lighting class, 0x1616 to the Apex 3 lighting class; none of them
        // answers the on-board codec, which nobody has read from them.
        assert_eq!(keyboard_class(0x1616), KeyboardClass::Apex3);
    }

    #[test]
    fn apex_m750_control_is_interface_2_only() {
        assert_eq!(APEX_M750_CONTROL_INTERFACE, 2);
        let kb = DeviceType::Keyboard;
        // A vendor page on another interface and a standard page on interface 2: only interface 2 qualifies,
        // and its vendor-defined collection wins over its other collections.
        assert_eq!(control_score(0xFFC0, 1, APEX_M750, kb), None);
        assert_eq!(control_score(0xFF00, 0, APEX_M750, kb), None);
        assert_eq!(control_score(0x0001, 1, APEX_M750, kb), None);
        let vendor = control_score(0xFF00, 2, APEX_M750, kb).unwrap();
        let standard = control_score(0x0001, 2, APEX_M750, kb).unwrap();
        assert!(vendor > standard);
        // Other keyboards keep the interface-1 fallback.
        assert_eq!(control_score(0x0001, 1, APEX_PRO, kb), Some(1_000_000));
    }

    #[test]
    fn open_onboard_keyboard_answers_notfound_for_a_product_id_with_no_keyboard() {
        let Ok(mut manager) = DeviceManager::new() else { return };
        // A product ID no SteelSeries device uses: no candidate, and the read names no family to fall back on.
        match manager.open_onboard_keyboard(Some(0xFEFF)) {
            Ok(OnboardKeyboard::NotFound { product_id }) => assert_eq!(product_id, Some(0xFEFF)),
            Ok(OnboardKeyboard::Keyboard(_)) => panic!("a product ID no device uses answered a keyboard"),
            Ok(OnboardKeyboard::Ambiguous { keyboards }) => {
                panic!("a product ID no device uses answered an ambiguous selection: {keyboards:?}")
            }
            Err(e) => panic!("selection should answer NotFound, not an error: {e}"),
        }
    }

    fn mouse_collection(product_id: u16, interface_number: i32, usage_page: u16, path: &str) -> DeviceInfo {
        DeviceInfo {
            name: std::borrow::Cow::Borrowed("Aerox 9 Wireless (2.4 GHz)"),
            device_type: DeviceType::Mouse,
            vendor_id: crate::STEELSERIES_VENDOR_ID,
            product_id,
            interface_number,
            usage_page,
            usage: 0x01,
            serial_number: None,
            manufacturer: Some("SteelSeries".to_string()),
            path: path.to_string(),
        }
    }

    #[test]
    fn mouse_control_endpoint_is_the_models_interface_and_nothing_else() {
        use super::super::product_ids::{AEROX_9_WIRELESS_DONGLE, RIVAL_5};

        let vendor = control_score(0xFF00, 3, AEROX_9_WIRELESS_DONGLE, DeviceType::Mouse).unwrap();
        let plain = control_score(0x0001, 3, AEROX_9_WIRELESS_DONGLE, DeviceType::Mouse).unwrap();
        assert!(vendor > plain);
        assert_eq!(
            control_score(0xFF00, 0, AEROX_9_WIRELESS_DONGLE, DeviceType::Mouse),
            None
        );
        assert_eq!(
            control_score(0xFFC0, 1, AEROX_9_WIRELESS_DONGLE, DeviceType::Mouse),
            None
        );
        assert!(control_score(0x0001, 0, RIVAL_5, DeviceType::Mouse).is_some());
        assert_eq!(control_score(0xFF00, 3, RIVAL_5, DeviceType::Mouse), None);
        assert_eq!(control_score(0xFF00, 3, 0xFFFF, DeviceType::Mouse), None);
    }

    #[test]
    fn rival_600_takes_its_commands_on_interface_0_only() {
        use super::super::product_ids::{RIVAL_600, RIVAL_600_DOTA_2};

        for pid in [RIVAL_600, RIVAL_600_DOTA_2] {
            // The Rival 600 `0x1724` report descriptors on Linux (sysfs, 2026-12-04): interface 0 is the vendor
            // page 0xFFC0, interfaces 1 and 2 are pointer and keyboard collections (usage page 0x0001).
            assert!(control_score(0xFFC0, 0, pid, DeviceType::Mouse).is_some(), "{pid:#06x}");
            assert_eq!(control_score(0x0001, 1, pid, DeviceType::Mouse), None, "{pid:#06x}");
            assert_eq!(control_score(0x0001, 2, pid, DeviceType::Mouse), None, "{pid:#06x}");
            assert_eq!(control_score(0xFFC0, 3, pid, DeviceType::Mouse), None, "{pid:#06x}");
        }
    }

    #[test]
    fn mice_are_listed_once_and_never_as_keyboards_or_headsets() {
        use super::super::product_ids::AEROX_9_WIRELESS_DONGLE;

        let mut devices = HashMap::new();
        for (path, interface, page) in [("mi_00", 0, 0x0001), ("mi_03", 3, 0xFF00)] {
            let info = mouse_collection(AEROX_9_WIRELESS_DONGLE, interface, page, path);
            devices.insert(path.to_string(), info);
        }
        let mut control_cache = HashMap::new();
        let control = devices["mi_03"].clone();
        control_cache.insert((control.vendor_id, control.product_id), control);

        assert!(pick_representatives(&devices, &control_cache, DeviceType::Keyboard).is_empty());
        assert!(pick_representatives(&devices, &control_cache, DeviceType::Headset).is_empty());
        let mice = pick_representatives(&devices, &control_cache, DeviceType::Mouse);
        assert_eq!(mice.len(), 1);
        assert_eq!(mice[0].path, "mi_03");
    }

    #[test]
    fn open_mouse_rejects_non_mouse_and_unlisted_mouse_devices() {
        let Ok(manager) = DeviceManager::new() else { return };
        let info = create_test_device_info(None);
        assert!(matches!(
            manager.open_mouse(&info),
            Err(Error::DeviceCommunication(msg)) if msg.contains("not a mouse")
        ));

        let unlisted = mouse_collection(0x182E, 0, 0x0001, "prime");
        assert!(matches!(
            manager.open_mouse(&unlisted),
            Err(Error::UnsupportedDevice { product_id: 0x182E, .. })
        ));
    }
}
