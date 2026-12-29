//! `[EXPERIMENTAL]` GPU readings for the OLED monitor and `ssgg stats`: `nvidia-smi` when it is on `PATH` (Linux and
//! Windows), else on Linux the DRM sysfs nodes of the amdgpu, xe and i915 drivers, and on Windows the PDH counters of
//! any card plus an AMD card's temperature through ADL ([`gpu_windows`]). Other platforms read nothing. Ported from
//! the OpenGG fork (`src/stats/gpu.rs`, Lampadina17/OpenGG, MIT) without its DXGI total memory; the Linux sources are
//! not run on a Linux machine from `ssgg` yet.

#[cfg(any(target_os = "linux", windows))]
use std::path::{Path, PathBuf};

#[cfg(windows)]
use super::gpu_windows;

/// One GPU reading. Each field is `None` when the source does not report it.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct GpuSnapshot {
    /// Load, 0 to 100.
    pub load_percent: Option<f32>,
    /// Core temperature in degrees Celsius.
    pub temp_c: Option<f32>,
    /// Core clock in MHz.
    pub clock_mhz: Option<u32>,
    pub vram_used_bytes: Option<u64>,
    pub vram_total_bytes: Option<u64>,
}

enum Source {
    #[cfg(any(target_os = "linux", windows))]
    Nvidia(PathBuf),
    /// Windows without `nvidia-smi`: PDH counters, the temperature from ADL when there is an AMD driver.
    #[cfg(windows)]
    Pdh(gpu_windows::Pdh),
    /// The `device` directory of a DRM card.
    #[cfg(target_os = "linux")]
    Drm(PathBuf),
    None,
}

/// Finds the GPU source once and reads it on demand.
pub struct GpuProbe {
    source: Source,
}

impl GpuProbe {
    /// Look for a source without running anything.
    pub fn detect() -> Self {
        #[cfg(any(target_os = "linux", windows))]
        if let Some(path) = find_on_path(NVIDIA_SMI) {
            return Self {
                source: Source::Nvidia(path),
            };
        }
        #[cfg(windows)]
        if let Some(pdh) = gpu_windows::Pdh::open() {
            return Self {
                source: Source::Pdh(pdh),
            };
        }
        #[cfg(target_os = "linux")]
        {
            if let Some(device) = find_drm_device() {
                return Self {
                    source: Source::Drm(device),
                };
            }
        }
        Self { source: Source::None }
    }

    /// A reading, or `None` when there is no source or it did not answer. `nvidia-smi` may take up to
    /// [`NVIDIA_SMI_TIMEOUT`], so call this off the async runtime's worker threads.
    pub fn sample(&self) -> Option<GpuSnapshot> {
        match &self.source {
            #[cfg(any(target_os = "linux", windows))]
            Source::Nvidia(path) => sample_nvidia(path),
            #[cfg(windows)]
            Source::Pdh(pdh) => pdh.sample().map(|snapshot| GpuSnapshot {
                temp_c: gpu_windows::adl_temperature(),
                ..snapshot
            }),
            #[cfg(target_os = "linux")]
            Source::Drm(device) => sample_drm(device),
            Source::None => None,
        }
    }
}

#[cfg(any(target_os = "linux", windows))]
const NVIDIA_SMI: &str = if cfg!(windows) { "nvidia-smi.exe" } else { "nvidia-smi" };

/// How long `nvidia-smi` may take before the reading is dropped.
pub const NVIDIA_SMI_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

/// The first line of `nvidia-smi --query-gpu=utilization.gpu,temperature.gpu,clocks.current.graphics,memory.used,
/// memory.total --format=csv,noheader,nounits`, as in `23, 45, 1200, 1024, 8192` (memory in MiB). A field the card
/// does not report (`[N/A]`) reads as `None`.
#[must_use]
pub fn parse_nvidia_smi(stdout: &str) -> Option<GpuSnapshot> {
    let fields: Vec<&str> = stdout.lines().next()?.split(',').map(str::trim).collect();
    if fields.len() < 5 {
        return None;
    }
    let mib = |field: &str| field.parse::<f64>().ok().map(|mib| (mib * 1024.0 * 1024.0) as u64);
    Some(GpuSnapshot {
        load_percent: fields[0].parse().ok().filter(|load| (0.0..=100.0).contains(load)),
        temp_c: fields[1].parse().ok(),
        clock_mhz: fields[2].parse().ok(),
        vram_used_bytes: mib(fields[3]),
        vram_total_bytes: mib(fields[4]),
    })
}

/// The current core clock out of an amdgpu `pp_dpm_sclk` file, whose active level carries a `*`
/// (`1: 1800Mhz *`).
#[must_use]
pub fn parse_dpm_clock(text: &str) -> Option<u32> {
    let line = text.lines().find(|line| line.trim_end().ends_with('*'))?;
    let (_, rest) = line.split_once(':')?;
    let digits = rest.trim().trim_end_matches('*').trim().to_ascii_lowercase();
    digits.strip_suffix("mhz")?.trim().parse().ok()
}

#[cfg(any(target_os = "linux", windows))]
fn find_on_path(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

#[cfg(any(target_os = "linux", windows))]
fn sample_nvidia(path: &Path) -> Option<GpuSnapshot> {
    use std::io::Read;
    use std::process::{Command, Stdio};

    let mut command = Command::new(path);
    command
        .args([
            "--query-gpu=utilization.gpu,temperature.gpu,clocks.current.graphics,memory.used,memory.total",
            "--format=csv,noheader,nounits",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console flashes up when the GUI or the daemon samples.
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().ok()?;
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if started.elapsed() < NVIDIA_SMI_TIMEOUT => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Ok(None) => {
                if let Err(e) = child.kill().and_then(|()| child.wait().map(drop)) {
                    tracing::debug!("nvidia-smi did not stop after the timeout: {e}");
                }
                return None;
            }
            _ => return None,
        }
    }
    let mut stdout = String::new();
    child.stdout.take()?.read_to_string(&mut stdout).ok()?;
    parse_nvidia_smi(&stdout)
}

/// The `device` directory of the first DRM card with a load or memory node (amdgpu, xe).
#[cfg(target_os = "linux")]
fn find_drm_device() -> Option<PathBuf> {
    let mut cards: Vec<PathBuf> = std::fs::read_dir("/sys/class/drm")
        .ok()?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("card") && !name.contains('-'))
        })
        .collect();
    cards.sort();
    cards
        .into_iter()
        .map(|card| card.join("device"))
        .find(|device| device.join("gpu_busy_percent").is_file() || device.join("mem_info_vram_total").is_file())
}

#[cfg(target_os = "linux")]
fn sample_drm(device: &Path) -> Option<GpuSnapshot> {
    let number = |name: &str| -> Option<u64> { std::fs::read_to_string(device.join(name)).ok()?.trim().parse().ok() };
    let temp_c = std::fs::read_dir(device.join("hwmon"))
        .ok()?
        .filter_map(|entry| entry.ok())
        .find_map(|entry| std::fs::read_to_string(entry.path().join("temp1_input")).ok())
        .and_then(|millis| millis.trim().parse::<i64>().ok())
        .map(|millis| millis as f32 / 1000.0);
    let snapshot = GpuSnapshot {
        load_percent: number("gpu_busy_percent")
            .map(|load| load as f32)
            .filter(|load| *load <= 100.0),
        temp_c,
        clock_mhz: std::fs::read_to_string(device.join("pp_dpm_sclk"))
            .ok()
            .and_then(|text| parse_dpm_clock(&text)),
        vram_used_bytes: number("mem_info_vram_used"),
        vram_total_bytes: number("mem_info_vram_total"),
    };
    (snapshot != GpuSnapshot::default()).then_some(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvidia_smi_line_parses_and_missing_fields_stay_none() {
        let snapshot = parse_nvidia_smi("23, 45, 1200, 1024, 8192\n").unwrap();
        assert_eq!(snapshot.load_percent, Some(23.0));
        assert_eq!(snapshot.temp_c, Some(45.0));
        assert_eq!(snapshot.clock_mhz, Some(1200));
        assert_eq!(snapshot.vram_used_bytes, Some(1024 * 1024 * 1024));
        assert_eq!(snapshot.vram_total_bytes, Some(8 * 1024 * 1024 * 1024));

        let partial = parse_nvidia_smi("[N/A], 51, [N/A], 512, 4096").unwrap();
        assert_eq!(partial.load_percent, None);
        assert_eq!(partial.clock_mhz, None);
        assert_eq!(partial.temp_c, Some(51.0));

        assert_eq!(parse_nvidia_smi(""), None);
        assert_eq!(parse_nvidia_smi("23, 45"), None);
    }

    #[test]
    fn dpm_clock_is_the_starred_level() {
        assert_eq!(parse_dpm_clock("0: 500Mhz\n1: 1800Mhz *\n2: 2400Mhz\n"), Some(1800));
        assert_eq!(parse_dpm_clock("0: 500Mhz \n1: 1800Mhz\n"), None);
        assert_eq!(parse_dpm_clock(""), None);
    }
}
