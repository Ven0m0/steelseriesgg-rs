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

/// Set up SteelSeries keyboards, mice and headsets without SteelSeries GG
#[derive(Parser)]
#[command(name = "ssgg")]
#[command(author, version, long_about = None)]
pub(crate) struct Cli {
    /// Show more detail while running
    #[arg(short, long)]
    pub(crate) debug: bool,

    /// Log everything sent to and from the devices, for troubleshooting
    #[arg(long)]
    pub(crate) debug_hid: bool,

    #[command(subcommand)]
    pub(crate) command: Commands,
}

#[derive(Subcommand)]
pub(crate) enum Commands {
    /// List the SteelSeries devices that are plugged in
    Devices,

    /// Set colours, brightness, effects and single keys
    Rgb {
        #[command(subcommand)]
        action: RgbAction,
    },

    /// Set how deep keys trigger, and Rapid Trigger (Apex Pro keyboards)
    Actuation {
        #[command(subcommand)]
        action: ActuationAction,
    },

    /// Show pictures, animations and stats on the keyboard screen (EXPERIMENTAL)
    ///
    /// For keyboards with a small screen. Showing a picture, the test pattern and handing the screen back are
    /// tested on the Apex Pro TKL (2023) only. Playing animations and the system monitor are not tested yet.
    Oled {
        #[command(subcommand)]
        action: OledAction,
    },

    /// Show or change what a key does (Apex Pro TKL (2023); not tested on Linux)
    Keymap {
        #[command(subcommand)]
        action: KeymapAction,
    },

    /// Keyboard info, meta key and region (Apex Pro TKL (2023); only info is tested)
    ///
    /// Setting the meta key (the SteelSeries key) and the region are EXPERIMENTAL.
    Device {
        #[command(subcommand)]
        action: DeviceAction,
    },

    /// Headset battery, sidetone, mic volume and auto power-off (EXPERIMENTAL)
    ///
    /// Works with the Arctis Nova 3, 4, 5, 7 and Nova Pro headsets and the Arctis 7+. Only the Arctis Nova 7 Gen 2
    /// is tested; the others are not tested yet.
    Headset {
        #[command(subcommand)]
        action: HeadsetAction,
    },

    /// Mouse DPI, polling rate and colour (EXPERIMENTAL; tested: Rival 3 Gen 2, Rival 600)
    ///
    /// Works with the Aerox 3, 5 and 9, Prime Mini, Prime Mini Wireless, Prime Wireless, Rival 3 Gen 2, Rival 5 and
    /// Rival 600. Only the wired Rival 3 Gen 2 and the Rival 600 are tested; the others are not tested yet.
    Mouse {
        #[command(subcommand)]
        action: MouseAction,
    },

    /// Linux key remapper, needs a special build (EXPERIMENTAL, not tried on hardware)
    Remap {
        #[command(subcommand)]
        action: RemapAction,
    },

    /// Save, load, list and delete named profiles of your settings
    Profile {
        #[command(subcommand)]
        action: ProfileAction,
    },

    /// Game and chat volume on Linux (optional build)
    #[cfg(feature = "audio")]
    Audio {
        #[command(subcommand)]
        action: AudioAction,
    },

    /// Control SteelSeries Sonar (optional build)
    #[cfg(feature = "sonar")]
    Sonar {
        #[command(subcommand)]
        action: SonarAction,
    },

    /// Set how often Linux asks a USB device for input (needs sudo)
    Pollrate {
        #[command(subcommand)]
        action: PollrateAction,
    },

    /// Read, back up and write the profiles stored in the keyboard (some writes EXPERIMENTAL)
    ///
    /// Reading is tested on the Apex 7 and Apex Pro TKL (2023). Writing is tested on the Apex 7; writing to the
    /// Apex Pro TKL (2023) and Apex Pro (2024) is EXPERIMENTAL. The decode and encode commands only work on files
    /// and never touch a keyboard.
    Onboard {
        #[command(subcommand)]
        action: OnboardAction,
    },

    /// Run only the GameSense server for games
    Server {
        /// Port to listen on
        #[arg(short, long, default_value = "27301")]
        port: u16,
    },

    /// Run checks on the connected devices
    Validate {
        /// Also run speed tests
        #[arg(short, long)]
        benchmark: bool,

        /// Seconds before a test gives up
        #[arg(short, long, default_value = "30")]
        timeout: u64,

        /// Save the report to this file
        #[arg(short, long)]
        output: Option<String>,

        /// Print the report as JSON
        #[arg(long)]
        json: bool,
    },

    /// Show lighting speed, and turn its speed-ups on or off
    Performance {
        #[command(subcommand)]
        action: PerformanceAction,
    },

    /// Write one report about your system and devices, to attach to an issue
    BugReport {
        /// File to write the report to
        #[arg(short, long, default_value = "ssgg_bug_report.json")]
        output: String,

        /// Add the log of what was sent to the devices, if there is one
        #[arg(long)]
        include_hid_logs: bool,

        /// Add a lighting speed snapshot (not available yet: it needs the daemon, so it is left out with a warning)
        #[arg(long)]
        include_performance: bool,
    },

    /// Show which devices are connected, updated live
    Status {
        /// Which devices to show: keyboard, headset or all
        #[arg(short, long, default_value = "all")]
        device: String,

        /// Milliseconds between updates
        #[arg(short, long, default_value = "1000")]
        refresh: u64,
    },

    /// Print CPU, GPU and memory readings, as the keyboard screen shows them (EXPERIMENTAL)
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

    /// Show what was sent to the devices
    HidLogs {
        /// Also write the log to a file
        #[arg(short, long)]
        file: bool,

        /// Show only keyboard, headset or all devices
        #[arg(short, long)]
        device: Option<String>,
    },

    /// Run in the background: effects, keyboard screen, games and reconnects
    Daemon,

    /// Check that a device answers
    TestDevice {
        /// Device name or path to test
        device: String,

        /// Also run speed tests
        #[arg(short, long)]
        benchmark: bool,

        /// Show every test, including the ones that pass
        #[arg(short, long)]
        verbose: bool,
    },

    /// Measure lighting speed over time
    VerifyPerformance {
        /// Seconds to measure
        #[arg(short, long, default_value = "30")]
        duration: u64,

        /// Effect to test (breathing, spectrum, wave, etc.)
        #[arg(short, long, default_value = "breathing")]
        effect: String,

        /// Save the measurements to a JSON file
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

/// Read, back up and write the profiles stored in a keyboard.
///
/// The decode and encode commands work on files only and never touch a keyboard. Reading changes nothing on the
/// keyboard. Writing and loading change what the keyboard stores or runs. `read`, `write` and `load` are tested on
/// the Apex 7.
#[derive(Subcommand)]
pub(crate) enum OnboardAction {
    /// Read one stored profile from the keyboard (changes nothing; tested on the Apex 7)
    ///
    /// For keyboards that store their profiles the way the Apex 7 does. Saves the profile as JSON, and optionally
    /// as raw bytes.
    Read(OnboardReadArgs),

    /// Turn a saved profile file into readable JSON (needs no keyboard)
    Decode(OnboardDecodeArgs),

    /// Turn a profile JSON back into a profile file (needs no keyboard)
    ///
    /// Nothing is sent to a keyboard.
    Encode(OnboardEncodeArgs),

    /// Write a profile into a keyboard slot and make the keyboard run it (tested on the Apex 7)
    ///
    /// This changes the keyboard: it replaces the slot's stored profile. Nothing is sent without --yes.
    Write(OnboardWriteArgs),

    /// Make the keyboard run one of its stored profiles (tested on the Apex 7)
    ///
    /// This changes what the keyboard does right now.
    Load(OnboardLoadArgs),

    /// Read one stored profile slot of the Apex Pro TKL (2023) (changes nothing; tested)
    Gen3Read(OnboardGen3ReadArgs),

    /// Turn a profile file from `gen3-read` into a summary or full JSON (needs no keyboard)
    Gen3Decode(OnboardGen3DecodeArgs),

    /// Turn a profile JSON back into a profile file (needs no keyboard)
    Gen3Encode(OnboardGen3EncodeArgs),

    /// [EXPERIMENTAL] Replace one stored profile slot of the Apex Pro TKL (2023)
    ///
    /// This replaces what the slot stores. It first reads all five slots and saves them, and it refuses to go on
    /// unless the slot it read can be rebuilt byte for byte. Nothing is sent without --yes. Not fully tested on
    /// hardware.
    Gen3Write(OnboardGen3WriteArgs),

    /// [EXPERIMENTAL] Make the Apex Pro TKL (2023) run one of its stored profiles
    ///
    /// This changes what the keyboard does right now. Nothing is sent without --yes. Not fully tested on hardware.
    Gen3Activate(OnboardGen3ActivateArgs),

    /// [EXPERIMENTAL] Write saved slot files from a backup folder back to the Apex Pro TKL (2023)
    ///
    /// The same safety checks as `gen3-write`. Nothing is sent without --yes. Not fully tested on hardware.
    Gen3Restore(OnboardGen3RestoreArgs),

    /// [EXPERIMENTAL] Edit a stored profile of the Apex Pro (2024): keys, key depth, Rapid Trigger
    ///
    /// Reads the slot twice, saves a backup and prints the plan. With --yes it rewrites the slot and reads it back.
    /// This replaces what the slot stores. Changing a key, the first key depth and Rapid Trigger worked in OpenGG on
    /// this keyboard, but have not been tried from ssgg. The META key bindings and the second key depth are only
    /// based on recordings of GG and have not been tried at all.
    SlotEdit(OnboardSlotEditArgs),

    /// [EXPERIMENTAL] Write a slot backup made by `slot-edit` back to the Apex Pro (2024)
    ///
    /// The same safety checks as `slot-edit`. This replaces what the slot stores. Not tried from ssgg on hardware.
    SlotRestore(OnboardSlotRestoreArgs),

    /// [EXPERIMENTAL] Check a `slot-edit` journal against the Apex Pro (2024) (writes nothing)
    ///
    /// Reads the journal's slot twice and, if it equals what was written, marks the journal as verified.
    SlotVerify(OnboardSlotVerifyArgs),

    /// [EXPERIMENTAL] Make the Apex Pro (2024) run a slot that a `slot-edit` journal vouches for
    ///
    /// That is the slot that was written (once verified and unchanged), or the running slot while it still equals
    /// what the journal saved. This changes what the keyboard does right now. Not tried from ssgg on hardware.
    SlotLoad(OnboardSlotLoadArgs),
}

/// An on-board profile slot edit (Apex Pro (2024)).
#[derive(clap::Args)]
pub(crate) struct OnboardSlotEditArgs {
    /// GG config to edit, 1-5. It must not be the config the keyboard runs
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=5))]
    pub(crate) slot: u8,

    /// GG config the keyboard runs now, 1-5. ssgg cannot read it from the keyboard, and a wrong value defeats
    /// the check that keeps the running slot untouched
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=5))]
    pub(crate) active: u8,

    /// Base layer: KEY sends the normal key TO, e.g. CAPSLOCK=ESCAPE or 0xE5=0x46 (repeatable)
    #[arg(long, value_name = "KEY=TO")]
    pub(crate) remap: Vec<String>,

    /// META layer: what KEY does while the META key is held: a normal key, consumer:<hex> (b5 b6 cd e2 e9 ea) or
    /// off (repeatable)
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

    /// Allow the write. Without it the plan is printed and nothing is written
    #[arg(long)]
    pub(crate) yes: bool,

    /// After a verified write, make the keyboard run the edited slot
    #[arg(long)]
    pub(crate) activate: bool,

    /// Read, back up and print the plan; write nothing
    #[arg(long)]
    pub(crate) dry_run: bool,

    /// A first test write: rewrite the slot exactly as it was read, with no change. Cannot be combined with a change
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

    /// Allow the load. Without it nothing is sent
    #[arg(long)]
    pub(crate) yes: bool,
}

/// Write a slot backup back (Apex Pro (2024)).
#[derive(clap::Args)]
pub(crate) struct OnboardSlotRestoreArgs {
    /// GG config to restore, 1-5. It must not be the config the keyboard runs
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=5))]
    pub(crate) slot: u8,

    /// GG config the keyboard runs now, 1-5 (ssgg cannot detect it: see `slot-edit --active`)
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=5))]
    pub(crate) active: u8,

    /// The slot backup file that `slot-edit` saved
    #[arg(long, value_name = "FILE")]
    pub(crate) from: PathBuf,

    /// Allow the write. Without it nothing is sent
    #[arg(long)]
    pub(crate) yes: bool,
}

/// Decode a Gen3 profile blob.
#[derive(clap::Args)]
pub(crate) struct OnboardGen3DecodeArgs {
    /// Profile file (12,500 bytes) from `gen3-read --bin` or a backup folder
    #[arg(value_name = "BLOB")]
    pub(crate) blob: PathBuf,

    /// Print the full JSON report instead of a summary
    #[arg(long)]
    pub(crate) json: bool,

    /// Decode a file whose checksum does not match, for investigating damage; the mismatch is reported
    #[arg(long)]
    pub(crate) ignore_crc: bool,
}

/// Encode a Gen3 profile JSON.
#[derive(clap::Args)]
pub(crate) struct OnboardGen3EncodeArgs {
    /// JSON report (from `gen3-decode --json`, possibly edited)
    #[arg(value_name = "JSON")]
    pub(crate) json: PathBuf,

    /// Where to write the finished 12,500-byte profile file
    #[arg(long, value_name = "FILE")]
    pub(crate) out: PathBuf,

    /// Overwrite --out when it already exists (it can never be the input file)
    #[arg(long)]
    pub(crate) force: bool,
}

/// A gated Gen3 profile write.
#[derive(clap::Args)]
pub(crate) struct OnboardGen3WriteArgs {
    /// Profile slot to replace, 0-4
    #[arg(short, long, value_parser = clap::value_parser!(u8).range(0..=4))]
    pub(crate) slot: u8,

    /// What to write: a 12,500-byte profile file (its checksum must match) or a JSON report
    #[arg(long, value_name = "BLOB_OR_JSON")]
    pub(crate) from: PathBuf,

    /// Allow the write. Without it nothing is sent.
    #[arg(long)]
    pub(crate) yes: bool,

    /// Print the plan (what would be sent, the backup folder) and open no keyboard
    #[arg(long)]
    pub(crate) dry_run: bool,

    /// Also make the keyboard run the slot afterwards
    #[arg(long)]
    pub(crate) activate: bool,

    /// Refuse to write unless the slot's name is the only difference from what it holds now (and the checksum)
    #[arg(long)]
    pub(crate) name_only: bool,

    /// With --dry-run: a profile file of the slot's current content, to list the differences against
    /// (a real run always compares with the slot it just read)
    #[arg(long, value_name = "BLOB")]
    pub(crate) compare: Option<PathBuf>,

    /// Where the backup of all five slots goes before the write: a new or empty folder (default: the ssgg config
    /// folder, `gen3-backups/<slot>-<unix seconds>/`)
    #[arg(long, value_name = "DIR")]
    pub(crate) backup_dir: Option<PathBuf>,
}

/// Activate a Gen3 profile slot.
#[derive(clap::Args)]
pub(crate) struct OnboardGen3ActivateArgs {
    /// Profile slot to run, 0-4
    #[arg(short, long, value_parser = clap::value_parser!(u8).range(0..=4))]
    pub(crate) slot: u8,

    /// Allow the change. Without it nothing is sent.
    #[arg(long)]
    pub(crate) yes: bool,
}

/// Write saved Gen3 slot blobs back.
#[derive(clap::Args)]
pub(crate) struct OnboardGen3RestoreArgs {
    /// Backup folder holding `slot<N>.bin` files
    #[arg(long, value_name = "DIR")]
    pub(crate) from: PathBuf,

    /// Restore only this slot, 0-4 (default: every `slot<N>.bin` in the folder)
    #[arg(short, long, value_parser = clap::value_parser!(u8).range(0..=4))]
    pub(crate) slot: Option<u8>,

    /// Allow the write. Without it nothing is sent.
    #[arg(long)]
    pub(crate) yes: bool,

    /// Print the plan for every slot and open no keyboard
    #[arg(long)]
    pub(crate) dry_run: bool,

    /// Where the backup of the readable slots goes before the restore: a new or empty folder (default: the ssgg
    /// config folder)
    #[arg(long, value_name = "DIR")]
    pub(crate) backup_dir: Option<PathBuf>,
}

/// A read-only Gen3 on-board profile read.
#[derive(clap::Args)]
pub(crate) struct OnboardGen3ReadArgs {
    /// Profile slot, 0-4 (slot 0 is GG's first config)
    #[arg(short, long, default_value = "0")]
    pub(crate) slot: u8,

    /// Where to write the 12,500-byte profile file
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
    /// GG's config number (`Config 1` is `1`). The keyboard decides how many configs it has and refuses a number
    /// it does not have.
    #[arg(short, long, default_value = "1", value_parser = clap::value_parser!(u8))]
    pub(crate) profile: u8,

    /// Product ID of the keyboard to read, as hex (`ssgg devices` shows it). You can leave it out only when
    /// exactly one connected keyboard supports this; mice and headsets do not count.
    #[arg(short, long, value_name = "PID", value_parser = parse_product_id)]
    pub(crate) device: Option<u16>,

    /// Where to write the profile as JSON, the format the desktop app opens. Default: the profile's name
    /// (`Config 1` becomes `config_1.json`), in the current folder
    #[arg(short, long, value_name = "FILE")]
    pub(crate) out: Option<PathBuf>,

    /// Also write the profile as raw bytes to this file (nothing is written unless you give a path)
    #[arg(long, value_name = "FILE")]
    pub(crate) bin: Option<PathBuf>,

    /// Also write a JSON record of how the read went (chunk headers, sizes, a hash). For troubleshooting, not the
    /// profile itself
    #[arg(long, value_name = "FILE")]
    pub(crate) report: Option<PathBuf>,

    /// Print the whole profile as a hex dump
    #[arg(long)]
    pub(crate) hex: bool,

    /// Read twice and compare the two copies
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
    /// Profile file (written by `ssgg onboard read --bin`)
    pub(crate) file: PathBuf,

    /// Where to write the JSON. Default: the profile's name (`Config 1` becomes `config_1.json`), in the current
    /// folder
    #[arg(short, long, value_name = "FILE")]
    pub(crate) out: Option<PathBuf>,

    /// Print a hex dump of the profile bytes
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

    /// Where to write the profile file. Default: the input file's name with a `.bin` extension
    #[arg(short, long, value_name = "FILE")]
    pub(crate) out: Option<PathBuf>,

    /// Compare the result with a profile file (for example the `--bin` of the read this JSON came from) and report
    /// where they differ, or that they are identical
    #[arg(long, value_name = "FILE")]
    pub(crate) check: Option<PathBuf>,

    /// Print a hex dump of the result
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
    /// Profile JSON, as written by `ssgg onboard decode` (or `onboard read --out`). Required unless `--bin` gives
    /// the profile bytes to write
    #[arg(required_unless_present = "bin")]
    pub(crate) file: Option<PathBuf>,

    /// Write these profile bytes as they are: the `--bin` file of an earlier `ssgg onboard read`, or a file
    /// `onboard encode` wrote
    #[arg(long, value_name = "FILE", conflicts_with = "file")]
    pub(crate) bin: Option<PathBuf>,

    /// GG's config number to write (`Config 1` is `1`). There is no default: you always name the slot to
    /// replace. The keyboard refuses a number it does not have.
    #[arg(short, long, value_parser = clap::value_parser!(u8))]
    pub(crate) profile: u8,

    /// Product ID of the keyboard to write, as hex (`ssgg devices` shows it). You can leave it out only when
    /// exactly one connected keyboard supports this
    #[arg(short, long, value_name = "PID", value_parser = parse_product_id)]
    pub(crate) device: Option<u16>,

    /// Print what a write would send, in order, and stop. No keyboard is opened and nothing is sent
    #[arg(long)]
    pub(crate) dry_run: bool,

    /// Confirm the write. Without it (and without `--dry-run`) nothing is sent: a write replaces the slot's
    /// stored profile and makes the keyboard run it
    #[arg(long)]
    pub(crate) yes: bool,
}

/// One on-board profile deploy: make the keyboard run the slot GG's config number names.
#[derive(clap::Args)]
pub(crate) struct OnboardLoadArgs {
    /// GG's config number to run (`Config 1` is `1`). There is no default: you always name the slot to run.
    #[arg(short, long, value_parser = clap::value_parser!(u8))]
    pub(crate) profile: u8,

    /// Product ID of the keyboard, as hex (`ssgg devices` shows it). You can leave it out only when exactly one
    /// connected keyboard supports this
    #[arg(short, long, value_name = "PID", value_parser = parse_product_id)]
    pub(crate) device: Option<u16>,
}

#[derive(Subcommand)]
pub(crate) enum RgbAction {
    /// Set one colour for the whole keyboard
    Color {
        /// Colour as a hex code (e.g. FF0000) or a name (red, green, blue, etc.)
        color: String,
    },

    /// Set one colour per zone, for keyboards with lighting zones
    Zones {
        /// One colour per zone, from zone 1 up (e.g. ff0000 00ff00 0000ff ffff00 ff00ff)
        #[arg(required = true)]
        colors: Vec<String>,
    },

    /// Set the brightness, 0 to 100
    Brightness {
        /// Brightness, 0 to 100
        level: u8,
    },

    /// Run a lighting effect: static, breathing, spectrum, wave or off
    ///
    /// On Apex Pro keyboards that take lighting key by key, ssgg draws the effect itself, 25 times a second, until
    /// you press Ctrl-C (EXPERIMENTAL). On other keyboards the effect is saved, and the daemon plays it.
    Effect {
        /// Effect name: static, breathing, spectrum, wave, off
        name: String,

        /// Effect speed (0.1 - 5.0)
        #[arg(short, long, default_value = "1.0")]
        speed: f32,
    },

    /// Turn all the lights off
    Off,

    /// Colour single keys (needs a keyboard with a known key map)
    Perkey {
        #[command(subcommand)]
        action: PerKeyAction,
    },

    /// Give the lighting back to the keyboard's stored profile (Apex Pro TKL (2023))
    ///
    /// Use this after ssgg has taken over the lighting.
    Release,
}

/// The 128x40 screen of the Apex Pro TKL (2023). Showing a picture, storing it in the keyboard and handing the screen
/// back are tested on that keyboard. Pictures are stored row by row, 16 bytes per row, with the leftmost pixel in
/// the top bit.
#[derive(Subcommand)]
pub(crate) enum OledAction {
    /// Show a 128x40 picture on the keyboard screen
    ///
    /// The picture is a binary PBM (P4) file or a raw 640-byte frame.
    Show {
        file: PathBuf,
        /// Store the picture in the keyboard so it stays (the way GG does it), instead of showing it live
        #[arg(long)]
        onboard: bool,
        /// Print what would be sent and open no keyboard
        #[arg(long)]
        dry_run: bool,
    },

    /// Light a one-pixel line across the top of the screen, as a quick check
    TestPattern {
        /// Print what would be sent and open no keyboard
        #[arg(long)]
        dry_run: bool,
    },

    /// Give the screen back to the keyboard
    Reset {
        /// Print what would be sent and open no keyboard
        #[arg(long)]
        dry_run: bool,
    },

    /// [EXPERIMENTAL] Play the picture or animation saved on the desktop app's OLED page
    ///
    /// An animation plays at 10 frames a second in a loop until Ctrl-C, then the screen goes back to the keyboard.
    /// Not tested on hardware.
    Play {
        /// Frames of 640 bytes each, back to back, 1 to 600 of them (default: the file saved by the desktop app)
        #[arg(long)]
        file: Option<PathBuf>,
        /// Print the first frame as ASCII art and the frame count, and open no keyboard
        #[arg(long)]
        dry_run: bool,
    },

    /// [EXPERIMENTAL] Show CPU, GPU, memory and temperature on the keyboard screen
    ///
    /// Runs until Ctrl-C, then gives the screen back. Not tested on hardware. A reading that is missing shows as
    /// N/A (on Windows the CPU temperature needs the LibreHardwareMonitor app).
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
        /// Print the page (every page with `--page auto`) as ASCII art, with the readings, and open no keyboard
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

/// Key bindings of the Apex Pro TKL (2023) that apply right away. Tested from ssgg on that keyboard on Windows, not
/// on Linux. GG itself changes a binding by rewriting the stored profile instead. It is not known whether a change
/// survives unplugging, so `set` and `reset` need `--yes`.
#[derive(Subcommand)]
pub(crate) enum KeymapAction {
    /// Print what every key does on one layer, one line per key
    Read {
        /// base, meta (while the SteelSeries key is held) or second (the second actuation point of the analog keys)
        #[arg(long, default_value = "base", value_parser = parse_layer)]
        layer: MappingLayer,
    },

    /// Change what keys do (needs --yes)
    ///
    /// Reads the layer, merges your changes, writes it back and reads it again to compare. Nothing is sent when
    /// the first read fails. It is not known yet whether the change survives unplugging, so it needs --yes.
    Set {
        /// KEY=ACTION, e.g. CAPSLOCK=key:ESC or 0x39=key:0x29. KEY is a key name or 0x<usage>. ACTION is
        /// key:<name|0xUSAGE>, unbound, mouse:<1-8>, wheel:up|down, pan:left|right, consumer:<hex>, meta, cpi or
        /// raw:<function>:<kc0>,<kc1>,<kc2>,<kc3> (hex). macro:<index> and external:<hex> are refused: ssgg does not
        /// send the macro data that GG sends after a change
        #[arg(required = true, value_name = "KEY=ACTION")]
        keys: Vec<String>,
        /// base, meta or second. Warning for meta: GG sends one more command after a meta change, which ssgg does
        /// not, so meta bindings may not take effect
        #[arg(long, default_value = "base", value_parser = parse_layer)]
        layer: MappingLayer,
        /// Confirm the change (it is not known whether it survives unplugging)
        #[arg(long)]
        yes: bool,
        /// Print what would be sent and open no keyboard
        #[arg(long)]
        dry_run: bool,
    },

    /// Put a layer back to its plain state (needs --yes)
    ///
    /// Base keys go back to sending their own key; the meta and second layers are cleared. The number of entries
    /// that would change is printed first, and nothing is sent if that read fails. It is not known yet whether the
    /// change survives unplugging, so it needs --yes.
    Reset {
        #[arg(long, default_value = "base", value_parser = parse_layer)]
        layer: MappingLayer,
        /// Confirm the change (it is not known whether it survives unplugging)
        #[arg(long)]
        yes: bool,
        /// Print what would be sent and open no keyboard
        #[arg(long)]
        dry_run: bool,
    },

    /// Save the macro data stored in the keyboard to a file (read only)
    Macros {
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
    },
}

/// Queries and settings of the Apex Pro TKL (2023). The info query is tested; setting the meta key and the region
/// are not.
#[derive(Subcommand)]
pub(crate) enum DeviceAction {
    /// Print the firmware version, key layout and region
    Info,

    /// [EXPERIMENTAL] Choose which key acts as the SteelSeries (meta) key
    MetaKey {
        /// A key name or 0x<usage>
        key: String,
        /// Print what would be sent and open no keyboard
        #[arg(long)]
        dry_run: bool,
    },

    /// [EXPERIMENTAL] Change the keyboard's region (needs --yes)
    ///
    /// This is permanent: it writes to the keyboard's flash memory. Nothing is written if the keyboard already
    /// reports that region. Region ids: 1 us, 3 uk, 4 germany, 6 france, 10 nordic, 13 japan, 20 turkish.
    Region {
        id: u8,
        /// Confirm the permanent change
        #[arg(long)]
        yes: bool,
        /// Print what would be sent and open no keyboard
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Subcommand)]
pub(crate) enum HeadsetAction {
    /// Show battery, connection, charging and ChatMix (the game and chat balance)
    Status,

    /// Set sidetone, how loudly you hear your own voice (0-100)
    ///
    /// The value is mapped onto the headset's own steps: 4 on most models, 11 on the Nova 5 family.
    Sidetone {
        /// Sidetone level
        level: u8,

        /// Save it in the config file; the daemon sets it again whenever the headset turns on
        #[arg(long)]
        persistent: bool,
    },

    /// Turn the headset off after this many idle minutes (0 = never)
    AutoOff {
        /// Minutes
        minutes: u8,

        /// Save it in the config file; the daemon sets it again whenever the headset turns on
        #[arg(long)]
        persistent: bool,
    },

    /// Set the microphone volume (0-100)
    ///
    /// The value is mapped onto the headset's own steps: 8 on the Nova 7, 7 on the Arctis 7+, 10 on the Nova Pro and
    /// 16 on the Nova 5 family.
    MicVolume {
        /// Microphone volume
        level: u8,

        /// Save it in the config file; the daemon sets it again whenever the headset turns on
        #[arg(long)]
        persistent: bool,
    },
}

#[derive(Subcommand)]
pub(crate) enum MouseAction {
    /// Show the battery level of a wireless mouse
    Status,

    /// Set the DPI (pointer speed), or up to 5 steps for the DPI button
    ///
    /// The range and step depend on the model, for example 100 to 18000 in steps of 100. EXPERIMENTAL except on the
    /// wired Rival 3 Gen 2 and the Rival 600. Several steps work on the Rival 3 Gen 2 only (tested with 2 and 4
    /// steps). On the Rival 600, one value sets DPI preset 1 unless you pass --preset.
    ///
    /// A mouse that may keep a DPI change after unplugging needs --yes: the wired Rival 3 Gen 2 keeps it and
    /// replaces the steps it had, which cannot be read back first. The Rival 600 needs no --yes: it forgets the
    /// change after unplugging unless you run `ssgg mouse save`.
    Dpi {
        /// DPI value, or one value per step (at most 5). One value replaces any steps set before (seen on the wired
        /// Rival 3 Gen 2); on a Rival 600 it sets DPI preset 1 unless --preset is given
        #[arg(value_name = "DPI", required = true, num_args = 1..=5)]
        values: Vec<u16>,

        /// Step the mouse starts on, counting from 1
        #[arg(long, value_name = "N", default_value_t = 1)]
        active: u8,

        /// Set only this DPI preset, counting from 1, on a mouse whose DPI button switches between presets (Rival
        /// 600: 1 or 2, both tested). Without it, one value sets preset 1 there
        #[arg(long, value_name = "N", conflicts_with = "active")]
        preset: Option<u8>,

        /// Confirm a change the mouse may keep with no save command (the wired Rival 3 Gen 2 does; other models of
        /// its family are not tested). The steps it replaces cannot be read back first. Not needed on a Rival 600
        #[arg(long)]
        yes: bool,
    },

    /// Set the polling rate inside the mouse: 125, 250, 500 or 1000 Hz
    ///
    /// This is not the `pollrate` command, which changes how often Linux asks for input. EXPERIMENTAL except 125 and
    /// 1000 Hz on the wired Rival 3 Gen 2 and all four rates on the Rival 600.
    PollRate {
        /// Rate in Hz: 125, 250, 500 or 1000
        hz: u16,
    },

    /// Set the mouse lights to one colour, all of them or one with --zone
    ///
    /// EXPERIMENTAL except on the wired Rival 3 Gen 2, and on the Rival 600 for all lights and each light alone.
    Color {
        /// Colour name or hex code (e.g. red, FF8800)
        color: String,

        /// Only this light, counting from 1 up to the model's light count (Rival 3 Gen 2: 1 front, 2 middle, 3 rear;
        /// Rival 600: 1 wheel, 2 logo, then the left and right strips: 3/4 top, 5/6 middle, 7/8 bottom)
        #[arg(long, value_name = "N")]
        zone: Option<u8>,
    },

    /// Show the model, USB ID and firmware version of a wired mouse (changes nothing)
    ///
    /// Works on wired mice that have no wireless mode. EXPERIMENTAL except on the Rival 3 Gen 2.
    Info {
        /// Also read the polling rate back from the mouse (EXPERIMENTAL except 1000 and 125 Hz on a Rival 3 Gen 2)
        #[arg(long)]
        poll_rate: bool,
    },

    /// Store the mouse's running settings in the mouse, so they survive unplugging (Rival 600 only)
    ///
    /// Tested on the Rival 600 for DPI presets 1 and 2, polling rates 500 and 1000 Hz, one colour on all lights and
    /// colours per light. A saved colour replaces the lighting effect set in GG. EXPERIMENTAL on the Rival 600 Dota 2
    /// Edition. Needs --yes.
    Save {
        /// Confirm the write to the mouse's memory
        #[arg(long)]
        yes: bool,
    },
}

/// Key depth settings of the Apex Pro TKL (2023). Only `set` on the first layer is tested; the other layers and
/// commands are EXPERIMENTAL, and whether any change survives unplugging is not known. Each one sets every analog
/// key.
#[derive(Subcommand)]
pub(crate) enum ActuationAction {
    /// Set how deep every key goes before it triggers, 0.1 to 4.0 mm (Apex Pro TKL (2023))
    Set {
        /// Depth in millimetres (0.1 to 4.0, e.g. 1.2, 2.5, 3.6)
        mm: f32,
        /// Set the second actuation layer instead
        #[arg(long)]
        second: bool,
        /// Print what would be sent and open no keyboard
        #[arg(long)]
        dry_run: bool,
    },

    /// Set the trigger depth in tenths of a millimetre (4 = 0.4 mm, 25 = 2.5 mm)
    SetValue {
        /// Depth in tenths of a millimetre (1-40)
        value: u8,
        /// Set the second actuation layer instead
        #[arg(long)]
        second: bool,
        /// Print what would be sent and open no keyboard
        #[arg(long)]
        dry_run: bool,
    },

    /// Set the trigger depth of single keys, e.g. `set-key W=1.0 A=2.0` (Apex Pro TKL (2023))
    ///
    /// The other keys keep the values ssgg last sent, so run `set <mm>` once first. Changes made in GG since then are
    /// not seen.
    SetKey {
        /// KEY=MM pairs (key names as in `rgb perkey`; mm 0.1-4.0)
        #[arg(required = true)]
        keys: Vec<String>,
        /// Set the second actuation layer instead
        #[arg(long)]
        second: bool,
        /// Print what would be sent and open no keyboard
        #[arg(long)]
        dry_run: bool,
    },

    /// Switch the second actuation layer off (Apex Pro TKL (2023))
    ClearSecond {
        /// Print what would be sent and open no keyboard
        #[arg(long)]
        dry_run: bool,
    },

    /// Set what happens when you let go of a key, for every analog key (Apex Pro TKL (2023))
    ///
    /// 0 is off. In GG's own profiles, 2 and 3 showed up as Rapid Trigger and Key Guard. What 4 does is not known.
    ReleaseMode {
        #[arg(value_parser = clap::builder::PossibleValuesParser::new(["0", "2", "3", "4"]))]
        mode: String,
        /// Print what would be sent and open no keyboard
        #[arg(long)]
        dry_run: bool,
    },

    /// Set Rapid Trigger sensitivity for every key, 1-40 in tenths of a millimetre (Apex Pro TKL (2023))
    ///
    /// Rapid Trigger releases a key as soon as you start lifting it, and presses it again as soon as you push down.
    /// A low number reacts to the smallest movement.
    RapidTrigger {
        sensitivity: u8,
        /// Print what would be sent and open no keyboard
        #[arg(long)]
        dry_run: bool,
    },

    /// Turn Rapid Tap on or off (Apex Pro TKL (2023))
    RapidTap {
        #[arg(value_parser = clap::builder::PossibleValuesParser::new(["on", "off"]))]
        state: String,
        /// Print what would be sent and open no keyboard
        #[arg(long)]
        dry_run: bool,
    },

    /// Replace the Rapid Tap key pairs; with none given, clear them (Apex Pro TKL (2023))
    RapidTapPairs {
        /// Up to 5 pairs as hex key codes KEY1:KEY2[:MODE[:both]], e.g. 04:07 or 04:07:1:both (mode 0 last input, 1 key 1 wins, 2 key 2 wins, 3 neutral; the mode names come from GG's app and are not read back)
        #[arg(value_parser = parse_rapid_tap_pair)]
        pairs: Vec<RapidTapPair>,
        /// Print what would be sent and open no keyboard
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
    /// Set one key to a colour
    SetKey {
        /// Key name (e.g. A, Enter, Space, F1), upper or lower case
        key: String,
        /// Colour as a hex code (e.g. FF0000) or a name (red, green, blue, etc.)
        color: String,
    },

    /// Set several keys to colours
    SetKeys {
        /// Key and colour pairs as "key:colour,key:colour" (e.g. "A:red,S:green,D:blue")
        keys: String,
    },

    /// Set a run of keys to one colour, by key code
    SetRegion {
        /// Key code to start at (0x00-0xFF, or decimal)
        #[arg(value_parser = parse_byte)]
        start_hid: u8,
        /// How many keys to set
        count: u8,
        /// Colour as a hex code (e.g. FF0000) or a name (red, green, blue, etc.)
        color: String,
    },

    /// Turn all keys off (set them to black)
    Clear,

    /// Light one key by its key code, to test it
    TestMatrix {
        /// Key code (0x00-0xFF, or decimal)
        #[arg(value_parser = parse_byte)]
        hid_code: u8,
        /// Colour as a hex code (e.g. FF0000) or a name (red, green, blue, etc.)
        color: String,
    },

    /// Show a test pattern across the keyboard
    TestPattern {
        /// Pattern name: rainbow, checkerboard, wave, test
        pattern: String,
    },

    /// Show the key map this keyboard uses
    ShowMapping,

    /// Show whether this keyboard supports single-key colours
    Status,
}

#[derive(Subcommand)]
pub(crate) enum ProfileAction {
    /// List your profiles
    List,

    /// Apply a saved profile
    Load {
        /// Profile name
        name: String,
    },

    /// Save the current settings as a profile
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
    /// Take over the keyboard and apply the `[remap]` keys from config.toml
    ///
    /// Runs until you press Ctrl-C, or hold both Ctrl and both Shift keys for 2 seconds.
    Run,

    /// Check the keys set in config.toml and print them
    List,
}

#[cfg(feature = "audio")]
#[derive(Subcommand)]
pub(crate) enum AudioAction {
    /// Show the mixer's volumes and mutes
    Status,

    /// Set the volume of a channel
    Volume {
        /// Channel: master, game, chat, media, aux, mic
        channel: String,

        /// Volume (0-100)
        level: u8,
    },

    /// Mute or unmute a channel
    Mute {
        /// Channel: master, game, chat, media, aux, mic
        channel: String,

        /// true to mute, false to unmute; leave it out to switch
        #[arg(short, long)]
        state: Option<bool>,
    },

    /// Set the balance between game and chat sound
    ChatMix {
        /// Balance (-100 = game only, 0 = even, 100 = chat only)
        balance: i8,
    },
}

#[cfg(feature = "sonar")]
#[derive(Subcommand)]
pub(crate) enum SonarAction {
    /// Show Sonar's state and volumes
    Status,

    /// Find the port that Sonar's API listens on
    Discover,

    /// List Sonar's audio devices
    Devices,

    /// Show the mode Sonar is in (classic or streamer)
    Mode,

    /// Set the volume of a channel (classic mode)
    Volume {
        /// Channel: master, game, chat, media, aux
        channel: String,

        /// Volume (0-100)
        level: u8,
    },

    /// Show the chat mix settings
    ChatMix,

    /// Set the volumes of streamer mode
    Streamer {
        #[command(subcommand)]
        action: StreamerAction,
    },

    /// Show all of Sonar's configurations
    Configs,
}

#[cfg(feature = "sonar")]
#[derive(Subcommand)]
pub(crate) enum StreamerAction {
    /// Set the volume you hear for a channel
    Monitoring {
        /// Channel: master, game, chat
        channel: String,

        /// Volume (0-100)
        level: u8,
    },

    /// Set the volume your stream gets for a channel
    Streaming {
        /// Channel: master, game, chat
        channel: String,

        /// Volume (0-100)
        level: u8,
    },
}

#[derive(Subcommand)]
pub(crate) enum PollrateAction {
    /// Set how often Linux asks the mouse for input
    Mouse {
        /// Polling rate in Hz (125, 250, 500, 1000, 2000, 4000). Rates above 1000 cannot be set through the Linux
        /// kernel setting
        rate: u32,

        /// Save it in the config file and apply it when the daemon starts. On Linux this also writes
        /// /etc/modprobe.d/ssgg-usbhid.conf, so the kernel uses the saved rates (EXPERIMENTAL, untested)
        #[arg(long)]
        persistent: bool,

        /// Linux: reconnect every SteelSeries USB interface in software, so the new rate applies at once. The device
        /// vanishes for a moment, so the daemon and `remap run` lose it (EXPERIMENTAL, untested)
        #[arg(long)]
        rebind: bool,
    },

    /// Set how often Linux asks the keyboard for input
    Keyboard {
        /// Polling rate in Hz (125, 250, 500, 1000, 2000, 4000). Rates above 1000 cannot be set through the Linux
        /// kernel setting
        rate: u32,

        /// Save it in the config file and apply it when the daemon starts. On Linux this also writes
        /// /etc/modprobe.d/ssgg-usbhid.conf, so the kernel uses the saved rates (EXPERIMENTAL, untested)
        #[arg(long)]
        persistent: bool,

        /// Linux: reconnect every SteelSeries USB interface in software, so the new rate applies at once. The device
        /// vanishes for a moment, so the daemon and `remap run` lose it (EXPERIMENTAL, untested)
        #[arg(long)]
        rebind: bool,
    },

    /// Show the current polling rates
    Status,
}

#[derive(Subcommand)]
pub(crate) enum PerformanceAction {
    /// Show lighting speed statistics
    Stats {
        /// Keep updating every N seconds
        #[arg(short, long)]
        monitor: Option<u64>,

        /// Save the statistics to a file
        #[arg(short, long)]
        output: Option<String>,

        /// Print as JSON
        #[arg(long)]
        json: bool,
    },

    /// Turn the lighting speed-ups on
    Enable,

    /// Turn the lighting speed-ups off
    Disable,

    /// Clear the lighting caches
    Cleanup,

    /// Measure lighting speed
    Benchmark {
        /// Seconds to run
        #[arg(short, long, default_value = "10")]
        duration: u64,

        /// Save the results to a file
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
