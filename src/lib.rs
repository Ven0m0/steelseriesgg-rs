//! # SteelSeries GG for Linux
//!
//! A complete open-source replacement for SteelSeries GG on Linux.
//!
//! ## Features
//!
//! - **Device Control**: RGB lighting and more for SteelSeries devices
//! - **Audio Mixer**: Multi-channel audio mixing (Game, Chat, Media, Aux, Mic)
//! - **GameSense**: HTTP API server for game integration and reactive lighting
//! - **Profiles**: Save and load device configurations
//!
//! ## Supported Devices
//!
//! - Keyboards: Apex Pro, Apex 3 TKL, and more
//! - Headsets: Arctis Nova Pro, Arctis 7/9, and more

pub mod config;
pub mod device_state;
pub mod devices;
pub mod diagnostics_export;
pub mod error;
pub mod fs_utils;
pub mod gamesense;
pub mod gui;
pub mod input;
pub mod performance;
pub mod pollrate;
pub mod profiles;
pub mod rgb;
pub mod stats;
pub mod validation;

#[cfg(any(feature = "audio", feature = "sonar"))]
pub mod audio;

pub use error::{Error, Result};

/// SteelSeries USB Vendor ID (official USB-IF assignment)
/// Used to filter HID devices during enumeration
pub const STEELSERIES_VENDOR_ID: u16 = 0x1038;

/// SteelSeries GG's engine rewrites the whole keyboard about 19 times a second, so anything `ssgg` sends is replaced
/// within a frame or two while it runs. Always `false` off Windows, where GG does not exist.
#[must_use]
pub fn gg_engine_running() -> bool {
    #[cfg(windows)]
    {
        use sysinfo::{ProcessesToUpdate, System};

        let Ok(mut sys) = System::new() else {
            return false;
        };
        sys.refresh_processes(ProcessesToUpdate::All, true);
        sys.processes_by_name(std::ffi::OsStr::new("SteelSeriesEngine.exe"))
            .next()
            .is_some()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Re-export commonly used types
pub mod prelude {
    pub use crate::devices::{Device, DeviceInfo, DeviceManager, DeviceType};
    pub use crate::error::{Error, Result};
    pub use crate::performance::{PerformanceManager, PerformanceStats};
    pub use crate::rgb::{Color, Effect, PerKeyEffect, PerKeyRgbController, RgbController};
    pub use crate::validation::{RgbValidator, ValidationReport, ValidationResult};
}
