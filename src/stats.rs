//! `[EXPERIMENTAL]` System statistics for the OLED monitor (`ssgg oled monitor`, the daemon's `oled_monitor`).
//!
//! CPU load and memory come from `sysinfo`. The CPU temperature is the hwmon sensor of a CPU driver on Linux
//! (`coretemp`, `k10temp`, ...) as `sysinfo` lists it; on Windows `sysinfo` has no CPU sensor without admin rights,
//! so the reading is usually absent and shows as `--C`. Ported in idea from the OpenGG fork (`src/stats`,
//! Lampadina17/OpenGG, MIT), not in code: the fork reads `/sys/class/hwmon` itself.

use crate::devices::keyboards::oled::{OLED_FRAME_LEN, draw_text};
use sysinfo::{Components, System};

/// Chip names whose sensors are the CPU's (the first word of `sysinfo`'s Linux label, `coretemp Package id 0`).
const CPU_CHIPS: &[&str] = &["coretemp", "k10temp", "zenpower", "cpu_thermal", "soc_thermal", "cpuss"];
/// Sensor labels that stand for the whole package, preferred over a single core.
const PACKAGE_LABELS: &[&str] = &["package", "tdie", "tctl"];

/// One reading of the machine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SystemSnapshot {
    /// Load over all cores, 0 to 100.
    pub cpu_percent: f32,
    /// CPU package temperature, `None` when no CPU sensor is readable.
    pub cpu_temp_c: Option<f32>,
    /// Used memory, 0 to 100.
    pub ram_percent: f32,
}

/// Reads [`SystemSnapshot`]s. CPU load is the change since the previous reading, so the first one is 0 unless
/// [`sysinfo::MINIMUM_CPU_UPDATE_INTERVAL`] passes between [`StatsCollector::new`] and it.
pub struct StatsCollector {
    system: System,
    components: Option<Components>,
}

impl StatsCollector {
    /// # Errors
    ///
    /// [`crate::Error::Other`] when `sysinfo` cannot initialise on this platform. Missing temperature sensors are
    /// not an error.
    pub fn new() -> crate::Result<Self> {
        let mut system =
            System::new().map_err(|e| crate::Error::Other(format!("could not read system information: {e}")))?;
        // Lists the cores first: a `System::new()` knows none, so `refresh_cpu_usage` alone would report 0.
        system.refresh_cpu_all();
        Ok(Self {
            system,
            components: Components::new_with_refreshed_list().ok(),
        })
    }

    pub fn snapshot(&mut self) -> SystemSnapshot {
        self.system.refresh_cpu_usage();
        self.system.refresh_memory();
        let cpu_temp_c = self.components.as_mut().and_then(|components| {
            components.refresh(false);
            let readings: Vec<(&str, f32)> = components
                .iter()
                .filter_map(|component| Some((component.label(), component.temperature()?)))
                .collect();
            pick_cpu_temp(&readings)
        });
        let total = self.system.total_memory();
        SystemSnapshot {
            cpu_percent: self.system.global_cpu_usage().clamp(0.0, 100.0),
            cpu_temp_c,
            ram_percent: if total == 0 {
                0.0
            } else {
                (self.system.used_memory() as f64 / total as f64 * 100.0) as f32
            },
        }
    }
}

/// The CPU temperature out of `(label, degrees)` sensor readings: a package sensor (`Package`, `Tdie`, `Tctl`) of a
/// CPU chip if there is one, else the hottest reading of a CPU chip. Non-finite and out-of-range values are ignored.
#[must_use]
pub fn pick_cpu_temp(readings: &[(&str, f32)]) -> Option<f32> {
    let cpu: Vec<(String, f32)> = readings
        .iter()
        .filter(|(_, temp)| temp.is_finite() && *temp > -20.0 && *temp <= 150.0)
        .map(|(label, temp)| (label.to_lowercase(), *temp))
        .filter(|(label, _)| CPU_CHIPS.iter().any(|chip| label.contains(chip)))
        .collect();
    cpu.iter()
        .find(|(label, _)| PACKAGE_LABELS.iter().any(|package| label.contains(package)))
        .map(|&(_, temp)| temp)
        .or_else(|| cpu.iter().map(|&(_, temp)| temp).reduce(f32::max))
}

/// The monitor picture: `CPU  23%  62C` over `RAM  41%`, two 16-pixel lines of the OLED font, row-major.
#[must_use]
pub fn render(snapshot: &SystemSnapshot) -> [u8; OLED_FRAME_LEN] {
    let temp = snapshot
        .cpu_temp_c
        .map_or_else(|| "--C".to_string(), |temp| format!("{:>2.0}C", temp));
    let mut frame = [0u8; OLED_FRAME_LEN];
    draw_text(
        &mut frame,
        &format!("CPU {:>3.0}% {temp:>3}", snapshot.cpu_percent),
        0,
        2,
    );
    draw_text(&mut frame, &format!("RAM {:>3.0}%", snapshot.ram_percent), 0, 22);
    frame
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_package_sensor_beats_a_hotter_core() {
        let readings = [
            ("coretemp Core 0", 80.0),
            ("coretemp Package id 0", 62.0),
            ("nvme Composite", 95.0),
        ];
        assert_eq!(pick_cpu_temp(&readings), Some(62.0));
        assert_eq!(
            pick_cpu_temp(&[("k10temp Tctl", 55.5), ("k10temp Tccd1", 60.0)]),
            Some(55.5)
        );
    }

    #[test]
    fn without_a_package_sensor_the_hottest_cpu_reading_wins_and_other_chips_are_ignored() {
        let readings = [
            ("coretemp Core 0", 50.0),
            ("coretemp Core 1", 58.0),
            ("amdgpu edge", 90.0),
        ];
        assert_eq!(pick_cpu_temp(&readings), Some(58.0));
        assert_eq!(pick_cpu_temp(&[("amdgpu edge", 90.0), ("nvme Composite", 40.0)]), None);
        assert_eq!(pick_cpu_temp(&[]), None);
    }

    #[test]
    fn glitch_readings_are_dropped() {
        let readings = [
            ("coretemp Package id 0", f32::NAN),
            ("coretemp Core 0", f32::INFINITY),
            ("coretemp Core 1", -20.0),
            ("coretemp Core 2", 151.0),
            ("coretemp Core 3", 47.0),
        ];
        assert_eq!(pick_cpu_temp(&readings), Some(47.0));
    }

    #[test]
    fn the_render_is_deterministic_and_shows_something() {
        let snapshot = SystemSnapshot {
            cpu_percent: 23.4,
            cpu_temp_c: Some(62.0),
            ram_percent: 41.0,
        };
        let frame = render(&snapshot);
        assert_eq!(frame, render(&snapshot));
        assert!(frame.iter().any(|&b| b != 0));
        let no_temp = render(&SystemSnapshot {
            cpu_temp_c: None,
            ..snapshot
        });
        assert_ne!(frame, no_temp);
    }
}
