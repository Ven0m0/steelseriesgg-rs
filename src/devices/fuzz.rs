//! Device protocol fuzzing tools for reverse engineering.

use crate::devices::{DeviceManager, DeviceType};
use crate::{Error, Result};
use colored::Colorize;
use std::thread;
use std::time::Duration;
use tracing::info;

/// Fuzzing parameters.
pub struct FuzzParams {
    /// Start command byte (inclusive)
    pub start_cmd: u8,
    /// End command byte (inclusive)
    pub end_cmd: u8,
    /// Delay between commands in milliseconds
    pub delay_ms: u64,
    /// Payload pattern to use
    pub payload_pattern: PayloadPattern,
}

/// Command bytes the fuzzer never sends, because they change what a board stores or runs: profile erase `02`,
/// buffer write / profile chunk `03`, push `05`, APPLY / save `09`, mouse save `11`, threshold table `31`, save RAM
/// profile to a slot `32`, meta key `35`, key-mapping write `36`, live analog keys and on-board OLED image `38`, META
/// mask `3C`, volatile profile / release `41`, key-binding writes `4D` and `63`, driver mode `6C`, on-chip flash
/// writes `71`, `72` and `77`, region write `75`, file open `88`, deploy `89`, commit `B1`, load `B2`, file commit
/// `EB`. Any other unknown byte may still change something.
pub const NEVER_FUZZED: &[u8] = &[
    0x02, 0x03, 0x05, 0x09, 0x11, 0x31, 0x32, 0x35, 0x36, 0x38, 0x3C, 0x41, 0x4D, 0x63, 0x6C, 0x71, 0x72, 0x75, 0x77,
    0x88, 0x89, 0xB1, 0xB2, 0xEB,
];

/// The command bytes of `start..=end` the fuzzer sends: the range without [`NEVER_FUZZED`].
pub fn fuzz_plan(start: u8, end: u8) -> Vec<u8> {
    (start..=end).filter(|cmd| !NEVER_FUZZED.contains(cmd)).collect()
}

/// Payload patterns for fuzzing.
pub enum PayloadPattern {
    /// All zeros
    Zeros,
    /// All ones (0xFF)
    Ones,
    /// Alternating 0xAA / 0x55
    Alternating,
    /// Incrementing values
    Incrementing,
}

/// Run the protocol fuzzer on the first connected keyboard.
pub fn fuzz_keyboard_protocol(manager: &DeviceManager, params: FuzzParams) -> Result<()> {
    // Find keyboard
    let device_info = manager
        .first_device_of_type(DeviceType::Keyboard)
        .ok_or_else(|| Error::Other("No keyboard found for fuzzing".to_string()))?;

    println!(
        "{} {}",
        "WARNING: Fuzzing protocol can potentially brick your device or cause unexpected behavior."
            .red()
            .bold(),
        "Proceed with caution!".red()
    );
    println!("Target: {} (PID: 0x{:04x})", device_info.name, device_info.product_id);
    println!("Range: 0x{:02x} - 0x{:02x}", params.start_cmd, params.end_cmd);
    println!("Delay: {}ms", params.delay_ms);

    // Open device
    let mut keyboard = manager.open_keyboard(device_info)?;

    // We need to access the raw HID device to send arbitrary commands.
    // The Keyboard trait might abstracts this away, so we depend on the implementation
    // exposing a way to send raw data or we need to bypass the trait for fuzzing.
    // Since we are inside the crate, we can use the `send_raw` method from the Device trait.

    for cmd in (params.start_cmd..=params.end_cmd).filter(|cmd| NEVER_FUZZED.contains(cmd)) {
        println!("Skipping command 0x{cmd:02x}: it changes what the device stores or runs");
    }

    println!("Starting fuzzing sequence...");

    for cmd in fuzz_plan(params.start_cmd, params.end_cmd) {
        // Skip known safe/working commands to avoid interference, or maybe we want to test them too?
        // Let's just log what we are doing.
        info!("Fuzzing command: 0x{:02x}", cmd);
        print!("Testing command 0x{:02x}... ", cmd);

        // Construct packet
        let mut packet = vec![0x00, cmd]; // Report ID 0x00, then Command

        // Fill remaining 63 bytes (total 65)
        let payload_len = 63;
        match params.payload_pattern {
            PayloadPattern::Zeros => packet.resize(65, 0x00),
            PayloadPattern::Ones => packet.resize(65, 0xFF),
            PayloadPattern::Alternating => {
                for i in 0..payload_len {
                    packet.push(if i % 2 == 0 { 0xAA } else { 0x55 });
                }
            }
            PayloadPattern::Incrementing => {
                for i in 0..payload_len {
                    packet.push((i % 256) as u8);
                }
            }
        }

        // Send raw packet
        match keyboard.send_raw(&packet) {
            Ok(_) => print!("{}", "Sent".green()),
            Err(e) => print!("{} ({})", "Failed".red(), e),
        }

        // Try to read response (with short timeout implied by non-blocking or short blocking read)
        // The `receive_raw` usually blocks, so we might need to handle that.
        // For now, we rely on the diagnostics logging which taps into send/receive.
        // But `receive_raw` needs to be called to actually pull data.

        // We create a buffer and try to read.
        let mut buf = [0u8; 65];
        // We assume receive_raw has a timeout or is non-blocking enough.
        // If the implementation blocks forever, this fuzzer will hang.
        // Realistically, HID reads usually have a timeout set on the device handle.

        match keyboard.receive_raw(&mut buf) {
            Ok(n) => {
                if n > 0 {
                    print!(" -> {}", "Received Response".cyan());
                    // Diagnostics will log the content
                }
            }
            Err(_) => {
                // Timeout or no data is expected for many commands
            }
        }

        println!();
        thread::sleep(Duration::from_millis(params.delay_ms));
    }

    println!("Fuzzing complete.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_never_contains_a_listed_byte() {
        let plan = fuzz_plan(0x00, 0xFF);
        assert!(NEVER_FUZZED.iter().all(|cmd| !plan.contains(cmd)));
        assert_eq!(plan.len(), 256 - NEVER_FUZZED.len());
    }
}
