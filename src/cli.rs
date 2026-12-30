use clap::{Parser, Subcommand};

use std::path::PathBuf;

use steelseries_gg::config::OledPage;
use steelseries_gg::devices::KeyId;
use steelseries_gg::devices::hid_reports::RapidTapPair;
use steelseries_gg::devices::keyboards::key_action::MappingLayer;
use steelseries_gg::rgb::Color;
use steelseries_gg::{Error, Result};

#[cfg(feature = "audio")]
use steelseries_gg::audio::Channel;

/// SteelSeries GG for Linux - Control your SteelSeries devices
#[derive(Parser)]
#[command(name = "ssgg")]
#[command(author, version, about, long_about = None)]
pub(crate) struct Cli {
    /// Enable debug logging
    #[arg(short, long)]
    pub(crate) debug: bool,

    /// Enable HID communication debugging and diagnostics
    #[arg(long)]
    pub(crate) debug_hid: bool,

    #[command(subcommand)]
    pub(crate) command: Commands,
}

#[derive(Subcommand)]
pub(crate) enum Commands {
    /// List connected SteelSeries devices
    Devices,

    /// Control RGB lighting
    Rgb {
        #[command(subcommand)]
        action: RgbAction,
    },

    /// Control actuation points on compatible keyboards
    Actuation {
        #[command(subcommand)]
        action: ActuationAction,
    },

    /// Apex Pro TKL 2023 OLED (EXPERIMENTAL and untested on hardware)
    Oled {
        #[command(subcommand)]
        action: OledAction,
    },

    /// Apex Pro TKL 2023 live key mappings and macro data (36, B6, B7 confirmed on 0x1628, Windows; Linux untested)
    Keymap {
        #[command(subcommand)]
        action: KeymapAction,
    },

    /// Apex Pro TKL 2023 device info, meta key and region (info confirmed on 0x1628, Windows; meta key and region EXPERIMENTAL)
    Device {
        #[command(subcommand)]
        action: DeviceAction,
    },

    /// Control headsets (Arctis Nova 3/4/5/7, Nova Pro and Arctis 7+ families only, EXPERIMENTAL and untested on hardware)
    Headset {
        #[command(subcommand)]
        action: HeadsetAction,
    },

    /// Control mice: Modern family (Aerox, Prime Mini/Wireless, Rival 3 Gen 2, Rival 5) and Rival 600 (EXPERIMENTAL;
    /// partly confirmed on a wired Rival 3 Gen 2 and a Rival 600 `0x1724`, the only models tested on hardware)
    Mouse {
        #[command(subcommand)]
        action: MouseAction,
    },

    /// Remap keys on a SteelSeries keyboard (Linux, needs the `remap` feature; EXPERIMENTAL and never run on hardware)
    Remap {
        #[command(subcommand)]
        action: RemapAction,
    },

    /// Manage profiles
    Profile {
        #[command(subcommand)]
        action: ProfileAction,
    },

    /// Control audio mixer (Sonar replacement)
    #[cfg(feature = "audio")]
    Audio {
        #[command(subcommand)]
        action: AudioAction,
    },

    /// Control SteelSeries Sonar (direct API access)
    #[cfg(feature = "sonar")]
    Sonar {
        #[command(subcommand)]
        action: SonarAction,
    },

    /// Configure USB polling rate (requires sudo)
    Pollrate {
        #[command(subcommand)]
        action: PollrateAction,
    },

    /// Read a keyboard's on-board profile, decode a saved one, encode a decode report back to bytes,
    /// write a profile and deploy a slot (reverse-engineered protocol, hardware-confirmed on the Apex 7;
    /// decode and encode touch files only)
    Onboard {
        #[command(subcommand)]
        action: OnboardAction,
    },

    /// Start the GameSense server
    Server {
        /// Port to listen on
        #[arg(short, long, default_value = "27301")]
        port: u16,
    },

    /// Run validation tests on connected devices
    Validate {
        /// Enable performance benchmarks
        #[arg(short, long)]
        benchmark: bool,

        /// Test timeout in seconds
        #[arg(short, long, default_value = "30")]
        timeout: u64,

        /// Export validation report to file
        #[arg(short, long)]
        output: Option<String>,

        /// JSON output format
        #[arg(long)]
        json: bool,
    },

    /// Monitor and control RGB performance optimizations
    Performance {
        #[command(subcommand)]
        action: PerformanceAction,
    },

    /// Generate a comprehensive bug report with diagnostic information
    BugReport {
        /// Output file path
        #[arg(short, long, default_value = "ssgg_bug_report.json")]
        output: String,

        /// Include HID communication logs (if available)
        #[arg(long)]
        include_hid_logs: bool,

        /// Include performance metrics snapshot (not available yet: needs the daemon, currently omitted with a warning)
        #[arg(long)]
        include_performance: bool,
    },

    /// Show real-time device connection status
    Status {
        /// Filter by device type (keyboard, headset, or all)
        #[arg(short, long, default_value = "all")]
        device: String,

        /// Refresh interval in milliseconds
        #[arg(short, long, default_value = "1000")]
        refresh: u64,
    },

    /// Print CPU, GPU and memory readings, the ones the OLED monitor shows [EXPERIMENTAL]
    Stats {
        /// One JSON object per line (NDJSON) instead of text
        #[arg(long)]
        json: bool,

        /// Keep printing until Ctrl-C
        #[arg(short, long)]
        watch: bool,

        /// Seconds between two readings with --watch
        #[arg(short, long, default_value_t = 2)]
        interval: u64,
    },

    /// View HID communication logs with filtering
    HidLogs {
        /// Enable file logging
        #[arg(short, long)]
        file: bool,

        /// Filter by device type (keyboard, headset, or all)
        #[arg(short, long)]
        device: Option<String>,
    },

    /// Run as a daemon (device control + GameSense server)
    Daemon,

    /// Run automated device tests to verify responsiveness
    TestDevice {
        /// Device name or path to test
        device: String,

        /// Enable performance benchmarks
        #[arg(short, long)]
        benchmark: bool,

        /// Show detailed output including passing tests
        #[arg(short, long)]
        verbose: bool,
    },

    /// Verify RGB performance metrics over time
    VerifyPerformance {
        /// Duration to monitor in seconds
        #[arg(short, long, default_value = "30")]
        duration: u64,

        /// Effect to test (breathing, spectrum, wave, etc.)
        #[arg(short, long, default_value = "breathing")]
        effect: String,

        /// Export metrics to JSON file
        #[arg(short, long)]
        output: Option<String>,
    },

    /// Protocol Fuzzer (Developer Tool)
    #[command(hide = true)]
    Fuzz {
        /// Start command byte
        #[arg(short, long, default_value = "0x00", value_parser = parse_hex_u8)]
        start: u8,

        /// End command byte
        #[arg(short, long, default_value = "0xFF", value_parser = parse_hex_u8)]
        end: u8,

        /// Delay between commands in ms
        #[arg(short, long, default_value = "100")]
        delay: u64,

        /// Authorise sending unknown commands. Without it nothing is sent
        #[arg(long)]
        yes: bool,
    },
}

/// Read the on-board profile of a keyboard that supports this feature.
///
/// `decode` and `encode` work on files only and never touch a device. `read` talks to a keyboard: the
/// protocol is reverse-engineered, and the read changes nothing on the keyboard. `write` and `load` change
/// what the keyboard stores. All of them are hardware-confirmed on an Apex 7 (`0x1612`).
#[derive(Subcommand)]
pub(crate) enum OnboardAction {
    /// Read one profile from a keyboard that answers the on-board profile protocol. Read-only: it writes
    /// no profile.
    Read(OnboardReadArgs),

    /// Decode a profile image saved by an earlier read (no device, no hardware).
    Decode(OnboardDecodeArgs),

    /// Encode a profile JSON back into profile bytes (no device, no hardware). Nothing is sent to a
    /// keyboard;
    Encode(OnboardEncodeArgs),

    /// Write a profile into a keyboard's on-board slot. **This changes the keyboard**: it rewrites the
    /// slot's profile file and then makes the keyboard run that slot. The frames are hardware-confirmed on
    /// an Apex 7; `--yes` is what authorises sending them.
    Write(OnboardWriteArgs),

    /// Make a keyboard run one of its on-board profile slots: GG's profile deploy frame (0x89). **This
    /// changes what the keyboard is running right now.** Hardware-confirmed on an Apex 7.
    Load(OnboardLoadArgs),

    /// Read one profile slot of the wired Apex Pro TKL 2023 (0x1628) with the chunked read from GG's device
    /// spec. Read-only; nothing is written to the keyboard. Confirmed on hardware (firmware 1.19.7, 2026-11-10).
    Gen3Read(OnboardGen3ReadArgs),

    /// Decode a Gen3 profile blob read by `gen3-read` (no device, no hardware): a summary, or the full JSON.
    Gen3Decode(OnboardGen3DecodeArgs),

    /// Encode a Gen3 profile JSON back into a sealed 12,500-byte blob (no device, no hardware).
    Gen3Encode(OnboardGen3EncodeArgs),

    /// [EXPERIMENTAL] Write one on-board profile slot of the wired Apex Pro TKL 2023 (0x1628), GG's erase, 25
    /// chunks and commit chain. **This replaces the slot's stored profile.** It first reads all five slots and
    /// saves them, refuses unless the read blob of the target slot re-encodes byte for byte, and needs `--yes`.
    /// Not yet replayed from `ssgg` on hardware. GG's capture only wrote slots 0 and 3; slot 4 (`02 01 84`,
    /// `B1 04`) is extrapolated from the spec.
    Gen3Write(OnboardGen3WriteArgs),

    /// [EXPERIMENTAL] Make the board run one of its on-board profile slots (0x1628): GG's `B2 <slot>`, `34 00`.
    /// **Changes what the keyboard runs now.** Not yet replayed from `ssgg` on hardware.
    Gen3Activate(OnboardGen3ActivateArgs),

    /// [EXPERIMENTAL] Write saved slot blobs (`slot<N>.bin` from a backup directory) back to the keyboard, under
    /// the same guards as `gen3-write`. Not yet replayed from `ssgg` on hardware; slot 4 is extrapolated from the spec (GG wrote only slots 0 and 3).
    Gen3Restore(OnboardGen3RestoreArgs),

    /// [EXPERIMENTAL] Edit one on-board profile slot of the Apex Pro (2024) (0x1640, firmware 4.16.8): base key
    /// bindings, META bindings, first and second actuation points, Rapid Trigger. Reads the slot twice, saves it,
    /// prints the plan; with `--yes` it rewrites the slot and reads it back. **Replaces the slot's stored profile.**
    /// Base remap, first actuation point and Rapid Trigger were confirmed in OpenGG on that board, not yet replayed
    /// from `ssgg`; META bindings and the second actuation point come from captures only.
    SlotEdit(OnboardSlotEditArgs),

    /// [EXPERIMENTAL] Write a slot backup saved by `slot-edit` back to the Apex Pro (2024) (0x1640), under the same
    /// guards. **Replaces the slot's stored profile.** Not yet replayed from `ssgg` on hardware.
    SlotRestore(OnboardSlotRestoreArgs),

    /// [EXPERIMENTAL] Check a `slot-edit` journal against the Apex Pro (2024) (0x1640): reads the journal's slot
    /// twice and, when it equals the written image, marks the journal verified. Writes nothing to the keyboard.
    /// OpenGG reports its identity and RShift->PrtSc canaries verified and deployed on that board; not replayed from
    /// `ssgg`.
    SlotVerify(OnboardSlotVerifyArgs),

    /// [EXPERIMENTAL] Make the Apex Pro (2024) (0x1640) run a slot a `slot-edit` journal vouches for: the written slot
    /// once it is verified and unchanged, or the running slot when it still equals what the journal saved.
    /// **Changes what the keyboard runs now.** Not replayed from `ssgg` on hardware.
    SlotLoad(OnboardSlotLoadArgs),
}

/// An on-board profile slot edit (Apex Pro (2024)).
#[derive(clap::Args)]
pub(crate) struct OnboardSlotEditArgs {
    /// GG config to edit, 1-5. It must not be the config the keyboard runs
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=5))]
    pub(crate) slot: u8,

    /// GG config the keyboard runs now, 1-5. ssgg cannot read it from the keyboard: a wrong value defeats the
    /// guard that keeps the running slot untouched
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=5))]
    pub(crate) active: u8,

    /// Base layer: KEY sends the normal key TO, e.g. CAPSLOCK=ESCAPE or 0xE5=0x46 (repeatable)
    #[arg(long, value_name = "KEY=TO")]
    pub(crate) remap: Vec<String>,

    /// META layer: what KEY does while META is held: a normal key, consumer:<hex> (b5 b6 cd e2 e9 ea) or off
    /// (repeatable)
    #[arg(long, value_name = "KEY=TO")]
    pub(crate) meta: Vec<String>,

    /// First actuation point in mm, 0.1-4.0 in steps of 0.1, e.g. A=1.2 (repeatable; LWin is refused)
    #[arg(long, value_name = "KEY=MM")]
    pub(crate) actuation: Vec<String>,

    /// Second actuation point in mm, or off (repeatable)
    #[arg(long, value_name = "KEY=MM|off")]
    pub(crate) second: Vec<String>,

    /// Rapid Trigger on or off (repeatable)
    #[arg(long, value_name = "KEY=on|off")]
    pub(crate) rapid_trigger: Vec<String>,

    /// Authorise the write. Without it the plan is printed and nothing is written
    #[arg(long)]
    pub(crate) yes: bool,

    /// After a verified write, make the keyboard run the edited slot (`89`)
    #[arg(long)]
    pub(crate) activate: bool,

    /// Read, back up and print the plan; write nothing
    #[arg(long)]
    pub(crate) dry_run: bool,

    /// A first test write: rewrite the slot exactly as read, no change. Takes no change flag
    #[arg(long, conflicts_with_all = ["remap", "meta", "actuation", "second", "rapid_trigger"])]
    pub(crate) identity: bool,
}

/// Check a slot-edit journal (Apex Pro (2024)).
#[derive(clap::Args)]
pub(crate) struct OnboardSlotVerifyArgs {
    /// The journal directory `slot-edit` printed (`slot-journal/<stamp>-slot<N>` in the data directory)
    #[arg(long, value_name = "DIR")]
    pub(crate) journal: PathBuf,
}

/// Run a slot a slot-edit journal vouches for (Apex Pro (2024)).
#[derive(clap::Args)]
pub(crate) struct OnboardSlotLoadArgs {
    /// The journal directory `slot-edit` printed
    #[arg(long, value_name = "DIR")]
    pub(crate) journal: PathBuf,

    /// GG config to run, 1-5: the journal's written config or its running config
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=5))]
    pub(crate) slot: u8,

    /// Authorise the load. Without it nothing is sent
    #[arg(long)]
    pub(crate) yes: bool,
}

/// Write a slot backup back (Apex Pro (2024)).
#[derive(clap::Args)]
pub(crate) struct OnboardSlotRestoreArgs {
    /// GG config to restore, 1-5. It must not be the config the keyboard runs
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=5))]
    pub(crate) slot: u8,

    /// GG config the keyboard runs now, 1-5 (not detected: see `slot-edit --active`)
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=5))]
    pub(crate) active: u8,

    /// The 40,960-byte slot backup `slot-edit` saved
    #[arg(long, value_name = "FILE")]
    pub(crate) from: PathBuf,

    /// Authorise the write. Without it nothing is sent
    #[arg(long)]
    pub(crate) yes: bool,
}

/// Decode a Gen3 profile blob.
#[derive(clap::Args)]
pub(crate) struct OnboardGen3DecodeArgs {
    /// Profile blob (12,500 bytes) from `gen3-read --bin` or a backup directory
    #[arg(value_name = "BLOB")]
    pub(crate) blob: PathBuf,

    /// Print the full JSON decode report instead of a summary
    #[arg(long)]
    pub(crate) json: bool,

    /// Decode a blob whose checksum does not match (forensics); the mismatch is reported
    #[arg(long)]
    pub(crate) ignore_crc: bool,
}

/// Encode a Gen3 profile JSON.
#[derive(clap::Args)]
pub(crate) struct OnboardGen3EncodeArgs {
    /// JSON decode report (from `gen3-decode --json`, possibly edited)
    #[arg(value_name = "JSON")]
    pub(crate) json: PathBuf,

    /// Where to write the sealed 12,500-byte blob
    #[arg(long, value_name = "FILE")]
    pub(crate) out: PathBuf,

    /// Overwrite --out when it already exists (it may never be the input file)
    #[arg(long)]
    pub(crate) force: bool,
}

/// A gated Gen3 profile write.
#[derive(clap::Args)]
pub(crate) struct OnboardGen3WriteArgs {
    /// Profile slot to replace, 0-4
    #[arg(short, long, value_parser = clap::value_parser!(u8).range(0..=4))]
    pub(crate) slot: u8,

    /// What to write: a 12,500-byte blob (it must decode with a matching checksum) or a JSON decode report
    #[arg(long, value_name = "BLOB_OR_JSON")]
    pub(crate) from: PathBuf,

    /// Authorise the write. Without it nothing is sent.
    #[arg(long)]
    pub(crate) yes: bool,

    /// Print the plan (frame counts, first chunk header, backup directory) and open no keyboard
    #[arg(long)]
    pub(crate) dry_run: bool,

    /// Also make the board run the slot afterwards (`B2`, `34 00`)
    #[arg(long)]
    pub(crate) activate: bool,

    /// Refuse to write unless the only difference from the slot's current content is its name (and the checksum)
    #[arg(long)]
    pub(crate) name_only: bool,

    /// With --dry-run: a blob of the slot's current content to print the field-level diff against
    /// (a live run always diffs against the slot it just read)
    #[arg(long, value_name = "BLOB")]
    pub(crate) compare: Option<PathBuf>,

    /// Where the pre-write backup of all five slots goes: a new or empty directory (default: the ssgg config
    /// directory, `gen3-backups/<slot>-<unix seconds>/`)
    #[arg(long, value_name = "DIR")]
    pub(crate) backup_dir: Option<PathBuf>,
}

/// Activate a Gen3 profile slot.
#[derive(clap::Args)]
pub(crate) struct OnboardGen3ActivateArgs {
    /// Profile slot to run, 0-4
    #[arg(short, long, value_parser = clap::value_parser!(u8).range(0..=4))]
    pub(crate) slot: u8,

    /// Authorise the change. Without it nothing is sent.
    #[arg(long)]
    pub(crate) yes: bool,
}

/// Write saved Gen3 slot blobs back.
#[derive(clap::Args)]
pub(crate) struct OnboardGen3RestoreArgs {
    /// Backup directory holding `slot<N>.bin` files
    #[arg(long, value_name = "DIR")]
    pub(crate) from: PathBuf,

    /// Restore only this slot, 0-4 (default: every `slot<N>.bin` in the directory)
    #[arg(short, long, value_parser = clap::value_parser!(u8).range(0..=4))]
    pub(crate) slot: Option<u8>,

    /// Authorise the write. Without it nothing is sent.
    #[arg(long)]
    pub(crate) yes: bool,

    /// Print the plan for every slot and open no keyboard
    #[arg(long)]
    pub(crate) dry_run: bool,

    /// Where the pre-restore backup of the readable slots goes: a new or empty directory (default: the ssgg
    /// config directory)
    #[arg(long, value_name = "DIR")]
    pub(crate) backup_dir: Option<PathBuf>,
}

/// A read-only Gen3 on-board profile read.
#[derive(clap::Args)]
pub(crate) struct OnboardGen3ReadArgs {
    /// Profile slot, 0-4 (slot 0 read back as GG's first config, 2026-11-10)
    #[arg(short, long, default_value = "0")]
    pub(crate) slot: u8,

    /// Where to write the 12,500-byte profile blob
    #[arg(long, value_name = "FILE")]
    pub(crate) bin: Option<PathBuf>,

    /// Print the request frames instead of opening a keyboard
    #[arg(long)]
    pub(crate) dry_run: bool,
}

impl OnboardAction {
    /// Whether this subcommand runs on a keyboard, and so has to enumerate hardware **before** it is
    /// dispatched. File-only commands (`decode`, `encode`) and a write asked for its plan alone
    /// (`--dry-run`) answer false and get no device manager at all. A real write answers true: it sends
    /// frames, so it runs on a keyboard's own handle like a read and a deploy do.
    pub(crate) const fn needs_keyboard(&self) -> bool {
        match self {
            Self::Read(_) | Self::Load(_) => true,
            Self::Write(args) => !args.dry_run,
            Self::Gen3Read(args) => !args.dry_run,
            Self::Gen3Write(args) => !args.dry_run,
            Self::Gen3Restore(args) => !args.dry_run,
            Self::Gen3Activate(_)
            | Self::SlotEdit(_)
            | Self::SlotRestore(_)
            | Self::SlotVerify(_)
            | Self::SlotLoad(_) => true,
            Self::Decode(_) | Self::Encode(_) | Self::Gen3Decode(_) | Self::Gen3Encode(_) => false,
        }
    }
}

/// One on-board profile read. The flags pick the keyboard, the config number and what to do with the
/// result; nothing on the wire is a flag.
#[derive(clap::Args)]
pub(crate) struct OnboardReadArgs {
    /// GG's config number (`Config 1` is `1`). How many configs the keyboard has, and which slot is behind
    /// the number, is what the keyboard's family answers - an out-of-range number is refused there, in the
    /// family's own wording.
    #[arg(short, long, default_value = "1", value_parser = clap::value_parser!(u8))]
    pub(crate) profile: u8,

    /// Product ID of the keyboard to read, as hex. Optional **only** when exactly one connected
    /// keyboard answers the on-board profile protocol - a mouse or a headset is not a candidate, and several
    /// collections of one keyboard count as one. Every SteelSeries device answers the same vendor ID, so the
    /// product ID identifies the device. The read runs on that keyboard's own handle.
    #[arg(short, long, value_name = "PID", value_parser = parse_product_id)]
    pub(crate) device: Option<u16>,

    /// Where to write the decoded profile as JSON - the same report `onboard decode` writes for this
    /// image, and the format `tools/profile-gui` opens. Default: the profile name the read returns,
    /// sanitized (`Config 1` -> `config_1.json`), in the current directory
    #[arg(short, long, value_name = "FILE")]
    pub(crate) out: Option<PathBuf>,

    /// Also write the assembled profile image, as bytes. No default: bytes are only wanted with a path
    #[arg(long, value_name = "FILE")]
    pub(crate) bin: Option<PathBuf>,

    /// Also write the read record as JSON: the per-pull chunk headers, framing stats, image hash and the
    /// first bytes of the image. Capture diagnostics, not the profile. No default
    #[arg(long, value_name = "FILE")]
    pub(crate) report: Option<PathBuf>,

    /// Hex-dump the whole profile image to stdout
    #[arg(long)]
    pub(crate) hex: bool,

    /// Read twice and compare the profile bytes
    #[arg(long)]
    pub(crate) verify: bool,
}

/// clap parser for `onboard read --device`: the product ID in the hex form every reference writes it in.
fn parse_product_id(text: &str) -> std::result::Result<u16, String> {
    let text = text.trim();
    let digits = text.strip_prefix("0x").or(text.strip_prefix("0X")).unwrap_or(text);
    u16::from_str_radix(digits, 16).map_err(|_| {
        format!(
            "{text} is not a product ID: write it as the hex number a device reports as its `idProduct` (`1612`, `0x1612`), the form ssgg's on-board notes use"
        )
    })
}

#[derive(clap::Args)]
pub(crate) struct OnboardDecodeArgs {
    /// Profile image file (assembled by `ssgg onboard read --bin`)
    pub(crate) file: PathBuf,

    /// Where to write the JSON decode report. Default: the profile name in the image, sanitized
    /// (`Config 1` -> `config_1.json`), in the current directory
    #[arg(short, long, value_name = "FILE")]
    pub(crate) out: Option<PathBuf>,

    /// Hex-dump profile bytes
    #[arg(long)]
    pub(crate) hex: bool,

    /// First byte of the hex dump
    #[arg(long, default_value = "0")]
    pub(crate) hex_from: usize,

    /// Number of bytes in the hex dump
    #[arg(long, default_value = "64")]
    pub(crate) hex_len: usize,
}

/// One profile JSON written back as payload bytes. The JSON is the input, the geometry is the
/// decoder's layout table, and the checksum is computed here: the report's stored word is ignored.
#[derive(clap::Args)]
pub(crate) struct OnboardEncodeArgs {
    /// Profile JSON, as written by `ssgg onboard decode`
    pub(crate) file: PathBuf,

    /// Where to write the profile bytes. Default: the input file name with a `.bin` extension
    #[arg(short, long, value_name = "FILE")]
    pub(crate) out: Option<PathBuf>,

    /// Compare the encoded bytes with a profile image (e.g. the `--bin` of the read this JSON came
    /// from) and report where they differ, or that they are identical
    #[arg(long, value_name = "FILE")]
    pub(crate) check: Option<PathBuf>,

    /// Hex-dump the encoded bytes
    #[arg(long)]
    pub(crate) hex: bool,

    /// First byte of the hex dump
    #[arg(long, default_value = "0")]
    pub(crate) hex_from: usize,

    /// Number of bytes in the hex dump
    #[arg(long, default_value = "64")]
    pub(crate) hex_len: usize,
}

/// One on-board profile write. The payload source is a profile JSON (encoded here, checksum computed
/// here) or, with `--bin`, the payload bytes an earlier `ssgg onboard read --bin` wrote. The geometry is the
/// keyboard family's (see
/// [`OnboardProfileCodec::write_plan`](crate::devices::keyboards::onboard::OnboardProfileCodec::write_plan))
/// and the frames are the write capture's. Without `--dry-run` the frames are sent.
#[derive(clap::Args)]
pub(crate) struct OnboardWriteArgs {
    /// Profile JSON as written by `ssgg onboard decode` (or `onboard read --out`): encoded to payload bytes
    /// here. Required unless `--bin` names the payload bytes to write
    #[arg(required_unless_present = "bin")]
    pub(crate) file: Option<PathBuf>,

    /// Write these payload bytes as they are, with no encode step: the `--bin` image of an earlier
    /// `ssgg onboard read`, or bytes `onboard encode` wrote
    #[arg(long, value_name = "FILE", conflicts_with = "file")]
    pub(crate) bin: Option<PathBuf>,

    /// GG's config number to write (`Config 1` is `1`). There is no default: a write names the slot it
    /// rewrites. The keyboard's family maps the number to a slot and refuses a number it does not have.
    #[arg(short, long, value_parser = clap::value_parser!(u8))]
    pub(crate) profile: u8,

    /// Product ID of the keyboard to write, as hex. Optional only when exactly one connected keyboard
    /// answers the on-board profile protocol. The write runs on that keyboard's own handle
    #[arg(short, long, value_name = "PID", value_parser = parse_product_id)]
    pub(crate) device: Option<u16>,

    /// Print the frames a write would send, in wire order, and stop. No keyboard is opened and nothing is
    /// sent
    #[arg(long)]
    pub(crate) dry_run: bool,

    /// Confirm the write. Without it (and without `--dry-run`) nothing is sent: a write rewrites the slot's
    /// stored profile and makes the keyboard run it
    #[arg(long)]
    pub(crate) yes: bool,
}

/// One on-board profile deploy: make the keyboard run the slot GG's config number names.
#[derive(clap::Args)]
pub(crate) struct OnboardLoadArgs {
    /// GG's config number to run (`Config 1` is `1`). There is no default: a deploy names the slot it runs.
    #[arg(short, long, value_parser = clap::value_parser!(u8))]
    pub(crate) profile: u8,

    /// Product ID of the keyboard, as hex. Optional only when exactly one connected keyboard answers
    /// the on-board profile protocol
    #[arg(short, long, value_name = "PID", value_parser = parse_product_id)]
    pub(crate) device: Option<u16>,
}

#[derive(Subcommand)]
pub(crate) enum RgbAction {
    /// Set a static color
    Color {
        /// Color as hex (e.g., FF0000) or name (red, green, blue, etc.)
        color: String,
    },

    /// Set per-zone colors (space-separated hex or color names, one per zone)
    Zones {
        /// Colors for zones 1..N (e.g., ff0000 00ff00 0000ff ffff00 ff00ff)
        #[arg(required = true)]
        colors: Vec<String>,
    },

    /// Set brightness (0-100)
    Brightness {
        /// Brightness level
        level: u8,
    },

    /// Set a lighting effect. On a direct-mode keyboard (Apex Pro TKL 2023 and the other Apex Pro direct models)
    /// it renders the effect per key in the foreground, 25 frames a second, until Ctrl-C (EXPERIMENTAL); on
    /// other keyboards it is saved for the daemon to animate
    Effect {
        /// Effect name: static, breathing, spectrum, wave, off
        name: String,

        /// Effect speed (0.1 - 5.0)
        #[arg(short, long, default_value = "1.0")]
        speed: f32,
    },

    /// Turn off all LEDs
    Off,

    /// Per-key RGB control (requires supported keyboard with key mapping)
    Perkey {
        #[command(subcommand)]
        action: PerKeyAction,
    },

    /// Apex Pro TKL 2023 (0x1628): leave direct-mode lighting so the board shows its stored profile again
    /// (`00 41` from GG's device spec; confirmed on hardware 2026-11-10)
    Release,
}

/// Apex Pro TKL 2023 (0x1628) 128x40 OLED, from GG's device spec; direct write, on-board image and reset confirmed
/// on hardware 2026-11-10 (firmware 1.19.7). Images are row-major, 16 bytes per row, MSB = leftmost pixel.
#[derive(Subcommand)]
pub(crate) enum OledAction {
    /// Show a 128x40 image: a binary PBM (P4) file or a raw 640-byte frame
    Show {
        file: PathBuf,
        /// Send the image as the on-board OLED image (`38 83`, the frame GG uses; the board keeps it) instead of
        /// the direct write (`1F 81`)
        #[arg(long)]
        onboard: bool,
        /// Print the report instead of sending it; no keyboard is opened
        #[arg(long)]
        dry_run: bool,
    },

    /// Send a frame whose first 16 bytes are 0xFF and the rest 0: a one-pixel line across the top
    TestPattern {
        /// Print the report instead of sending it; no keyboard is opened
        #[arg(long)]
        dry_run: bool,
    },

    /// Hand the OLED back to the keyboard firmware
    Reset {
        #[arg(long)]
        dry_run: bool,
    },

    /// `[EXPERIMENTAL]` Play the picture or animation the editor's OLED page saved (`oled-animation.bin`): an
    /// animation at 100 ms per frame in a loop until Ctrl-C, then the OLED goes back to the firmware. Untested on
    /// hardware
    Play {
        /// Raw row-major frames back to back, 640 bytes each, 1 to 600 (default: the file in the data directory)
        #[arg(long)]
        file: Option<PathBuf>,
        /// Print the first frame as ASCII art and the frame count; no keyboard is opened
        #[arg(long)]
        dry_run: bool,
    },

    /// `[EXPERIMENTAL]` Show CPU, GPU, memory and temperature pages on the OLED until Ctrl-C, then hand the OLED
    /// back. Untested on hardware: the OLED write is confirmed on the Apex Pro TKL 2023 (0x1628) only; a missing
    /// reading shows as N/A (on Windows the CPU temperature needs the LibreHardwareMonitor app)
    Monitor {
        /// Seconds between frames
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u64).range(1..))]
        interval: u64,
        /// Page to show: auto (each in turn), cpu, gpu, ram or temp
        #[arg(long, default_value = "auto", value_parser = parse_oled_page)]
        page: OledPage,
        /// Seconds each page stays with `--page auto`
        #[arg(long = "switch", default_value_t = 5, value_parser = clap::value_parser!(u64).range(1..))]
        switch_secs: u64,
        /// Print the rendered page (every page with `--page auto`) as ASCII art and the readings; no keyboard is opened
        #[arg(long)]
        dry_run: bool,
    },
}

fn parse_oled_page(text: &str) -> std::result::Result<OledPage, String> {
    OledPage::parse(text).ok_or_else(|| format!("unknown page '{text}': use auto, cpu, gpu, ram or temp"))
}

fn parse_layer(text: &str) -> std::result::Result<MappingLayer, String> {
    match text {
        "base" => Ok(MappingLayer::Base),
        "meta" => Ok(MappingLayer::Meta),
        "second" => Ok(MappingLayer::Second),
        other => Err(format!("{other}: layer must be base, meta or second")),
    }
}

/// Apex Pro TKL 2023 (0x1628) live key bindings (`36`, `B6`, `B7`), from GG's device spec. GG did not send these
/// for a binding change in the 2026-11-10 capture (it rewrites the on-board profile). Confirmed from ssgg on
/// 0x1628 (Windows, 2026-11-11; Linux untested). Whether a live mapping write survives a power cycle is unknown,
/// so `set` and `reset` need `--yes`.
#[derive(Subcommand)]
pub(crate) enum KeymapAction {
    /// Print one layer's bindings, one line per key
    Read {
        /// base, meta (behind the SteelSeries key) or second (second actuation point of the analog keys)
        #[arg(long, default_value = "base", value_parser = parse_layer)]
        layer: MappingLayer,
    },

    /// Change bindings: reads the layer, merges the changes, writes the layer back and reads it again to compare
    /// (nothing is sent when the first read fails). Needs --yes: whether the write survives a power cycle is unknown
    Set {
        /// KEY=ACTION, e.g. CAPSLOCK=key:ESC or 0x39=key:0x29. KEY is a key name or 0x<hid usage>. ACTION is
        /// key:<name|0xUSAGE>, unbound, mouse:<1-8>, wheel:up|down, pan:left|right, consumer:<hex>, meta, cpi,
        /// consumer:<hex>, meta, cpi or raw:<function>:<kc0>,<kc1>,<kc2>,<kc3> (hex). macro:<index> and
        /// external:<hex> are refused: ssgg does not send the macro data GG sends after a mapping write
        #[arg(required = true, value_name = "KEY=ACTION")]
        keys: Vec<String>,
        /// base, meta or second. WARNING for meta: the meta-layer gap is not handled (GG follows a meta write with
        /// a `3C` bitmask of the meta-mapped keys, which ssgg does not send), so meta bindings may not take effect
        #[arg(long, default_value = "base", value_parser = parse_layer)]
        layer: MappingLayer,
        /// Confirm the write: whether a live mapping write survives a power cycle is unknown
        #[arg(long)]
        yes: bool,
        /// Print the frames instead of sending them; no keyboard is opened
        #[arg(long)]
        dry_run: bool,
    },

    /// Write a layer's reset state: base keys bound to `key:<own usage>` (as in the owner's slot-0 profile), meta
    /// and second layers unbound. The board itself stores "unbound" as function 0x51 with zero codes on some
    /// layers, so the number of entries that would change is printed first (a failed read sends nothing). Needs
    /// --yes: whether the write survives a power cycle is unknown
    Reset {
        #[arg(long, default_value = "base", value_parser = parse_layer)]
        layer: MappingLayer,
        /// Confirm the write: whether a live mapping write survives a power cycle is unknown
        #[arg(long)]
        yes: bool,
        /// Print the frames instead of sending them; no keyboard is opened
        #[arg(long)]
        dry_run: bool,
    },

    /// Read the 9600 bytes of on-board macro data into a file (read only)
    Macros {
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
    },
}

/// Apex Pro TKL 2023 (0x1628) device queries and settings, from GG's device spec. GG sends `F2`, `F5` and `90 00`
/// at startup, so the queries are known to be answered; `35` and `75` are untested.
#[derive(Subcommand)]
pub(crate) enum DeviceAction {
    /// Print firmware version, physical layout and region
    Info,

    /// Assign the SteelSeries (meta) key to a key (`00 35 <hid>`; GG uses 0xF0)
    MetaKey {
        /// A key name or 0x<hid usage>
        key: String,
        /// Print the frame instead of sending it; no keyboard is opened
        #[arg(long)]
        dry_run: bool,
    },

    /// Write the region id to the keyboard (`00 75 <id>`). **Persistent**: it writes flash; nothing is written
    /// when the keyboard already reports that id. Ids the spec names:
    /// 1 us, 3 uk, 4 germany, 6 france, 10 nordic, 13 japan, 20 turkish
    Region {
        id: u8,
        /// Confirm the flash write
        #[arg(long)]
        yes: bool,
        /// Print the frame instead of sending it; no keyboard is opened
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Subcommand)]
pub(crate) enum HeadsetAction {
    /// Show battery, connection, charging and ChatMix
    Status,

    /// Set sidetone (0-100, mapped onto the headset's steps: 4 on most models, 11 on the Nova 5 family)
    Sidetone {
        /// Sidetone level
        level: u8,

        /// Save to config; the daemon re-applies it whenever the headset powers on
        #[arg(long)]
        persistent: bool,
    },

    /// Set the inactivity auto-off timeout (0 = disabled)
    AutoOff {
        /// Timeout in minutes
        minutes: u8,

        /// Save to config; the daemon re-applies it whenever the headset powers on
        #[arg(long)]
        persistent: bool,
    },

    /// Set microphone volume (0-100, mapped onto the headset's steps: 8 on the Nova 7, 7 on the Arctis 7+, 10 on
    /// the Nova Pro, 16 on the Nova 5 family)
    MicVolume {
        /// Microphone volume
        level: u8,

        /// Save to config; the daemon re-applies it whenever the headset powers on
        #[arg(long)]
        persistent: bool,
    },
}

#[derive(Subcommand)]
pub(crate) enum MouseAction {
    /// Show the battery level of a wireless model
    Status,

    /// Set the DPI, or up to 5 DPI stages for the mouse's DPI button (EXPERIMENTAL except on a wired Rival 3 Gen 2 and
    /// on a Rival 600 `0x1724`, where one value sets DPI preset 1 without --preset; range and step depend on the model,
    /// e.g. 100 to 18000 in steps of 100; several stages: Rival 3 Gen 2 only, tested with 2 stages, the first active,
    /// and 4, the second active). Needs --yes on a mouse that may store a DPI change with no save command: a wired
    /// Rival 3 Gen 2 keeps it after unplugging, in place of the stages it had, which cannot be read back first. A Rival
    /// 600 `0x1724` needs no --yes: it did not keep 6400, 400 or 3200 after a replug without `ssgg mouse save`
    Dpi {
        /// DPI value, or one value per stage (at most 5). One value is sent as a single stage, which replaces any
        /// stages set before (seen on a wired Rival 3 Gen 2); on a Rival 600 it sets DPI preset 1 without --preset
        #[arg(value_name = "DPI", required = true, num_args = 1..=5)]
        values: Vec<u16>,

        /// Stage the mouse starts on, 1-based
        #[arg(long, value_name = "N", default_value_t = 1)]
        active: u8,

        /// Set only this DPI preset, 1-based, on a mouse whose DPI button switches between presets (Rival 600: 1 or
        /// 2, both tested on a Rival 600 `0x1724`). Without it, one value sets preset 1 there
        #[arg(long, value_name = "N", conflicts_with = "active")]
        preset: Option<u8>,

        /// Confirm the change on a mouse that may store it with no save command (a wired Rival 3 Gen 2 keeps it after
        /// unplugging; other models of its family untested); the stages it replaces cannot be read back first. Not
        /// needed on a Rival 600 `0x1724`
        #[arg(long)]
        yes: bool,
    },

    /// Set the USB polling rate of the mouse itself, not the OS-level `pollrate` command (EXPERIMENTAL except 125
    /// and 1000 Hz on a wired Rival 3 Gen 2 and all four rates on a Rival 600 `0x1724`)
    PollRate {
        /// Rate in Hz: 125, 250, 500 or 1000
        hz: u16,
    },

    /// Set every LED zone, or one with --zone, to one colour (EXPERIMENTAL except on a wired Rival 3 Gen 2, and on a
    /// Rival 600 `0x1724` for all zones and each zone alone)
    Color {
        /// Colour name or hex (e.g. red, FF8800)
        color: String,

        /// Only this LED zone, 1-based up to the model's zone count (Rival 3 Gen 2: 1 front, 2 middle, 3 rear;
        /// Rival 600: 1 wheel, 2 logo, then the left and right strips: 3/4 top, 5/6 middle, 7/8 bottom)
        #[arg(long, value_name = "N")]
        zone: Option<u8>,
    },

    /// Show the model, USB id and firmware version (read-only queries, wired Modern-family models without a wireless
    /// mode only; EXPERIMENTAL except on a Rival 3 Gen 2)
    Info {
        /// Also read the polling rate back from the mouse (EXPERIMENTAL except 1000 and 125 Hz on a Rival 3 Gen 2)
        #[arg(long)]
        poll_rate: bool,
    },

    /// Write the mouse's running settings to its on-board memory (rivalcfg's save), so they survive unplugging (Rival
    /// 600 only). Confirmed on a Rival 600 `0x1724` for DPI presets 1 and 2, polling rates 500 and 1000 Hz, one colour
    /// on all LEDs and colours per zone (a saved colour replaces the lighting effect set in GG); EXPERIMENTAL on the
    /// Dota 2 Edition. Needs --yes
    Save {
        /// Confirm the write to the mouse's on-board memory
        #[arg(long)]
        yes: bool,
    },
}

/// The Apex Pro TKL 2023 (0x1628) settings below come from GG's device spec. Only `set` (`38 61` layer 0) is
/// confirmed on hardware (2026-10-25); the other layers and commands are EXPERIMENTAL, and whether any survives
/// unplugging is unknown. Each one sets every analog key.
#[derive(Subcommand)]
pub(crate) enum ActuationAction {
    /// Set actuation point for all keys (global). Apex Pro TKL 2023: 0.1-4.0 mm in 0.1 mm steps
    Set {
        /// Actuation point in millimeters (0.1 to 4.0mm, e.g., 1.2, 2.5, 3.6)
        mm: f32,
        /// Apex Pro TKL 2023: set the second actuation layer instead
        #[arg(long)]
        second: bool,
        /// Print the report instead of sending it (Apex Pro TKL 2023 frame)
        #[arg(long)]
        dry_run: bool,
    },

    /// Set actuation point in 0.1mm increments (e.g., 4 = 0.4mm, 25 = 2.5mm)
    SetValue {
        /// Actuation value in 0.1mm units (1-40)
        value: u8,
        /// Apex Pro TKL 2023: set the second actuation layer instead
        #[arg(long)]
        second: bool,
        /// Print the report instead of sending it (Apex Pro TKL 2023 frame)
        #[arg(long)]
        dry_run: bool,
    },

    /// Apex Pro TKL 2023: set the actuation of single keys, e.g. `set-key W=1.0 A=2.0`. The other keys keep the
    /// values ssgg last sent, so run `set <mm>` once first; changes made in GG since then are not seen
    SetKey {
        /// KEY=MM pairs (key names as in `rgb perkey`; mm 0.1-4.0)
        #[arg(required = true)]
        keys: Vec<String>,
        /// Set the second actuation layer instead
        #[arg(long)]
        second: bool,
        /// Print the report instead of sending it
        #[arg(long)]
        dry_run: bool,
    },

    /// Apex Pro TKL 2023: zero the second actuation layer (the state GG showed as no second actuation)
    ClearSecond {
        #[arg(long)]
        dry_run: bool,
    },

    /// Apex Pro TKL 2023: release mode of every analog key (0 = off; 2 and 3 were seen as Rapid Trigger and
    /// Key Guard in GG's profile; 4 is unknown)
    ReleaseMode {
        #[arg(value_parser = clap::builder::PossibleValuesParser::new(["0", "2", "3", "4"]))]
        mode: String,
        #[arg(long)]
        dry_run: bool,
    },

    /// Apex Pro TKL 2023: rapid-trigger sensitivity of every analog key in tenths of a mm, 1-40 (GG's live value was 2)
    RapidTrigger {
        sensitivity: u8,
        #[arg(long)]
        dry_run: bool,
    },

    /// Apex Pro TKL 2023: rapid tap on or off
    RapidTap {
        #[arg(value_parser = clap::builder::PossibleValuesParser::new(["on", "off"]))]
        state: String,
        #[arg(long)]
        dry_run: bool,
    },

    /// Apex Pro TKL 2023: replace the rapid-tap pair list (none given clears it)
    RapidTapPairs {
        /// Up to 5 pairs as hex HID usages KEY1:KEY2[:MODE[:both]], e.g. 04:07 or 04:07:1:both (mode 0 last input, 1 key 1 wins, 2 key 2 wins, 3 neutral; names from GG's front end, not read back)
        #[arg(value_parser = parse_rapid_tap_pair)]
        pairs: Vec<RapidTapPair>,
        #[arg(long)]
        dry_run: bool,
    },
}

/// `KEY1:KEY2[:MODE[:both]]`, hex usages.
fn parse_rapid_tap_pair(text: &str) -> std::result::Result<RapidTapPair, String> {
    let parts: Vec<&str> = text.split(':').collect();
    let (hid_1, hid_2) = match parts.as_slice() {
        [a, b, ..] if parts.len() <= 4 => (parse_hex_u8(a)?, parse_hex_u8(b)?),
        _ => return Err(format!("{text}: expected KEY1:KEY2[:MODE[:both]]")),
    };
    let mode = parts
        .get(2)
        .map_or(Ok(0), |m| m.parse::<u8>().map_err(|e| format!("mode: {e}")))?;
    let report_both = match parts.get(3) {
        None => false,
        Some(flag) if flag.eq_ignore_ascii_case("both") => true,
        Some(flag) => return Err(format!("{flag}: the fourth field can only be `both`")),
    };
    Ok(RapidTapPair {
        hid_1,
        hid_2,
        mode,
        report_both,
    })
}

#[derive(Subcommand)]
pub(crate) enum PerKeyAction {
    /// Set a single key to a specific color
    SetKey {
        /// Key name (e.g., A, Enter, Space, F1, etc.) - case insensitive
        key: String,
        /// Color as hex (e.g., FF0000) or name (red, green, blue, etc.)
        color: String,
    },

    /// Set multiple keys to specific colors
    SetKeys {
        /// Key-color pairs in format "key:color,key:color" (e.g., "A:red,S:green,D:blue")
        keys: String,
    },

    /// Set a range of keys to the same color using HID codes
    SetRegion {
        /// Starting HID code (0x00-0xFF or decimal)
        #[arg(value_parser = parse_byte)]
        start_hid: u8,
        /// Number of keys to set
        count: u8,
        /// Color as hex (e.g., FF0000) or name (red, green, blue, etc.)
        color: String,
    },

    /// Turn off all per-key RGB (set all keys to black)
    Clear,

    /// Test individual key by HID code (direct addressing)
    TestMatrix {
        /// HID code (0x00-0xFF or decimal)
        #[arg(value_parser = parse_byte)]
        hid_code: u8,
        /// Color as hex (e.g., FF0000) or name (red, green, blue, etc.)
        color: String,
    },

    /// Test a pattern across the keyboard
    TestPattern {
        /// Pattern name: rainbow, checkerboard, wave, test
        pattern: String,
    },

    /// Show keyboard mapping information
    ShowMapping,

    /// Show per-key RGB support status
    Status,
}

#[derive(Subcommand)]
pub(crate) enum ProfileAction {
    /// List all profiles
    List,

    /// Load a profile
    Load {
        /// Profile name
        name: String,
    },

    /// Save current settings as a profile
    Save {
        /// Profile name
        name: String,
    },

    /// Delete a profile
    Delete {
        /// Profile name
        name: String,
    },
}

#[derive(Subcommand)]
pub(crate) enum RemapAction {
    /// Grab the keyboard and apply the `[remap]` bindings from config.toml until Ctrl-C or the escape chord
    /// (hold both Ctrl and both Shift keys for 2 seconds)
    Run,

    /// Print the configured bindings after validating them
    List,
}

#[cfg(feature = "audio")]
#[derive(Subcommand)]
pub(crate) enum AudioAction {
    /// Show current mixer state
    Status,

    /// Set channel volume
    Volume {
        /// Channel: master, game, chat, media, aux, mic
        channel: String,

        /// Volume level (0-100)
        level: u8,
    },

    /// Mute/unmute a channel
    Mute {
        /// Channel: master, game, chat, media, aux, mic
        channel: String,

        /// Mute state (true/false), omit to toggle
        #[arg(short, long)]
        state: Option<bool>,
    },

    /// Set chat mix balance
    ChatMix {
        /// Balance (-100 = game, 0 = balanced, 100 = chat)
        balance: i8,
    },
}

#[cfg(feature = "sonar")]
#[derive(Subcommand)]
pub(crate) enum SonarAction {
    /// Show current Sonar status and volumes
    Status,

    /// Discover the Sonar API port
    Discover,

    /// Get audio devices
    Devices,

    /// Get current mode (classic or streamer)
    Mode,

    /// Set volume for a channel (classic mode)
    Volume {
        /// Channel: master, game, chat, media, aux
        channel: String,

        /// Volume level (0-100)
        level: u8,
    },

    /// Get chat mix settings
    ChatMix,

    /// Control streamer mode
    Streamer {
        #[command(subcommand)]
        action: StreamerAction,
    },

    /// Get all configurations
    Configs,
}

#[cfg(feature = "sonar")]
#[derive(Subcommand)]
pub(crate) enum StreamerAction {
    /// Set monitoring volume for a channel
    Monitoring {
        /// Channel: master, game, chat
        channel: String,

        /// Volume level (0-100)
        level: u8,
    },

    /// Set streaming volume for a channel
    Streaming {
        /// Channel: master, game, chat
        channel: String,

        /// Volume level (0-100)
        level: u8,
    },
}

#[derive(Subcommand)]
pub(crate) enum PollrateAction {
    /// Set mouse polling rate
    Mouse {
        /// Polling rate in Hz (125, 250, 500, 1000, 2000, 4000)
        /// Note: Rates above 1000Hz cannot be set through the Linux kernel parameter
        rate: u32,

        /// Save to config and apply on daemon startup; on Linux also write /etc/modprobe.d/ssgg-usbhid.conf
        /// so the kernel loads usbhid with the saved rates (EXPERIMENTAL, untested)
        #[arg(long)]
        persistent: bool,

        /// Linux: unbind and rebind every SteelSeries usbhid interface so the new rate applies at once. The
        /// device's hidraw and evdev nodes vanish for a moment: the daemon and `remap run` lose them (EXPERIMENTAL,
        /// untested)
        #[arg(long)]
        rebind: bool,
    },

    /// Set keyboard polling rate
    Keyboard {
        /// Polling rate in Hz (125, 250, 500, 1000, 2000, 4000)
        /// Note: Rates above 1000Hz cannot be set through the Linux kernel parameter
        rate: u32,

        /// Save to config and apply on daemon startup; on Linux also write /etc/modprobe.d/ssgg-usbhid.conf
        /// so the kernel loads usbhid with the saved rates (EXPERIMENTAL, untested)
        #[arg(long)]
        persistent: bool,

        /// Linux: unbind and rebind every SteelSeries usbhid interface so the new rate applies at once. The
        /// device's hidraw and evdev nodes vanish for a moment: the daemon and `remap run` lose them (EXPERIMENTAL,
        /// untested)
        #[arg(long)]
        rebind: bool,
    },

    /// Show current polling rates
    Status,
}

#[derive(Subcommand)]
pub(crate) enum PerformanceAction {
    /// Show current performance statistics
    Stats {
        /// Continuously monitor (update every N seconds)
        #[arg(short, long)]
        monitor: Option<u64>,

        /// Export stats to file
        #[arg(short, long)]
        output: Option<String>,

        /// JSON output format
        #[arg(long)]
        json: bool,
    },

    /// Enable performance optimizations
    Enable,

    /// Disable performance optimizations
    Disable,

    /// Cleanup performance caches
    Cleanup,

    /// Run performance benchmark
    Benchmark {
        /// Duration in seconds
        #[arg(short, long, default_value = "10")]
        duration: u64,

        /// Export results to file
        #[arg(short, long)]
        output: Option<String>,
    },
}

/// The 0-based stage of `ssgg mouse dpi --active` (1-based) among `count` DPI stages.
pub(crate) fn active_stage_index(active: u8, count: usize) -> Result<u8> {
    if active == 0 || usize::from(active) > count {
        return Err(Error::InvalidConfig(format!(
            "--active {active} is out of range: {count} DPI stage(s) given, so 1 to {count}"
        )));
    }
    Ok(active - 1)
}

/// The 0-based LED zone of `ssgg mouse color --zone` (1-based) on a mouse with `zone_count` zones.
pub(crate) fn zone_index(zone: u8, zone_count: u8) -> Result<u8> {
    if zone == 0 || zone > zone_count {
        return Err(Error::InvalidConfig(format!(
            "--zone {zone} is out of range: this mouse has {zone_count} LED zone(s), so 1 to {zone_count}"
        )));
    }
    Ok(zone - 1)
}

pub(crate) fn parse_color(s: &str) -> Option<Color> {
    Color::parse(s)
}

pub(crate) fn require_color(s: &str) -> Result<Color> {
    parse_color(s).ok_or_else(|| Error::Other(format!("Invalid color: {}", s)))
}

/// A byte as `0x`-prefixed hex or as decimal.
pub(crate) fn parse_byte(s: &str) -> std::result::Result<u8, String> {
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(hex) => u8::from_str_radix(hex, 16).map_err(|e| format!("Invalid hex value: {e}")),
        None => s.parse().map_err(|e| format!("Invalid value: {e}")),
    }
}

pub(crate) fn parse_hex_u8(s: &str) -> std::result::Result<u8, String> {
    let s = s.trim_start_matches("0x");
    u8::from_str_radix(s, 16).map_err(|e| format!("Invalid hex value: {}", e))
}

#[cfg(feature = "audio")]
pub(crate) fn parse_channel(s: &str) -> Option<Channel> {
    let s_lower = s.to_ascii_lowercase();
    match s_lower.as_str() {
        "master" => Some(Channel::Master),
        "game" => Some(Channel::Game),
        "chat" => Some(Channel::Chat),
        "media" => Some(Channel::Media),
        "aux" => Some(Channel::Aux),
        "mic" => Some(Channel::Mic),
        _ => None,
    }
}

/// Convert a volume level (0-100) to a normalized float (0.0-1.0)
#[cfg(any(feature = "audio", feature = "sonar"))]
pub(crate) fn normalize_volume(level: u8) -> f32 {
    (level.min(100) as f32) / 100.0
}

/// Parse and validate a Sonar channel name
#[cfg(feature = "sonar")]
pub(crate) fn parse_sonar_channel<'a>(channel: &'a str, valid_channels: &[&str]) -> Result<&'a str> {
    let channel_lower = channel.to_ascii_lowercase();
    if valid_channels.contains(&channel_lower.as_str()) {
        Ok(channel)
    } else {
        Err(Error::Other(format!(
            "Invalid channel: {}. Valid channels: {}",
            channel,
            valid_channels.join(", ")
        )))
    }
}

/// Parse a zone identifier (e.g., "zone1", "2", "all") into a zone index (0-based).
/// Returns None for "all"/"keyboard" which should apply to all zones.
#[inline]
pub(crate) fn parse_zone_number(zone: &str) -> Option<usize> {
    // Fast path: check common cases without string allocation
    if zone.eq_ignore_ascii_case("all") || zone.eq_ignore_ascii_case("keyboard") {
        return None;
    }

    // Try parsing as "zone<number>" or just "<number>"
    // Use case-insensitive prefix check to avoid allocation
    let number_part = if zone.len() > 4 && zone[0..4].eq_ignore_ascii_case("zone") {
        &zone[4..]
    } else {
        zone
    };

    number_part.parse::<usize>().ok().and_then(|one_based| {
        // Convert 1-based to 0-based index
        if one_based > 0 { Some(one_based - 1) } else { None }
    })
}

pub(crate) fn parse_key_name(name: &str) -> Option<KeyId> {
    let name_upper = name.to_ascii_uppercase();
    match name_upper.as_str() {
        // Letters
        "A" => Some(KeyId::A),
        "B" => Some(KeyId::B),
        "C" => Some(KeyId::C),
        "D" => Some(KeyId::D),
        "E" => Some(KeyId::E),
        "F" => Some(KeyId::F),
        "G" => Some(KeyId::G),
        "H" => Some(KeyId::H),
        "I" => Some(KeyId::I),
        "J" => Some(KeyId::J),
        "K" => Some(KeyId::K),
        "L" => Some(KeyId::L),
        "M" => Some(KeyId::M),
        "N" => Some(KeyId::N),
        "O" => Some(KeyId::O),
        "P" => Some(KeyId::P),
        "Q" => Some(KeyId::Q),
        "R" => Some(KeyId::R),
        "S" => Some(KeyId::S),
        "T" => Some(KeyId::T),
        "U" => Some(KeyId::U),
        "V" => Some(KeyId::V),
        "W" => Some(KeyId::W),
        "X" => Some(KeyId::X),
        "Y" => Some(KeyId::Y),
        "Z" => Some(KeyId::Z),

        // Numbers
        "1" => Some(KeyId::Key1),
        "2" => Some(KeyId::Key2),
        "3" => Some(KeyId::Key3),
        "4" => Some(KeyId::Key4),
        "5" => Some(KeyId::Key5),
        "6" => Some(KeyId::Key6),
        "7" => Some(KeyId::Key7),
        "8" => Some(KeyId::Key8),
        "9" => Some(KeyId::Key9),
        "0" => Some(KeyId::Key0),

        // Function keys
        "F1" => Some(KeyId::F1),
        "F2" => Some(KeyId::F2),
        "F3" => Some(KeyId::F3),
        "F4" => Some(KeyId::F4),
        "F5" => Some(KeyId::F5),
        "F6" => Some(KeyId::F6),
        "F7" => Some(KeyId::F7),
        "F8" => Some(KeyId::F8),
        "F9" => Some(KeyId::F9),
        "F10" => Some(KeyId::F10),
        "F11" => Some(KeyId::F11),
        "F12" => Some(KeyId::F12),

        // Special keys
        "ENTER" | "RETURN" => Some(KeyId::Enter),
        "SPACE" | "SPACEBAR" => Some(KeyId::Space),
        "ESC" | "ESCAPE" => Some(KeyId::Escape),
        "TAB" => Some(KeyId::Tab),
        "SHIFT" => Some(KeyId::LeftShift),
        "CTRL" => Some(KeyId::LeftCtrl),
        "ALT" => Some(KeyId::LeftAlt),
        "WIN" | "WINDOWS" => Some(KeyId::LeftWin),
        "CAPS" | "CAPSLOCK" => Some(KeyId::CapsLock),
        "BACKSPACE" => Some(KeyId::Backspace),

        // Arrows
        "UP" | "ARROWUP" => Some(KeyId::ArrowUp),
        "DOWN" | "ARROWDOWN" => Some(KeyId::ArrowDown),
        "LEFT" | "ARROWLEFT" => Some(KeyId::ArrowLeft),
        "RIGHT" | "ARROWRIGHT" => Some(KeyId::ArrowRight),

        // Punctuation
        ";" | "SEMICOLON" => Some(KeyId::Semicolon),
        "'" | "QUOTE" => Some(KeyId::Quote),
        "," | "COMMA" => Some(KeyId::Comma),
        "." | "PERIOD" => Some(KeyId::Period),
        "/" | "SLASH" => Some(KeyId::Slash),
        "[" | "LEFTBRACKET" => Some(KeyId::LeftBracket),
        "]" | "RIGHTBRACKET" => Some(KeyId::RightBracket),
        "\\" | "BACKSLASH" => Some(KeyId::Backslash),
        "#" | "NONUSHASH" | "ISOHASH" => Some(KeyId::NonUsHash),
        "ISO\\" | "NONUSBACKSLASH" | "ISOBACKSLASH" => Some(KeyId::NonUsBackslash),
        "-" | "MINUS" => Some(KeyId::Minus),
        "=" | "EQUAL" => Some(KeyId::Equal),
        "`" | "BACKTICK" => Some(KeyId::Backtick),

        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_byte_takes_hex_with_prefix_and_decimal_without() {
        assert_eq!(parse_byte("0x32"), Ok(0x32));
        assert_eq!(parse_byte("0XfF"), Ok(0xFF));
        assert_eq!(parse_byte("50"), Ok(50));
        for bad in ["256", "0x100", "zz", "0x", ""] {
            assert!(parse_byte(bad).is_err(), "{bad}");
        }
    }

    fn read_args() -> OnboardReadArgs {
        OnboardReadArgs {
            profile: 1,
            device: None,
            out: None,
            bin: None,
            report: None,
            hex: false,
            verify: false,
        }
    }

    fn load_args() -> OnboardLoadArgs {
        OnboardLoadArgs {
            profile: 1,
            device: None,
        }
    }

    fn decode_args() -> OnboardDecodeArgs {
        OnboardDecodeArgs {
            file: PathBuf::from("p.bin"),
            out: None,
            hex: false,
            hex_from: 0,
            hex_len: 64,
        }
    }

    fn encode_args() -> OnboardEncodeArgs {
        OnboardEncodeArgs {
            file: PathBuf::from("p.json"),
            out: None,
            check: None,
            hex: false,
            hex_from: 0,
            hex_len: 64,
        }
    }

    fn write_args(dry_run: bool) -> OnboardWriteArgs {
        OnboardWriteArgs {
            file: Some(PathBuf::from("p.json")),
            bin: None,
            profile: 1,
            device: None,
            dry_run,
            yes: false,
        }
    }

    /// `main` hands a device manager to a subcommand exactly when this says true, so the flag that stops a
    /// write from sending anything is also what keeps it from opening a keyboard.
    #[test]
    fn a_write_needs_a_keyboard_only_when_it_is_asked_to_send() {
        assert!(
            OnboardAction::Write(write_args(false)).needs_keyboard(),
            "a write without --dry-run sends frames and must enumerate the keyboard it sends them on"
        );
        assert!(
            !OnboardAction::Write(write_args(true)).needs_keyboard(),
            "a dry run prints the plan and opens no keyboard"
        );
    }

    #[test]
    fn the_on_board_subcommands_that_run_on_a_keyboard_are_read_write_and_deploy() {
        assert!(
            OnboardAction::Read(read_args()).needs_keyboard(),
            "a read pulls bytes from a keyboard's handle"
        );
        assert!(
            OnboardAction::Load(load_args()).needs_keyboard(),
            "a deploy sends a frame to a keyboard"
        );
        assert!(
            !OnboardAction::Decode(decode_args()).needs_keyboard(),
            "decode works on an image a previous read wrote"
        );
        assert!(
            !OnboardAction::Encode(encode_args()).needs_keyboard(),
            "encode writes bytes and sends nothing"
        );
    }

    #[test]
    fn mouse_poll_rate_is_a_separate_command_from_the_os_pollrate() {
        let parsed = Cli::try_parse_from(["ssgg", "mouse", "poll-rate", "1000"]).unwrap();
        assert!(matches!(
            parsed.command,
            Commands::Mouse {
                action: MouseAction::PollRate { hz: 1000 }
            }
        ));
        let parsed = Cli::try_parse_from(["ssgg", "mouse", "dpi", "800"]).unwrap();
        assert!(matches!(
            parsed.command,
            Commands::Mouse {
                action: MouseAction::Dpi { ref values, active: 1, preset: None, yes: false }
            } if values == &[800]
        ));
        let parsed = Cli::try_parse_from(["ssgg", "mouse", "dpi", "--yes", "800"]).unwrap();
        assert!(matches!(
            parsed.command,
            Commands::Mouse {
                action: MouseAction::Dpi { ref values, active: 1, preset: None, yes: true }
            } if values == &[800]
        ));
        let parsed = Cli::try_parse_from(["ssgg", "mouse", "dpi", "1600", "--preset", "2"]).unwrap();
        assert!(matches!(
            parsed.command,
            Commands::Mouse {
                action: MouseAction::Dpi { ref values, preset: Some(2), .. }
            } if values == &[1600]
        ));
        assert!(Cli::try_parse_from(["ssgg", "mouse", "dpi", "800", "--preset", "2", "--active", "1"]).is_err());
        let parsed = Cli::try_parse_from(["ssgg", "mouse", "save"]).unwrap();
        assert!(matches!(
            parsed.command,
            Commands::Mouse {
                action: MouseAction::Save { yes: false }
            }
        ));
        let parsed = Cli::try_parse_from(["ssgg", "mouse", "save", "--yes"]).unwrap();
        assert!(matches!(
            parsed.command,
            Commands::Mouse {
                action: MouseAction::Save { yes: true }
            }
        ));
        assert!(Cli::try_parse_from(["ssgg", "pollrate", "mouse", "1000"]).is_ok());
    }

    #[test]
    fn mouse_dpi_takes_one_to_five_stages_and_a_1_based_active_stage() {
        let parsed = Cli::try_parse_from(["ssgg", "mouse", "dpi", "200", "3200", "--active", "2"]).unwrap();
        assert!(matches!(
            parsed.command,
            Commands::Mouse {
                action: MouseAction::Dpi { ref values, active: 2, .. }
            } if values == &[200, 3200]
        ));
        assert!(Cli::try_parse_from(["ssgg", "mouse", "dpi", "400", "800", "1600", "3200", "6400"]).is_ok());
        assert!(Cli::try_parse_from(["ssgg", "mouse", "dpi", "400", "800", "1600", "3200", "6400", "8000"]).is_err());
        assert!(Cli::try_parse_from(["ssgg", "mouse", "dpi"]).is_err());
        assert!(Cli::try_parse_from(["ssgg", "mouse", "dpi", "800", "--active", "x"]).is_err());

        assert_eq!(active_stage_index(1, 1).unwrap(), 0);
        assert_eq!(active_stage_index(2, 2).unwrap(), 1);
        assert_eq!(active_stage_index(5, 5).unwrap(), 4);
        for (active, count) in [(0, 2), (3, 2), (2, 1)] {
            assert!(
                matches!(active_stage_index(active, count), Err(Error::InvalidConfig(_))),
                "{active} of {count}"
            );
        }
    }

    #[test]
    fn mouse_color_takes_an_optional_1_based_zone() {
        let parsed = Cli::try_parse_from(["ssgg", "mouse", "color", "red"]).unwrap();
        assert!(matches!(
            parsed.command,
            Commands::Mouse {
                action: MouseAction::Color { zone: None, .. }
            }
        ));
        let parsed = Cli::try_parse_from(["ssgg", "mouse", "color", "00ff00", "--zone", "3"]).unwrap();
        assert!(matches!(
            parsed.command,
            Commands::Mouse {
                action: MouseAction::Color { ref color, zone: Some(3) }
            } if color == "00ff00"
        ));
        assert!(Cli::try_parse_from(["ssgg", "mouse", "color", "red", "--zone=-1"]).is_err());
        assert!(Cli::try_parse_from(["ssgg", "mouse", "color", "red", "--zone", "256"]).is_err());

        assert_eq!(zone_index(1, 3).unwrap(), 0);
        assert_eq!(zone_index(3, 3).unwrap(), 2);
        for (zone, count) in [(0, 3), (4, 3), (2, 1)] {
            assert!(
                matches!(zone_index(zone, count), Err(Error::InvalidConfig(_))),
                "{zone} of {count}"
            );
        }
    }

    #[test]
    fn mouse_info_reads_the_polling_rate_back_only_on_request() {
        let parsed = Cli::try_parse_from(["ssgg", "mouse", "info"]).unwrap();
        assert!(matches!(
            parsed.command,
            Commands::Mouse {
                action: MouseAction::Info { poll_rate: false }
            }
        ));
        let parsed = Cli::try_parse_from(["ssgg", "mouse", "info", "--poll-rate"]).unwrap();
        assert!(matches!(
            parsed.command,
            Commands::Mouse {
                action: MouseAction::Info { poll_rate: true }
            }
        ));
        assert!(Cli::try_parse_from(["ssgg", "mouse", "info", "1000"]).is_err());
    }

    #[test]
    fn keymap_and_device_subcommands_parse() {
        let parsed = Cli::try_parse_from(["ssgg", "keymap", "set", "A=key:B", "0x39=meta", "--layer", "meta"]).unwrap();
        let Commands::Keymap {
            action:
                KeymapAction::Set {
                    keys,
                    layer,
                    yes,
                    dry_run,
                },
        } = parsed.command
        else {
            panic!("not keymap set");
        };
        assert_eq!(keys, ["A=key:B", "0x39=meta"]);
        assert_eq!(layer, MappingLayer::Meta);
        assert!(!dry_run);
        assert!(!yes);
        let parsed = Cli::try_parse_from(["ssgg", "keymap", "reset", "--yes"]).unwrap();
        assert!(matches!(
            parsed.command,
            Commands::Keymap {
                action: KeymapAction::Reset { yes: true, .. }
            }
        ));

        let parsed = Cli::try_parse_from(["ssgg", "keymap", "read"]).unwrap();
        assert!(matches!(
            parsed.command,
            Commands::Keymap {
                action: KeymapAction::Read {
                    layer: MappingLayer::Base
                }
            }
        ));
        assert!(Cli::try_parse_from(["ssgg", "keymap", "read", "--layer", "third"]).is_err());
        assert!(Cli::try_parse_from(["ssgg", "keymap", "set"]).is_err());
        assert!(Cli::try_parse_from(["ssgg", "keymap", "reset", "--layer", "second", "--dry-run"]).is_ok());
        assert!(Cli::try_parse_from(["ssgg", "keymap", "macros", "--out", "m.bin"]).is_ok());
        assert!(Cli::try_parse_from(["ssgg", "keymap", "macros"]).is_err());

        assert!(Cli::try_parse_from(["ssgg", "device", "info"]).is_ok());
        assert!(Cli::try_parse_from(["ssgg", "device", "meta-key", "ESC", "--dry-run"]).is_ok());
        let parsed = Cli::try_parse_from(["ssgg", "device", "region", "3", "--yes"]).unwrap();
        assert!(matches!(
            parsed.command,
            Commands::Device {
                action: DeviceAction::Region {
                    id: 3,
                    yes: true,
                    dry_run: false
                }
            }
        ));
    }

    /// clap only checks its own definition (duplicate flags, bad defaults, conflicting shorts) when a
    /// command is built; without this a bad definition surfaces as a panic on the user's first run.
    #[test]
    fn the_clap_definition_is_internally_consistent() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }

    #[test]
    fn parse_key_name_resolves_every_name_and_alias() {
        use KeyId::*;
        let mut table = vec![
            ("1", Key1),
            ("2", Key2),
            ("3", Key3),
            ("4", Key4),
            ("5", Key5),
            ("6", Key6),
            ("7", Key7),
            ("8", Key8),
            ("9", Key9),
            ("0", Key0),
            ("F1", F1),
            ("F2", F2),
            ("F3", F3),
            ("F4", F4),
            ("F5", F5),
            ("F6", F6),
            ("F7", F7),
            ("F8", F8),
            ("F9", F9),
            ("F10", F10),
            ("F11", F11),
            ("F12", F12),
            ("enter", Enter),
            ("return", Enter),
            ("space", Space),
            ("spacebar", Space),
            ("esc", Escape),
            ("escape", Escape),
            ("tab", Tab),
            ("shift", LeftShift),
            ("ctrl", LeftCtrl),
            ("alt", LeftAlt),
            ("win", LeftWin),
            ("windows", LeftWin),
            ("caps", CapsLock),
            ("capslock", CapsLock),
            ("backspace", Backspace),
            ("up", ArrowUp),
            ("arrowup", ArrowUp),
            ("down", ArrowDown),
            ("arrowdown", ArrowDown),
            ("left", ArrowLeft),
            ("arrowleft", ArrowLeft),
            ("right", ArrowRight),
            ("arrowright", ArrowRight),
            (";", Semicolon),
            ("semicolon", Semicolon),
            ("'", Quote),
            ("quote", Quote),
            (",", Comma),
            ("comma", Comma),
            (".", Period),
            ("period", Period),
            ("/", Slash),
            ("slash", Slash),
            ("[", LeftBracket),
            ("leftbracket", LeftBracket),
            ("]", RightBracket),
            ("rightbracket", RightBracket),
            ("\\", Backslash),
            ("backslash", Backslash),
            ("#", NonUsHash),
            ("nonushash", NonUsHash),
            ("isohash", NonUsHash),
            ("ISO\\", NonUsBackslash),
            ("nonusbackslash", NonUsBackslash),
            ("isobackslash", NonUsBackslash),
            ("-", Minus),
            ("minus", Minus),
            ("=", Equal),
            ("equal", Equal),
            ("`", Backtick),
            ("backtick", Backtick),
        ];
        let letters = [
            A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, W, X, Y, Z,
        ];
        let letter_names: Vec<String> = ('a'..='z').map(String::from).collect();
        for (name, key) in letter_names.iter().zip(letters) {
            table.push((name.as_str(), key));
        }
        for (name, key) in table {
            assert_eq!(parse_key_name(name), Some(key), "{name}");
            assert_eq!(parse_key_name(&name.to_ascii_uppercase()), Some(key), "{name} upper");
        }
        assert_eq!(parse_key_name("nope"), None);
        assert_eq!(parse_key_name(""), None);
    }

    #[test]
    fn parse_rapid_tap_pair_reads_keys_mode_and_both_flag() {
        let pair = |text: &str| parse_rapid_tap_pair(text).expect(text);
        let minimal = pair("04:07");
        assert_eq!(
            (minimal.hid_1, minimal.hid_2, minimal.mode, minimal.report_both),
            (4, 7, 0, false)
        );
        let moded = pair("0x04:0x07:2");
        assert_eq!(
            (moded.hid_1, moded.hid_2, moded.mode, moded.report_both),
            (4, 7, 2, false)
        );
        let both = pair("04:07:1:both");
        assert_eq!((both.mode, both.report_both), (1, true));
        assert!(pair("04:07:3:BOTH").report_both);
    }

    #[test]
    fn parse_rapid_tap_pair_rejects_malformed_text() {
        assert!(parse_rapid_tap_pair("04").unwrap_err().contains("expected KEY1:KEY2"));
        assert!(parse_rapid_tap_pair("").unwrap_err().contains("expected KEY1:KEY2"));
        assert!(
            parse_rapid_tap_pair("04:07:1:both:x")
                .unwrap_err()
                .contains("expected KEY1:KEY2")
        );
        assert!(parse_rapid_tap_pair("zz:07").unwrap_err().contains("Invalid hex value"));
        assert!(parse_rapid_tap_pair("04:zz").unwrap_err().contains("Invalid hex value"));
        assert!(parse_rapid_tap_pair("04:07:x").unwrap_err().starts_with("mode:"));
        assert!(
            parse_rapid_tap_pair("04:07:1:all")
                .unwrap_err()
                .contains("can only be `both`")
        );
    }
}
