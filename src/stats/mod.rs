//! `[EXPERIMENTAL]` System statistics for the OLED monitor (`ssgg oled monitor`, the daemon's
//! `[oled] mode = "monitor"`).
//!
//! CPU load, clock and memory come from `sysinfo`. The CPU temperature is the hwmon sensor of a CPU driver on Linux
//! (`coretemp`, `k10temp`, ...) as `sysinfo` lists it; on Windows `sysinfo` has no CPU sensor without admin rights,
//! so the reading is usually absent and shows as `N/A`; there the LibreHardwareMonitor app's web server
//! ([`lhm`], `127.0.0.1:8085`) supplies the temperature, load and clock when it runs. GPU readings come from [`gpu`] (Linux and Windows). The four pages
//! follow the system monitor of the OpenGG fork (Lampadina17/OpenGG, MIT), which copies GG's: a GG icon in a
//! 32-pixel column on the left and two lines of text; a value the machine does not report shows as `N/A`.

pub mod gpu;
mod gpu_windows;
pub mod lhm;

use crate::config::OledPage;
use crate::devices::keyboards::oled::{OLED_FRAME_LEN, OLED_HEIGHT, draw_icon, draw_text};
use crate::devices::keyboards::oled_icons::{self, Icon};
use gpu::{GpuProbe, GpuSnapshot};
use lhm::Lhm;
use sysinfo::{Components, System};

/// Chip names whose sensors are the CPU's (the first word of `sysinfo`'s Linux label, `coretemp Package id 0`).
const CPU_CHIPS: &[&str] = &["coretemp", "k10temp", "zenpower", "cpu_thermal", "soc_thermal", "cpuss"];
/// Sensor labels that stand for the whole package, preferred over a single core.
const PACKAGE_LABELS: &[&str] = &["package", "tdie", "tctl"];
/// Text starts two pixels right of the 32-pixel icon column, as in GG's screener.
const TEXT_X: usize = 34;
/// Tops of the two 16-pixel text lines: GG's spacing for two lines on a 40-pixel screen.
const LINE_TOPS: [usize; 2] = [2, 21];
const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

/// One reading of the machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct SystemSnapshot {
    /// Load over all cores, 0 to 100.
    pub cpu_percent: f32,
    /// Average core clock, `None` when the platform reports none.
    pub cpu_ghz: Option<f32>,
    /// CPU package temperature, `None` when no CPU sensor is readable.
    pub cpu_temp_c: Option<f32>,
    /// Used memory, 0 to 100.
    pub ram_percent: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    /// `None` without a GPU source (always off Linux and Windows).
    pub gpu: Option<GpuSnapshot>,
}

/// One screen of the monitor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MonitorPage {
    Cpu,
    Gpu,
    Ram,
    Temp,
}

impl MonitorPage {
    /// The order `page = "auto"` shows them in.
    pub const ALL: [Self; 4] = [Self::Cpu, Self::Gpu, Self::Ram, Self::Temp];

    /// The page to show after `switches` page changes: the configured page, or with `auto` each in turn.
    #[must_use]
    pub fn at(page: OledPage, switches: u64) -> Self {
        match page {
            OledPage::Auto => Self::ALL[(switches % Self::ALL.len() as u64) as usize],
            OledPage::Cpu => Self::Cpu,
            OledPage::Gpu => Self::Gpu,
            OledPage::Ram => Self::Ram,
            OledPage::Temp => Self::Temp,
        }
    }

    fn icon(self) -> &'static Icon {
        match self {
            Self::Cpu => &oled_icons::CPU,
            Self::Gpu => &oled_icons::GPU,
            Self::Ram => &oled_icons::RAM,
            Self::Temp => &oled_icons::TEMP,
        }
    }
}

/// Reads [`SystemSnapshot`]s. CPU load is the change since the previous reading, so the first one is 0 unless
/// [`sysinfo::MINIMUM_CPU_UPDATE_INTERVAL`] passes between [`StatsCollector::new`] and it.
pub struct StatsCollector {
    system: System,
    components: Option<Components>,
    gpu: GpuProbe,
    lhm: Lhm,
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
            gpu: GpuProbe::detect(),
            lhm: Lhm::default(),
        })
    }

    /// A reading. May block for up to [`gpu::NVIDIA_SMI_TIMEOUT`] while `nvidia-smi` answers.
    pub fn snapshot(&mut self) -> SystemSnapshot {
        self.system.refresh_cpu_usage();
        self.system.refresh_cpu_frequency();
        self.system.refresh_memory();
        let lhm = self.lhm.sample().unwrap_or_default();
        let cpu_temp_c = self.components.as_mut().and_then(|components| {
            components.refresh(false);
            let readings: Vec<(&str, f32)> = components
                .iter()
                .filter_map(|component| Some((component.label(), component.temperature()?)))
                .collect();
            pick_cpu_temp(&readings)
        });
        let cpu_temp_c = lhm.temp_c.or(cpu_temp_c);
        let clocks: Vec<u64> = self
            .system
            .cpus()
            .iter()
            .map(sysinfo::Cpu::frequency)
            .filter(|&mhz| mhz > 0)
            .collect();
        let cpu_ghz = lhm.clock_ghz.or_else(|| {
            (!clocks.is_empty()).then(|| (clocks.iter().sum::<u64>() as f64 / clocks.len() as f64 / 1000.0) as f32)
        });
        let (used, total) = (self.system.used_memory(), self.system.total_memory());
        SystemSnapshot {
            cpu_percent: lhm
                .load_percent
                .unwrap_or_else(|| self.system.global_cpu_usage().clamp(0.0, 100.0)),
            cpu_ghz,
            cpu_temp_c,
            ram_percent: if total == 0 {
                0.0
            } else {
                (used as f64 / total as f64 * 100.0) as f32
            },
            ram_used_gb: (used as f64 / GIB) as f32,
            ram_total_gb: (total as f64 / GIB) as f32,
            gpu: self.gpu.sample(),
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

/// The two text lines of a page, at most 11 characters each to fit right of the icon.
#[must_use]
pub fn page_lines(page: MonitorPage, snapshot: &SystemSnapshot) -> [String; 2] {
    let na = || "N/A".to_string();
    let gb = |used: f64, total: f64| format!("{used:.1}/{total:.1}GB");
    let celsius = |name: &str, temp: Option<f32>| {
        temp.map_or_else(|| format!("{name}: N/A"), |temp| format!("{name}: {temp:.1}C"))
    };
    let gpu = snapshot.gpu.unwrap_or_default();
    match page {
        MonitorPage::Cpu => [
            format!("CPU {:.0}%", snapshot.cpu_percent),
            snapshot.cpu_ghz.map_or_else(na, |ghz| format!("{ghz:.1} GHz")),
        ],
        MonitorPage::Gpu => [
            gpu.load_percent
                .map_or_else(|| "GPU N/A".to_string(), |load| format!("GPU {load:.0}%")),
            gpu.clock_mhz
                .map(|mhz| format!("{:.1} GHz", f64::from(mhz) / 1000.0))
                .or_else(|| {
                    let (used, total) = (gpu.vram_used_bytes?, gpu.vram_total_bytes?);
                    (total > 0).then(|| gb(used as f64 / GIB, total as f64 / GIB))
                })
                .unwrap_or_else(na),
        ],
        MonitorPage::Ram => [
            format!("RAM {:.0}%", snapshot.ram_percent),
            gb(f64::from(snapshot.ram_used_gb), f64::from(snapshot.ram_total_gb)),
        ],
        MonitorPage::Temp => [celsius("CPU", snapshot.cpu_temp_c), celsius("GPU", gpu.temp_c)],
    }
}

/// The picture of one page, row-major: the page's GG icon centred in the left 32-pixel column, the two lines of
/// [`page_lines`] to its right.
#[must_use]
pub fn render(page: MonitorPage, snapshot: &SystemSnapshot) -> [u8; OLED_FRAME_LEN] {
    let mut frame = [0u8; OLED_FRAME_LEN];
    let icon = page.icon();
    draw_icon(&mut frame, icon, 0, OLED_HEIGHT.saturating_sub(icon.rows.len()) / 2);
    for (line, top) in page_lines(page, snapshot).iter().zip(LINE_TOPS) {
        draw_text(&mut frame, line, TEXT_X, top);
    }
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

    fn sample() -> SystemSnapshot {
        SystemSnapshot {
            cpu_percent: 23.4,
            cpu_ghz: Some(4.3),
            cpu_temp_c: Some(62.0),
            ram_percent: 41.0,
            ram_used_gb: 6.5,
            ram_total_gb: 15.6,
            gpu: None,
        }
    }

    #[test]
    fn the_render_is_deterministic_and_shows_something() {
        let snapshot = sample();
        for page in MonitorPage::ALL {
            let frame = render(page, &snapshot);
            assert_eq!(frame, render(page, &snapshot));
            assert!(frame.iter().any(|&b| b != 0));
        }
        let no_temp = SystemSnapshot {
            cpu_temp_c: None,
            ..snapshot
        };
        assert_ne!(
            render(MonitorPage::Temp, &snapshot),
            render(MonitorPage::Temp, &no_temp)
        );
    }

    #[test]
    fn page_text_fits_and_missing_values_say_na() {
        let snapshot = sample();
        assert_eq!(page_lines(MonitorPage::Cpu, &snapshot), ["CPU 23%", "4.3 GHz"]);
        assert_eq!(page_lines(MonitorPage::Ram, &snapshot), ["RAM 41%", "6.5/15.6GB"]);
        assert_eq!(page_lines(MonitorPage::Gpu, &snapshot), ["GPU N/A", "N/A"]);
        assert_eq!(page_lines(MonitorPage::Temp, &snapshot), ["CPU: 62.0C", "GPU: N/A"]);
        let with_gpu = SystemSnapshot {
            gpu: Some(GpuSnapshot {
                load_percent: Some(87.0),
                temp_c: Some(71.0),
                clock_mhz: None,
                vram_used_bytes: Some(2 * 1024 * 1024 * 1024),
                vram_total_bytes: Some(8 * 1024 * 1024 * 1024),
            }),
            ..snapshot
        };
        assert_eq!(page_lines(MonitorPage::Gpu, &with_gpu), ["GPU 87%", "2.0/8.0GB"]);
        for page in MonitorPage::ALL {
            for line in page_lines(page, &with_gpu) {
                assert!(line.len() <= 11, "{line}");
            }
        }
    }

    #[test]
    fn auto_cycles_through_every_page_and_a_fixed_page_stays() {
        let shown: Vec<MonitorPage> = (0..5).map(|n| MonitorPage::at(OledPage::Auto, n)).collect();
        assert_eq!(
            shown,
            [
                MonitorPage::Cpu,
                MonitorPage::Gpu,
                MonitorPage::Ram,
                MonitorPage::Temp,
                MonitorPage::Cpu
            ]
        );
        assert_eq!(MonitorPage::at(OledPage::Ram, 3), MonitorPage::Ram);
    }
}
