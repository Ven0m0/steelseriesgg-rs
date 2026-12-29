//! `ssgg stats`: print the readings the OLED monitor shows, once or until Ctrl-C.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use steelseries_gg::Result;
use steelseries_gg::stats::{StatsCollector, SystemSnapshot};

/// One reading as text: a line each for CPU, GPU and RAM; a value the machine does not report says so.
fn text_lines(snapshot: &SystemSnapshot) -> [String; 3] {
    let or_na = |value: Option<String>| value.unwrap_or_else(|| "N/A".to_string());
    let cpu = format!(
        "CPU  {:.0}%  {} GHz  {}",
        snapshot.cpu_percent,
        or_na(snapshot.cpu_ghz.map(|ghz| format!("{ghz:.2}"))),
        or_na(snapshot.cpu_temp_c.map(|temp| format!("{temp:.1} C")))
    );
    let gpu = snapshot.gpu.map_or_else(
        || "GPU  no source".to_string(),
        |gpu| {
            let vram = match (gpu.vram_used_bytes, gpu.vram_total_bytes) {
                (Some(used), Some(total)) => format!("{:.1}/{:.1} GiB", gib(used), gib(total)),
                (Some(used), None) => format!("{:.1} GiB used", gib(used)),
                _ => "N/A".to_string(),
            };
            format!(
                "GPU  {}  {}  {}  {vram}",
                or_na(gpu.load_percent.map(|load| format!("{load:.0}%"))),
                or_na(gpu.clock_mhz.map(|mhz| format!("{mhz} MHz"))),
                or_na(gpu.temp_c.map(|temp| format!("{temp:.1} C"))),
            )
        },
    );
    let ram = format!(
        "RAM  {:.0}%  {:.1}/{:.1} GiB",
        snapshot.ram_percent, snapshot.ram_used_gb, snapshot.ram_total_gb
    );
    [cpu, gpu, ram]
}

fn gib(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0 * 1024.0)
}

/// One NDJSON line: the snapshot's fields and the Unix time in seconds.
fn json_line(snapshot: &SystemSnapshot, timestamp: u64) -> Result<String> {
    let mut value = serde_json::to_value(snapshot)?;
    value["timestamp"] = timestamp.into();
    Ok(serde_json::to_string(&value)?)
}

pub(crate) async fn cmd_stats(json: bool, watch: bool, interval_secs: u64) -> Result<()> {
    let mut collector = StatsCollector::new()?;
    // CPU load is the change since the previous reading, so a first reading right away would say 0.
    tokio::time::sleep(Duration::from_secs(1)).await;
    let pause = Duration::from_secs(interval_secs.max(1));
    loop {
        let snapshot = collector.snapshot();
        if json {
            let timestamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_secs());
            println!("{}", json_line(&snapshot, timestamp)?);
        } else {
            for line in text_lines(&snapshot) {
                println!("{line}");
            }
        }
        if !watch {
            return Ok(());
        }
        tokio::select! {
            _ = tokio::signal::ctrl_c() => return Ok(()),
            () = tokio::time::sleep(pause) => {}
        }
        if !json {
            println!();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use steelseries_gg::stats::gpu::GpuSnapshot;

    fn sample() -> SystemSnapshot {
        SystemSnapshot {
            cpu_percent: 23.4,
            cpu_ghz: Some(4.25),
            cpu_temp_c: None,
            ram_percent: 41.0,
            ram_used_gb: 6.5,
            ram_total_gb: 15.6,
            gpu: None,
        }
    }

    #[test]
    fn text_has_one_line_per_source_and_says_what_is_missing() {
        let lines = text_lines(&sample());
        assert_eq!(lines[0], "CPU  23%  4.25 GHz  N/A");
        assert_eq!(lines[1], "GPU  no source");
        assert_eq!(lines[2], "RAM  41%  6.5/15.6 GiB");
        let with_gpu = SystemSnapshot {
            gpu: Some(GpuSnapshot {
                load_percent: Some(87.0),
                temp_c: Some(71.0),
                clock_mhz: None,
                vram_used_bytes: Some(2 * 1024 * 1024 * 1024),
                vram_total_bytes: None,
            }),
            ..sample()
        };
        assert_eq!(text_lines(&with_gpu)[1], "GPU  87%  N/A  71.0 C  2.0 GiB used");
    }

    #[test]
    fn json_is_one_line_with_the_snapshot_fields_and_a_timestamp() {
        let line = json_line(&sample(), 1_700_000_000).unwrap();
        assert!(!line.contains('\n'));
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["timestamp"], 1_700_000_000_u64);
        assert_eq!(value["cpu_ghz"], 4.25);
        assert_eq!(
            value["ram_total_gb"].as_f64().map(|gb| (gb * 10.0).round()),
            Some(156.0)
        );
        assert!(value["cpu_temp_c"].is_null());
        assert!(value["gpu"].is_null());
    }
}
