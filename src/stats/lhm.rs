//! `[EXPERIMENTAL]` CPU readings from the LibreHardwareMonitor app's web server (Windows only).
//!
//! `sysinfo` has no CPU temperature or live clock on Windows. LibreHardwareMonitor (with the PawnIO driver) reads
//! them, and its "Remote Web Server" option serves them as JSON on `http://127.0.0.1:8085/data.json`. Nothing
//! here starts LibreHardwareMonitor; without it the fetch fails and the caller keeps its own values. Untested
//! against a live LibreHardwareMonitor on the owner's machine until the owner confirms it.

use std::time::{Duration, Instant};

#[cfg(windows)]
use std::io::{Read, Write};
#[cfg(windows)]
use std::net::{Ipv4Addr, SocketAddr, TcpStream};

/// How long to leave LibreHardwareMonitor alone after a failed fetch, so a machine without it pays the connect
/// timeout once in a while, not on every frame.
const RETRY_AFTER: Duration = Duration::from_secs(10);

/// What the monitor takes from LibreHardwareMonitor; every field is `None` when its sensor is absent.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct LhmCpu {
    pub temp_c: Option<f32>,
    pub load_percent: Option<f32>,
    pub clock_ghz: Option<f32>,
}

/// Fetches [`LhmCpu`] readings and remembers when the last fetch failed.
#[derive(Default)]
pub struct Lhm {
    failed_at: Option<Instant>,
}

impl Lhm {
    /// The current readings, `None` when LibreHardwareMonitor is not answering (always off Windows).
    pub fn sample(&mut self) -> Option<LhmCpu> {
        #[cfg(windows)]
        {
            if self.failed_at.is_some_and(|at| at.elapsed() < RETRY_AFTER) {
                return None;
            }
            // shortcut: fixed port 8085, no basic auth; add a [stats] setting if asked
            let cpu = fetch().and_then(|json| parse(&json));
            self.failed_at = cpu.is_none().then(Instant::now);
            cpu
        }
        #[cfg(not(windows))]
        {
            let _ = (&self.failed_at, RETRY_AFTER);
            None
        }
    }
}

#[cfg(windows)]
fn fetch() -> Option<String> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, 8085));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(200)).ok()?;
    stream.set_read_timeout(Some(Duration::from_millis(500))).ok()?;
    stream.set_write_timeout(Some(Duration::from_millis(500))).ok()?;
    stream
        .write_all(b"GET /data.json HTTP/1.0\r\nHost: 127.0.0.1:8085\r\n\r\n")
        .ok()?;
    let mut bytes = Vec::new();
    // HTTP/1.0: the server closes after the body. The cap keeps a wrong service on this port from filling memory.
    stream.take(8 << 20).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let (head, body) = text.split_once("\r\n\r\n")?;
    head.starts_with("HTTP/1.").then_some(())?;
    head.lines()
        .next()?
        .split_whitespace()
        .nth(1)
        .filter(|code| *code == "200")?;
    Some(body.to_string())
}

/// The CPU sensors out of LibreHardwareMonitor's `data.json`, `None` when the text is not that tree or holds no CPU
/// sensor. CPU sensors have a `SensorId` under `/intelcpu/` or `/amdcpu/`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn parse(json: &str) -> Option<LhmCpu> {
    let root: serde_json::Value = serde_json::from_str(json).ok()?;
    let mut temps = Vec::new();
    let mut load = None;
    let mut clocks = Vec::new();
    let mut stack = vec![&root];
    while let Some(node) = stack.pop() {
        if let Some(children) = node.get("Children").and_then(|c| c.as_array()) {
            stack.extend(children);
        }
        let (Some(id), Some(kind), Some(text)) = (
            node.get("SensorId").and_then(|v| v.as_str()),
            node.get("Type").and_then(|v| v.as_str()),
            node.get("Text").and_then(|v| v.as_str()),
        ) else {
            continue;
        };
        if !(id.starts_with("/intelcpu/") || id.starts_with("/amdcpu/")) {
            continue;
        }
        let Some(value) = node.get("Value").and_then(|v| v.as_str()).and_then(number) else {
            continue;
        };
        match kind {
            // `pick_cpu_temp` only trusts labels that name a CPU chip.
            "Temperature" => temps.push((format!("coretemp {text}"), value)),
            "Load" if text == "CPU Total" => load = Some(value),
            "Clock" if text.contains("Core #") => clocks.push(value),
            _ => {}
        }
    }
    let readings: Vec<(&str, f32)> = temps.iter().map(|(label, temp)| (label.as_str(), *temp)).collect();
    let cpu = LhmCpu {
        temp_c: super::pick_cpu_temp(&readings),
        load_percent: load.map(|percent| percent.clamp(0.0, 100.0)),
        clock_ghz: (!clocks.is_empty()).then(|| clocks.iter().sum::<f32>() / clocks.len() as f32 / 1000.0),
    };
    (cpu != LhmCpu::default()).then_some(cpu)
}

/// The leading number of a `Value` such as `45.0 °C` or `45,0 °C` (LibreHardwareMonitor formats with the user's
/// culture).
#[cfg_attr(not(windows), allow(dead_code))]
fn number(value: &str) -> Option<f32> {
    let end = value
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ',' | '-')))
        .unwrap_or(value.len());
    let parsed: f32 = value[..end].replace(',', ".").parse().ok()?;
    parsed.is_finite().then_some(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sensor(id: &str, kind: &str, text: &str, value: &str) -> String {
        format!(r#"{{"Text":"{text}","SensorId":"{id}","Type":"{kind}","Value":"{value}","Children":[]}}"#)
    }

    fn tree(sensors: &[String]) -> String {
        format!(
            r#"{{"Text":"Sensor","Children":[{{"Text":"PC","Children":[{{"Text":"CPU","Children":[{{"Text":"All","Children":[{}]}}]}}]}}]}}"#,
            sensors.join(",")
        )
    }

    #[test]
    fn intel_tree_picks_package_total_and_mean_core_clock() {
        let json = tree(&[
            sensor("/intelcpu/0/temperature/0", "Temperature", "Core #1", "51.0 °C"),
            sensor("/intelcpu/0/temperature/9", "Temperature", "CPU Package", "45.0 °C"),
            sensor("/intelcpu/0/load/0", "Load", "CPU Total", "12.5 %"),
            sensor("/intelcpu/0/load/1", "Load", "CPU Core #1", "99.0 %"),
            sensor("/intelcpu/0/clock/1", "Clock", "Core #1", "4000.0 MHz"),
            sensor("/intelcpu/0/clock/2", "Clock", "Core #2", "5000.0 MHz"),
            sensor("/intelcpu/0/clock/0", "Clock", "Bus Speed", "100.0 MHz"),
        ]);
        let cpu = parse(&json).expect("cpu");
        assert_eq!(cpu.temp_c, Some(45.0));
        assert_eq!(cpu.load_percent, Some(12.5));
        assert_eq!(cpu.clock_ghz, Some(4.5));
    }

    #[test]
    fn amd_tree_with_comma_decimals_and_missing_sensors() {
        let json = tree(&[
            sensor("/amdcpu/0/temperature/2", "Temperature", "Core (Tctl/Tdie)", "61,5 °C"),
            sensor("/gpu-nvidia/0/temperature/0", "Temperature", "GPU Core", "70,0 °C"),
        ]);
        let cpu = parse(&json).expect("cpu");
        assert_eq!(cpu.temp_c, Some(61.5));
        assert_eq!(cpu.load_percent, None);
        assert_eq!(cpu.clock_ghz, None);
    }

    #[test]
    fn no_cpu_sensor_or_not_json_is_none() {
        assert_eq!(
            parse(&tree(&[sensor("/gpu-nvidia/0/load/0", "Load", "GPU Core", "5 %")])),
            None
        );
        assert_eq!(parse("<html>nope</html>"), None);
    }

    #[test]
    fn number_reads_the_leading_value() {
        assert_eq!(number("45.0 °C"), Some(45.0));
        assert_eq!(number("45,5 °C"), Some(45.5));
        assert_eq!(number("N/A"), None);
    }
}
