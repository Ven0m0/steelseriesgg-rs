//! `[EXPERIMENTAL]` The journal of a `slot-edit` write: one directory per write with what was on the board before
//! (`original.bin`), what was written (`image.bin`), the slot the keyboard runs (`active.bin`), every read-back
//! (`readback-N.bin`) and `record.json`. `slot-verify` and `slot-load` use it as proof: a slot is made to run only
//! when it is the written slot, read back verified and still equal to `image.bin`, or the running slot, still equal
//! to `active.bin`. The idea follows OpenGG's canary workflow on the `0x1640`; none of it is replayed from `ssgg` on
//! hardware. The proof compares bytes with the saved files; no hash is used.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use steelseries_gg::config::Config;
use steelseries_gg::fs_utils::secure_write;
use steelseries_gg::{Error, Result};

/// The `format` of `record.json`.
pub(crate) const FORMAT: &str = "ssgg-slot-journal/1";

/// `record.json`. Slot numbers are GG's config numbers, 1-5.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Record {
    pub(crate) format: String,
    pub(crate) product_id: u16,
    pub(crate) firmware: String,
    pub(crate) slot: u8,
    pub(crate) active: u8,
    /// `identity` (the slot rewritten as read) or `edit`.
    pub(crate) change: String,
    /// Offsets in the region of the fields the write changes.
    pub(crate) changed_offsets: Vec<usize>,
    pub(crate) events: Vec<String>,
    /// Two read-backs in a row equal `image.bin`.
    pub(crate) verified: bool,
}

pub(crate) struct Journal {
    dir: PathBuf,
    pub(crate) record: Record,
}

fn io_error(what: &str, path: &Path, e: &std::io::Error) -> Error {
    Error::Other(format!("{what} {}: {e}", path.display()))
}

impl Journal {
    /// `<data dir>/slot-journal`.
    pub(crate) fn base_dir() -> Result<PathBuf> {
        Ok(Config::data_dir()
            .ok_or_else(|| Error::Other("no data directory for the slot journal".to_string()))?
            .join("slot-journal"))
    }

    /// Creates `<base>/<UTC stamp>-slot<N>/` and writes the three images and the record into it. Never reuses a
    /// directory.
    pub(crate) fn create(base: &Path, record: Record, original: &[u8], image: &[u8], active: &[u8]) -> Result<Self> {
        let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%SZ");
        let dir = base.join(format!("{stamp}-slot{}", record.slot));
        std::fs::create_dir_all(base).map_err(|e| io_error("create", base, &e))?;
        std::fs::create_dir(&dir).map_err(|e| io_error("create", &dir, &e))?;
        let journal = Self { dir, record };
        journal.write("original.bin", original)?;
        journal.write("image.bin", image)?;
        journal.write("active.bin", active)?;
        journal.flush()?;
        Ok(journal)
    }

    pub(crate) fn load(dir: &Path) -> Result<Self> {
        let path = dir.join("record.json");
        let text = std::fs::read_to_string(&path).map_err(|e| io_error("read", &path, &e))?;
        let record: Record =
            serde_json::from_str(&text).map_err(|e| Error::Other(format!("{}: {e}", path.display())))?;
        if record.format != FORMAT {
            return Err(Error::InvalidConfig(format!(
                "{}: format {:?}, expected {FORMAT:?}",
                path.display(),
                record.format
            )));
        }
        // The numbers are subtracted from later on: a hand-edited 0 must not wrap.
        if !(1..=5).contains(&record.slot) || !(1..=5).contains(&record.active) || record.slot == record.active {
            return Err(Error::InvalidConfig(format!(
                "{}: slot {} and active {} are not two different configs 1-5",
                path.display(),
                record.slot,
                record.active
            )));
        }
        Ok(Self {
            dir: dir.to_path_buf(),
            record,
        })
    }

    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    pub(crate) fn file(&self, name: &str) -> Result<Vec<u8>> {
        let path = self.dir.join(name);
        std::fs::read(&path).map_err(|e| io_error("read", &path, &e))
    }

    fn write(&self, name: &str, bytes: &[u8]) -> Result<()> {
        secure_write(self.dir.join(name), bytes)
    }

    fn flush(&self) -> Result<()> {
        let json = serde_json::to_vec_pretty(&self.record)?;
        self.write("record.json", &json)
    }

    pub(crate) fn event(&mut self, text: &str) -> Result<()> {
        self.record
            .events
            .push(format!("{} {text}", chrono::Utc::now().to_rfc3339()));
        self.flush()
    }

    pub(crate) fn save_readback(&self, n: usize, bytes: &[u8]) -> Result<()> {
        self.write(&format!("readback-{n}.bin"), bytes)
    }

    pub(crate) fn set_verified(&mut self) -> Result<()> {
        self.record.verified = true;
        self.event("verified: two read-backs in a row equal image.bin")
    }

    /// The journal must belong to this keyboard and firmware.
    pub(crate) fn check_keyboard(&self, product_id: u16, firmware: &str) -> Result<()> {
        if self.record.product_id != product_id || self.record.firmware != firmware {
            return Err(Error::InvalidConfig(format!(
                "the journal {} is for {:04x} firmware {}, not {product_id:04x} firmware {firmware}; nothing was sent",
                self.dir.display(),
                self.record.product_id,
                self.record.firmware
            )));
        }
        Ok(())
    }
}

/// What made a deploy allowed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Proof {
    /// The written slot, verified, still equal to `image.bin`.
    Canary,
    /// The running slot, still equal to `active.bin`.
    Active,
}

/// May the keyboard be told to run `slot` (0-based), whose current bytes are `current`? Yes only for the journal's
/// written slot when it is verified and equal to `image`, or for the running slot when equal to `active`.
pub(crate) fn deploy_proof(record: &Record, image: &[u8], active: &[u8], slot: u8, current: &[u8]) -> Result<Proof> {
    let config = slot + 1;
    if config == record.slot {
        if !record.verified {
            return Err(Error::InvalidConfig(format!(
                "config {config} was written but never verified; run slot-verify first. Nothing was sent"
            )));
        }
        if current != image {
            return Err(Error::InvalidConfig(format!(
                "config {config} no longer equals the image the journal wrote; nothing was sent"
            )));
        }
        Ok(Proof::Canary)
    } else if config == record.active {
        if current != active {
            return Err(Error::InvalidConfig(format!(
                "config {config} no longer equals the running slot the journal saved; nothing was sent"
            )));
        }
        Ok(Proof::Active)
    } else {
        Err(Error::InvalidConfig(format!(
            "the journal covers config {} (written) and config {} (running), not config {config}; nothing was sent",
            record.slot, record.active
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> Record {
        Record {
            format: FORMAT.to_string(),
            product_id: 0x1640,
            firmware: "4.16.8".to_string(),
            slot: 2,
            active: 1,
            change: "identity".to_string(),
            changed_offsets: vec![],
            events: vec![],
            verified: false,
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ssgg-slot-journal-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_journal_round_trips_through_its_directory() {
        let base = scratch("roundtrip");
        let mut journal = Journal::create(&base, record(), b"original", b"image", b"active").unwrap();
        journal.save_readback(1, b"image").unwrap();
        journal.event("wrote").unwrap();
        journal.set_verified().unwrap();
        let loaded = Journal::load(journal.dir()).unwrap();
        assert_eq!(loaded.record, journal.record);
        assert!(loaded.record.verified);
        assert_eq!(loaded.record.events.len(), 2);
        assert_eq!(loaded.file("original.bin").unwrap(), b"original");
        assert_eq!(loaded.file("image.bin").unwrap(), b"image");
        assert_eq!(loaded.file("active.bin").unwrap(), b"active");
        assert_eq!(loaded.file("readback-1.bin").unwrap(), b"image");
        assert!(loaded.dir().file_name().unwrap().to_string_lossy().ends_with("-slot2"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_foreign_or_missing_record_is_refused() {
        let base = scratch("foreign");
        std::fs::create_dir_all(&base).unwrap();
        assert!(Journal::load(&base).is_err(), "no record.json");
        let foreign = Record {
            format: "other/9".to_string(),
            ..record()
        };
        std::fs::write(base.join("record.json"), serde_json::to_vec(&foreign).unwrap()).unwrap();
        assert!(Journal::load(&base).is_err(), "unknown format");
        for (slot, active) in [(0, 1), (2, 0), (6, 1), (2, 2)] {
            let bad = Record {
                slot,
                active,
                ..record()
            };
            std::fs::write(base.join("record.json"), serde_json::to_vec(&bad).unwrap()).unwrap();
            assert!(Journal::load(&base).is_err(), "slot {slot} active {active}");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_journal_belongs_to_one_keyboard_and_firmware() {
        let base = scratch("keyboard");
        let journal = Journal::create(&base, record(), b"o", b"i", b"a").unwrap();
        assert!(journal.check_keyboard(0x1640, "4.16.8").is_ok());
        assert!(journal.check_keyboard(0x1640, "4.16.9").is_err());
        assert!(journal.check_keyboard(0x1628, "4.16.8").is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_deploy_needs_a_verified_canary_or_the_unchanged_running_slot() {
        let verified = Record {
            verified: true,
            ..record()
        };
        // Config 2 is the canary, config 1 the running slot.
        assert_eq!(
            deploy_proof(&verified, b"image", b"active", 1, b"image").unwrap(),
            Proof::Canary
        );
        assert_eq!(
            deploy_proof(&verified, b"image", b"active", 0, b"active").unwrap(),
            Proof::Active
        );
        assert!(
            deploy_proof(&record(), b"image", b"active", 1, b"image").is_err(),
            "canary not verified"
        );
        assert!(
            deploy_proof(&verified, b"image", b"active", 1, b"other").is_err(),
            "canary changed"
        );
        assert!(
            deploy_proof(&verified, b"image", b"active", 0, b"image").is_err(),
            "running slot changed"
        );
        assert!(
            deploy_proof(&verified, b"image", b"active", 2, b"image").is_err(),
            "a slot the journal does not cover"
        );
        assert!(deploy_proof(&verified, b"image", b"active", 4, b"active").is_err());
    }
}
