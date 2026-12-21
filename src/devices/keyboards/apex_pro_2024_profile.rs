//! `[EXPERIMENTAL]` The on-board profile slot of the Apex Pro (2024) `0x1640` (schema `0x000F`) and the planner of
//! `ssgg onboard slot-edit`.
//!
//! A slot is a 40,960-byte region read and written with the legacy transfer
//! ([`legacy_transfer`](super::legacy_transfer)). Its payload starts at byte 0 (schema word `u16 LE`) and is
//! [`PAYLOAD_LEN`] bytes long, the last four the checksum ([`profile_checksum`](super::apex_pro_tkl_2023_profile)
//! over `data[..0x310C]`, `u32 LE` at `0x310C`). The firmware loads a slot whose schema and checksum match as it is,
//! so the planner edits only bytes it read and the write sends the region back as read, tail included.
//!
//! Offsets, the key-slot table and the actuation steps are from the OpenGG fork (73a99390:
//! `apex_pro/gen3/schema_f.rs`, `apex_pro/gen3/editor.rs`, `protocol/macho/key_tables.rs`), which checked them
//! against GG captures on the `0x1640` (fw 4.16.8, Windows): base remap 2026-12-05, actuation 2026-12-07, Rapid
//! Trigger 2026-12-08 written and confirmed in OpenGG; META and the second actuation point from captures only. None
//! of it has been replayed from `ssgg`.

use super::apex_7_profile::{
    ChunkRecord, OnboardWritePlan, PAYLOAD_READ_LEN, PROFILE_REGION_BYTES, compute_checksum, region_write_plan,
    schema_of, validate_profile,
};
use crate::error::{Error, Result};

/// The schema word of a `0x1640` profile.
pub const SCHEMA: u16 = 0x000F;
/// Payload bytes, checksum included.
pub const PAYLOAD_LEN: usize = 12_560;
/// Where the checksum word sits (`0x310C`); it covers every byte before it.
pub const CHECKSUM_OFFSET: usize = PAYLOAD_LEN - 4;
/// One binding entry: the function byte and four key codes.
pub const ENTRY_LEN: usize = 5;
/// The META map: one bit per HID usage (bit `hid % 8` of byte `42 + hid / 8`), set for keys with a META action.
const META_MAP: usize = 42;
/// The base binding table: one entry per key slot.
const BASE_MAPPING: usize = 85;
/// The dual-action table: one entry per analog index (not edited, only checked by a second-point change).
const DUAL_MAPPING: usize = 725;
/// The META binding table: one entry per key slot.
const META_MAPPING: usize = 1085;
/// The analog keys are slots `48..48 + 70`; the arrays below have one byte per analog index.
const ANALOG_FIRST_SLOT: usize = 48;
const ANALOG_LEN: usize = 70;
const FIRE: usize = 2375;
const RESET: usize = 2445;
const SECOND_FIRE: usize = 2517;
const SECOND_RESET: usize = 2587;
const RELEASE: usize = 2657;
/// A second actuation point that is not set.
pub const SECOND_POINT_OFF: (u8, u8) = (255, 255);
const RELEASE_OFF: u8 = 0;
const RELEASE_RAPID_TRIGGER: u8 = 2;
/// Function byte of a single normal key.
const KEY_FUNCTION: u8 = 0x51;
/// Function byte of a media (consumer) key.
const MEDIA_FUNCTION: u8 = 0x61;
/// The consumer usages GG's media keys send: next, previous, play/pause, mute, volume up, volume down.
pub const MEDIA_CODES: [u8; 6] = [0xB5, 0xB6, 0xCD, 0xE2, 0xE9, 0xEA];
/// Left Windows: GG sends its first actuation point live and never stores it in the profile (OpenGG
/// `ognistep.pcapng`), so the planner leaves it alone. Its second point and release mode are stored.
const LWIN: u8 = 0xE3;

/// Key slot -> HID usage (`0xFF` = no key), OpenGG `SLOTS_1610`, used there for `0x1610` and `0x1640`.
pub const SLOTS_1610: [u8; 128] = [
    0x29, 0x3F, 0x44, 0x49, 0x53, 0x5F, 0x59, 0x50, 0x3A, 0x40, 0x45, 0x4A, 0x54, 0x60, 0x5A, 0x52, 0x3B, 0x41, 0x46,
    0x4B, 0x55, 0x61, 0x5B, 0x51, 0x3C, 0x42, 0x47, 0x4C, 0x56, 0x5C, 0x62, 0x4F, 0x3D, 0x43, 0x48, 0x4D, 0x57, 0x5D,
    0x63, 0xFF, 0x3E, 0xFF, 0xFF, 0x4E, 0x85, 0x5E, 0x58, 0xFF, 0x35, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25,
    0x26, 0x27, 0x2D, 0x2E, 0x89, 0x2B, 0x14, 0x1A, 0x08, 0x15, 0x17, 0x1C, 0x18, 0x0C, 0x12, 0x13, 0x2F, 0x30, 0x31,
    0x39, 0x04, 0x16, 0x07, 0x09, 0x0A, 0x0B, 0x0D, 0x0E, 0x0F, 0x33, 0x34, 0x32, 0x28, 0xE1, 0x64, 0x1D, 0x1B, 0x06,
    0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0x87, 0xE5, 0xE0, 0xE3, 0xE2, 0x8B, 0x2C, 0x8A, 0x88, 0xE6, 0xE7, 0xF0,
    0xE4, 0x2A, 0xFF, 0xFF, 0xFF, 0xFF, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8,
];

/// The (fire, reset) pairs GG writes on the `0x1640` for 0.1, 0.2, ... 4.0 mm (OpenGG `GG_ACTUATION_STEPS`, from
/// the captures `ognistep`, `attuazione` and `A`). They differ from the `0x1628` table from 1.1 mm on.
pub const ACTUATION_STEPS: [(u8, u8); 40] = [
    (5, 5),
    (5, 4),
    (6, 5),
    (8, 6),
    (10, 8),
    (12, 10),
    (14, 12),
    (16, 14),
    (18, 16),
    (21, 18),
    (23, 20),
    (26, 23),
    (28, 25),
    (31, 28),
    (34, 31),
    (38, 34),
    (42, 38),
    (46, 42),
    (50, 46),
    (55, 50),
    (60, 55),
    (65, 60),
    (71, 65),
    (77, 71),
    (84, 77),
    (91, 84),
    (99, 91),
    (108, 99),
    (118, 108),
    (128, 118),
    (134, 128),
    (151, 139),
    (165, 152),
    (180, 165),
    (188, 184),
    (197, 192),
    (206, 201),
    (215, 197),
    (215, 199),
    (215, 201),
];

/// The key slot of a HID usage.
#[must_use]
pub fn slot_of(hid: u8) -> Option<usize> {
    if hid == 0xFF {
        return None;
    }
    SLOTS_1610.iter().position(|&h| h == hid)
}

/// The analog index of a key with a Hall-effect switch: its position in slots `48..118` (68 keys; slots 116 and
/// 117 are empty).
#[must_use]
pub fn analog_index(hid: u8) -> Option<usize> {
    (0..ANALOG_LEN).find(|&index| hid != 0xFF && SLOTS_1610[ANALOG_FIRST_SLOT + index] == hid)
}

/// A keyboard usage a single `51` entry may carry: `0x04..=0x73` and the modifiers `0xE0..=0xE7`.
#[must_use]
pub const fn is_normal_key(code: u8) -> bool {
    matches!(code, 0x04..=0x73 | 0xE0..=0xE7)
}

/// The step pair GG writes for `mm` (0.1 to 4.0 in steps of 0.1).
///
/// # Errors
///
/// A distance outside 0.1..=4.0 or between two steps.
pub fn step_for_mm(mm: f32) -> Result<(u8, u8)> {
    let tenths = (mm * 10.0).round();
    if !(1.0..=40.0).contains(&tenths) || (mm * 10.0 - tenths).abs() > 0.01 {
        return Err(Error::InvalidConfig(format!(
            "{mm} mm is not one of the actuation steps 0.1..4.0 mm (0.1 mm apart)"
        )));
    }
    Ok(ACTUATION_STEPS[tenths as usize - 1])
}

/// The distance in mm of a step pair, `None` for a pair that is not a step.
#[must_use]
pub fn step_mm(pair: (u8, u8)) -> Option<f32> {
    ACTUATION_STEPS
        .iter()
        .position(|&step| step == pair)
        .map(|index| (index + 1) as f32 / 10.0)
}

/// The checksum word stored in a region.
#[must_use]
pub fn stored_checksum(region: &[u8]) -> u32 {
    region
        .get(CHECKSUM_OFFSET..PAYLOAD_LEN)
        .and_then(|bytes| bytes.try_into().ok())
        .map_or(0, u32::from_le_bytes)
}

fn seal(region: &mut [u8]) {
    let crc = compute_checksum(&region[..CHECKSUM_OFFSET]);
    region[CHECKSUM_OFFSET..PAYLOAD_LEN].copy_from_slice(&crc.to_le_bytes());
}

/// A region the slot edit may work on: [`PROFILE_REGION_BYTES`] long, schema [`SCHEMA`], matching checksum.
///
/// # Errors
///
/// [`Error::Profile`] naming the first check that fails.
pub fn check_region(region: &[u8]) -> Result<()> {
    if region.len() != PROFILE_REGION_BYTES {
        return Err(Error::Profile(format!(
            "a profile region is {PROFILE_REGION_BYTES} bytes, not {}",
            region.len()
        )));
    }
    let schema = schema_of(region);
    if schema != SCHEMA {
        return Err(Error::Profile(format!(
            "the region is schema {schema:#06x}; the slot edit knows {SCHEMA:#06x} only"
        )));
    }
    let computed = compute_checksum(&region[..CHECKSUM_OFFSET]);
    let stored = stored_checksum(region);
    if computed != stored {
        return Err(Error::Profile(format!(
            "the region's checksum is {stored:08X}, its bytes give {computed:08X}"
        )));
    }
    Ok(())
}

/// Assembles a region from the chunks of a 40-pull read: every 512-byte reply lands at its own file offset.
///
/// # Errors
///
/// A read that does not cover the region exactly with full-length replies.
pub fn region_from_chunks(chunks: &[ChunkRecord]) -> Result<Vec<u8>> {
    let mut region = vec![0u8; PROFILE_REGION_BYTES];
    let mut covered = 0usize;
    for chunk in chunks {
        for (index, reply) in chunk.reads.iter().enumerate() {
            let start = chunk.file_offset as usize + index * PAYLOAD_READ_LEN;
            let end = start + PAYLOAD_READ_LEN;
            if reply.data.len() != PAYLOAD_READ_LEN || end > PROFILE_REGION_BYTES {
                return Err(Error::DeviceCommunication(format!(
                    "profile read: a reply of {} bytes for offset {start}; the region needs {PAYLOAD_READ_LEN}-byte \
                     replies inside {PROFILE_REGION_BYTES} bytes",
                    reply.data.len()
                )));
            }
            region[start..end].copy_from_slice(&reply.data);
            covered += PAYLOAD_READ_LEN;
        }
    }
    if covered != PROFILE_REGION_BYTES {
        return Err(Error::DeviceCommunication(format!(
            "profile read covered {covered} of {PROFILE_REGION_BYTES} bytes"
        )));
    }
    Ok(region)
}

/// The legacy write frames that put a checked region back into slot `slot` (0-4) as it is: 122 frames.
///
/// # Errors
///
/// A region that fails [`check_region`], or a slot out of range.
pub fn write_plan(slot: u8, region: &[u8]) -> Result<OnboardWritePlan> {
    check_region(region)?;
    region_write_plan(slot, region, PAYLOAD_LEN, stored_checksum(region))
}

/// The slot edit never touches the running slot. `slot` and `active` are 0-based; `active` comes from the user
/// (no query for it is known), so a wrong value defeats this check.
///
/// # Errors
///
/// A slot out of range, or `slot == active`.
pub fn ensure_target(slot: u8, active: u8) -> Result<()> {
    validate_profile(slot)?;
    validate_profile(active)?;
    if slot == active {
        return Err(Error::InvalidConfig(format!(
            "config {} is the one the keyboard runs: the slot edit never writes the running slot",
            slot + 1
        )));
    }
    Ok(())
}

/// What a key does while META is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetaTarget {
    /// No META action (GG clears only the function byte and keeps the code).
    Off,
    /// A normal key (HID usage).
    Key(u8),
    /// A media key, one of [`MEDIA_CODES`].
    Media(u8),
}

/// One requested change. `key` is a HID usage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SlotChange {
    /// Base layer: `key` sends the normal key `to`.
    Remap { key: u8, to: u8 },
    /// META layer.
    Meta { key: u8, target: MetaTarget },
    /// First actuation point, a step pair (see [`step_for_mm`]).
    Actuation { key: u8, point: (u8, u8) },
    /// Second actuation point, a step pair or [`SECOND_POINT_OFF`].
    Second { key: u8, point: (u8, u8) },
    /// Release mode: Rapid Trigger on (`02`) or off (`00`).
    RapidTrigger { key: u8, on: bool },
}

impl SlotChange {
    fn key(self) -> u8 {
        match self {
            Self::Remap { key, .. }
            | Self::Meta { key, .. }
            | Self::Actuation { key, .. }
            | Self::Second { key, .. }
            | Self::RapidTrigger { key, .. } => key,
        }
    }

    fn field(self) -> &'static str {
        match self {
            Self::Remap { .. } => "binding",
            Self::Meta { .. } => "META binding",
            Self::Actuation { .. } => "actuation",
            Self::Second { .. } => "second actuation",
            Self::RapidTrigger { .. } => "Rapid Trigger",
        }
    }
}

/// One field a plan changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanEntry {
    pub key: u8,
    pub field: &'static str,
    pub offset: usize,
    pub old: Vec<u8>,
    pub new: Vec<u8>,
}

impl PlanEntry {
    /// One line for the plan printout.
    #[must_use]
    pub fn line(&self) -> String {
        let side = |bytes: &[u8]| {
            let hex = bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ");
            match bytes {
                [fire, reset] if (*fire, *reset) == SECOND_POINT_OFF => format!("{hex} (off)"),
                [fire, reset] => step_mm((*fire, *reset)).map_or(hex.clone(), |mm| format!("{hex} ({mm:.1} mm)")),
                _ => hex,
            }
        };
        format!(
            "key 0x{:02X} {}: {} -> {} (offset {})",
            self.key,
            self.field,
            side(&self.old),
            side(&self.new),
            self.offset
        )
    }
}

/// A checked edit: the image to write and the fields it changes.
#[derive(Debug, Clone)]
pub struct SlotEditPlan {
    pub image: Vec<u8>,
    pub entries: Vec<PlanEntry>,
}

fn entry(region: &[u8], offset: usize) -> [u8; ENTRY_LEN] {
    let mut bytes = [0u8; ENTRY_LEN];
    bytes.copy_from_slice(&region[offset..offset + ENTRY_LEN]);
    bytes
}

/// A META or dual entry the planner may rewrite: empty, a single normal key, or a media key (GG's `62` actions
/// are left alone).
fn small_entry_editable(entry: &[u8; ENTRY_LEN]) -> bool {
    match entry[0] {
        0x00 => true,
        KEY_FUNCTION => is_normal_key(entry[1]) && entry[2..] == [0, 0, 0],
        MEDIA_FUNCTION => MEDIA_CODES.contains(&entry[1]) && entry[2..] == [0, 0, 0],
        _ => false,
    }
}

fn normal_key_slot(key: u8) -> Result<usize> {
    if !is_normal_key(key) {
        return Err(Error::InvalidConfig(format!(
            "0x{key:02X} is not a normal key (04..73, E0..E7): its bindings are left alone"
        )));
    }
    slot_of(key).ok_or_else(|| Error::InvalidConfig(format!("key 0x{key:02X} has no slot on this keyboard")))
}

fn analog(key: u8) -> Result<usize> {
    analog_index(key).ok_or_else(|| Error::InvalidConfig(format!("key 0x{key:02X} has no analog switch")))
}

fn check_point(key: u8, point: (u8, u8), allow_off: bool) -> Result<()> {
    if ACTUATION_STEPS.contains(&point) || allow_off && point == SECOND_POINT_OFF {
        return Ok(());
    }
    Err(Error::InvalidConfig(format!(
        "key 0x{key:02X}: {}/{} is not one of GG's actuation steps",
        point.0, point.1
    )))
}

/// One field's offset, its old and new bytes, and the `(offset, value)` writes the field admits.
type FieldEdit = (usize, Vec<u8>, Vec<u8>, Vec<(usize, u8)>);

/// Applies `changes` to a copy of `original` (a region as read) and reseals its checksum. Admitted are only: the
/// code byte of a base entry `51 xx 00 00 00` of a normal key, a META entry (empty, `51 <normal>` or
/// `61 <media>`) and its bit in the META map, the fire/reset pair of an analog key (not LWin), the second
/// fire/reset pair (LWin included), and a release mode `00`/`02`. Any other changed byte refuses the plan.
///
/// # Errors
///
/// A region that fails [`check_region`], a key asked for twice in one field, a change outside the admitted shapes,
/// or a request that changes nothing.
pub fn plan_slot_edit(original: &[u8], changes: &[SlotChange]) -> Result<SlotEditPlan> {
    check_region(original)?;
    let mut image = original.to_vec();
    let mut entries = Vec::new();
    let mut admitted: Vec<usize> = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for &change in changes {
        let key = change.key();
        if !seen.insert((change.field(), key)) {
            return Err(Error::InvalidConfig(format!(
                "the {} of key 0x{key:02X} is asked for twice",
                change.field()
            )));
        }
        // A META map bit that flips gets its own plan line, so a flip with an unchanged entry is still shown.
        let mut map_flip = None;
        // Each arm returns the field's offset, its old and new bytes, and the (offset, value) writes it admits.
        let (offset, old, new, writes): FieldEdit = match change {
            SlotChange::Remap { to, .. } => {
                let offset = BASE_MAPPING + ENTRY_LEN * normal_key_slot(key)?;
                let before = entry(original, offset);
                if before[0] != KEY_FUNCTION || !is_normal_key(before[1]) || before[2..] != [0, 0, 0] {
                    return Err(Error::InvalidConfig(format!(
                        "key 0x{key:02X} holds the binding {before:02x?}: only a single normal key (51 xx 00 00 00) \
                         is rewritten"
                    )));
                }
                if !is_normal_key(to) {
                    return Err(Error::InvalidConfig(format!(
                        "0x{to:02X} is not a normal key (04..73, E0..E7)"
                    )));
                }
                (
                    offset,
                    before.to_vec(),
                    vec![KEY_FUNCTION, to, 0, 0, 0],
                    vec![(offset + 1, to)],
                )
            }
            SlotChange::Meta { target, .. } => {
                let offset = META_MAPPING + ENTRY_LEN * normal_key_slot(key)?;
                let before = entry(original, offset);
                if !small_entry_editable(&before) {
                    return Err(Error::InvalidConfig(format!(
                        "key 0x{key:02X} holds the META entry {before:02x?}: only an empty entry or a single normal \
                         or media key is rewritten"
                    )));
                }
                let after = match target {
                    MetaTarget::Off => [0, before[1], before[2], before[3], before[4]],
                    MetaTarget::Key(code) if is_normal_key(code) => [KEY_FUNCTION, code, 0, 0, 0],
                    MetaTarget::Media(code) if MEDIA_CODES.contains(&code) => [MEDIA_FUNCTION, code, 0, 0, 0],
                    MetaTarget::Key(code) | MetaTarget::Media(code) => {
                        return Err(Error::InvalidConfig(format!(
                            "0x{code:02X} is not a normal key or one of GG's media keys"
                        )));
                    }
                };
                if before[0] == 0 && after[0] == 0 {
                    continue;
                }
                if after[2..] != before[2..] {
                    return Err(Error::InvalidConfig(format!(
                        "key 0x{key:02X} holds the META entry {before:02x?}: GG writes such an entry only when its \
                         last three bytes are zero"
                    )));
                }
                let bit = META_MAP + usize::from(key / 8);
                let mask = 1u8 << (key % 8);
                let map = if after[0] == 0 {
                    image[bit] & !mask
                } else {
                    image[bit] | mask
                };
                if map != image[bit] {
                    map_flip = Some(PlanEntry {
                        key,
                        field: "META map bit",
                        offset: bit,
                        old: vec![u8::from(image[bit] & mask != 0)],
                        new: vec![u8::from(map & mask != 0)],
                    });
                }
                let writes = vec![(offset, after[0]), (offset + 1, after[1]), (bit, map)];
                (offset, before.to_vec(), after.to_vec(), writes)
            }
            SlotChange::Actuation { point, .. } => {
                if key == LWIN {
                    return Err(Error::InvalidConfig(
                        "LWin: GG never stores its first actuation point in the profile, so it is left alone"
                            .to_string(),
                    ));
                }
                let index = analog(key)?;
                check_point(key, point, false)?;
                let (fire, reset) = (FIRE + index, RESET + index);
                let old = vec![original[fire], original[reset]];
                (
                    fire,
                    old,
                    vec![point.0, point.1],
                    vec![(fire, point.0), (reset, point.1)],
                )
            }
            SlotChange::Second { point, .. } => {
                let index = analog(key)?;
                check_point(key, point, true)?;
                let dual = entry(original, DUAL_MAPPING + ENTRY_LEN * index);
                if !small_entry_editable(&dual) {
                    return Err(Error::InvalidConfig(format!(
                        "key 0x{key:02X} holds the dual entry {dual:02x?}, which the slot edit leaves alone"
                    )));
                }
                if dual[0] != 0 && point == SECOND_POINT_OFF {
                    return Err(Error::InvalidConfig(format!(
                        "key 0x{key:02X} has a dual binding, which needs its second actuation point"
                    )));
                }
                let (fire, reset) = (SECOND_FIRE + index, SECOND_RESET + index);
                let old = vec![original[fire], original[reset]];
                (
                    fire,
                    old,
                    vec![point.0, point.1],
                    vec![(fire, point.0), (reset, point.1)],
                )
            }
            SlotChange::RapidTrigger { on, .. } => {
                let at = RELEASE + analog(key)?;
                let before = original[at];
                if before != RELEASE_OFF && before != RELEASE_RAPID_TRIGGER {
                    return Err(Error::InvalidConfig(format!(
                        "key 0x{key:02X} holds release mode {before}: GG only writes 0 and 2, so it is left alone"
                    )));
                }
                let after = if on { RELEASE_RAPID_TRIGGER } else { RELEASE_OFF };
                (at, vec![before], vec![after], vec![(at, after)])
            }
        };
        for (at, value) in writes {
            image[at] = value;
            admitted.push(at);
        }
        if old != new {
            entries.push(PlanEntry {
                key,
                field: change.field(),
                offset,
                old,
                new,
            });
        }
        entries.extend(map_flip);
    }

    if entries.is_empty() {
        return Err(Error::InvalidConfig(
            "every key already does what was asked: nothing to change".to_string(),
        ));
    }
    seal(&mut image);
    admitted.extend(CHECKSUM_OFFSET..PAYLOAD_LEN);
    if let Some(stray) = (0..image.len()).find(|&at| image[at] != original[at] && !admitted.contains(&at)) {
        return Err(Error::Profile(format!(
            "the planned image changes byte {stray:#06x}, which the slot edit does not admit"
        )));
    }
    check_region(&image)?;
    Ok(SlotEditPlan { image, entries })
}

#[cfg(test)]
mod tests {
    use super::super::apex_7_profile::{PROFILE_FS_BASE, ReadReply};
    use super::super::onboard::OnboardWriteFrame;
    use super::*;

    /// A synthetic region in the shape of OpenGG's test builder: schema `0x000F`, every key bound to itself, every
    /// first point at GG's default 1.8 mm, every second point off, a marker in the tail, sealed.
    fn region() -> Vec<u8> {
        let mut data = vec![0u8; PROFILE_REGION_BYTES];
        data[..2].copy_from_slice(&SCHEMA.to_le_bytes());
        for (slot, &hid) in SLOTS_1610.iter().enumerate() {
            if hid != 0xFF {
                let at = BASE_MAPPING + ENTRY_LEN * slot;
                data[at..at + ENTRY_LEN].copy_from_slice(&[KEY_FUNCTION, hid, 0, 0, 0]);
            }
        }
        for index in 0..ANALOG_LEN {
            (data[FIRE + index], data[RESET + index]) = (46, 42);
            (data[SECOND_FIRE + index], data[SECOND_RESET + index]) = SECOND_POINT_OFF;
        }
        data[0x4000] = 0xAA;
        seal(&mut data);
        data
    }

    fn changed(a: &[u8], b: &[u8]) -> Vec<usize> {
        (0..a.len()).filter(|&at| a[at] != b[at]).collect()
    }

    fn with_crc(mut offsets: Vec<usize>) -> Vec<usize> {
        offsets.extend(CHECKSUM_OFFSET..PAYLOAD_LEN);
        offsets
    }

    #[test]
    fn key_slots_and_analog_indexes() {
        assert_eq!(slot_of(0xE5), Some(103));
        assert_eq!(BASE_MAPPING + ENTRY_LEN * 103, 0x258);
        assert_eq!(analog_index(0xE5), Some(55));
        assert_eq!(slot_of(LWIN), Some(105));
        assert_eq!(analog_index(LWIN), Some(57));
        assert_eq!(analog_index(0x04), Some(29));
        assert_eq!(FIRE + 29, 2404);
        assert_eq!(analog_index(0x29), None, "Esc has no analog switch");
        assert_eq!(slot_of(0xFF), None);
        let analog_keys = (0..=u8::MAX).filter(|&hid| analog_index(hid).is_some()).count();
        assert_eq!(analog_keys, 68);
        assert_eq!(CHECKSUM_OFFSET, 0x310C);
    }

    #[test]
    fn the_step_table_is_the_0x1640_one() {
        assert_eq!(step_for_mm(1.8).ok(), Some((46, 42)));
        assert_eq!(step_for_mm(3.0).ok(), Some((128, 118)));
        assert_eq!(step_for_mm(0.1).ok(), Some((5, 5)));
        assert_eq!(step_for_mm(4.0).ok(), Some((215, 201)));
        assert!(step_for_mm(4.1).is_err());
        assert!(step_for_mm(0.0).is_err());
        assert!(step_for_mm(0.15).is_err());
        assert_eq!(step_mm((128, 118)), Some(3.0));
    }

    #[test]
    fn the_checksum_round_trips() {
        let mut data = region();
        assert!(check_region(&data).is_ok());
        data[100] ^= 1;
        assert!(check_region(&data).is_err());
        seal(&mut data);
        assert!(check_region(&data).is_ok());
        assert_eq!(stored_checksum(&data), compute_checksum(&data[..CHECKSUM_OFFSET]));
        let mut schema = region();
        schema[0] = 0x0B;
        assert!(check_region(&schema).is_err());
        assert!(check_region(&data[..PAYLOAD_LEN]).is_err());
    }

    #[test]
    fn a_remap_changes_only_the_key_code_and_the_checksum() {
        let original = region();
        let plan = plan_slot_edit(&original, &[SlotChange::Remap { key: 0xE5, to: 0x46 }]).unwrap();
        assert_eq!(changed(&original, &plan.image), with_crc(vec![0x259]));
        assert_eq!(plan.image[0x258..0x25D], [0x51, 0x46, 0, 0, 0]);
        assert_eq!(plan.image[0x4000], 0xAA, "the tail is kept");
        assert_eq!(plan.entries.len(), 1);
        assert_eq!(plan.entries[0].old, [0x51, 0xE5, 0, 0, 0]);
    }

    #[test]
    fn a_meta_binding_sets_and_clears_its_bit() {
        let original = region();
        let set = SlotChange::Meta {
            key: 0xE5,
            target: MetaTarget::Media(0xCD),
        };
        let plan = plan_slot_edit(&original, &[set]).unwrap();
        assert_eq!(changed(&original, &plan.image), with_crc(vec![70, 1600, 1601]));
        assert_eq!(plan.image[1600..1605], [0x61, 0xCD, 0, 0, 0]);
        assert_eq!(plan.image[70] & 0x20, 0x20);

        let clear = SlotChange::Meta {
            key: 0xE5,
            target: MetaTarget::Off,
        };
        let cleared = plan_slot_edit(&plan.image, &[clear]).unwrap();
        assert_eq!(changed(&plan.image, &cleared.image), with_crc(vec![70, 1600]));
        assert_eq!(cleared.image[1600..1605], [0, 0xCD, 0, 0, 0]);
        assert_eq!(cleared.image[70] & 0x20, 0);
    }

    #[test]
    fn a_meta_bit_flip_with_an_unchanged_entry_is_a_plan_line() {
        let mut original = region();
        original[1600..1605].copy_from_slice(&[0x51, 0x46, 0, 0, 0]);
        seal(&mut original);
        let set = SlotChange::Meta {
            key: 0xE5,
            target: MetaTarget::Key(0x46),
        };
        let plan = plan_slot_edit(&original, &[set]).unwrap();
        assert_eq!(changed(&original, &plan.image), with_crc(vec![70]));
        assert_eq!(
            plan.entries,
            [PlanEntry {
                key: 0xE5,
                field: "META map bit",
                offset: 70,
                old: vec![0],
                new: vec![1],
            }]
        );
    }

    #[test]
    fn actuation_second_point_and_rapid_trigger_touch_their_bytes() {
        let original = region();
        let plan = plan_slot_edit(
            &original,
            &[SlotChange::Actuation {
                key: 0x04,
                point: (128, 118),
            }],
        )
        .unwrap();
        assert_eq!(changed(&original, &plan.image), with_crc(vec![2404, 2474]));
        assert_eq!((plan.image[2404], plan.image[2474]), (0x80, 0x76));

        let plan = plan_slot_edit(
            &original,
            &[
                SlotChange::Second {
                    key: LWIN,
                    point: (46, 42),
                },
                SlotChange::RapidTrigger { key: LWIN, on: true },
            ],
        )
        .unwrap();
        assert_eq!(
            changed(&original, &plan.image),
            with_crc(vec![SECOND_FIRE + 57, SECOND_RESET + 57, RELEASE + 57])
        );
        assert_eq!(plan.image[RELEASE + 57], RELEASE_RAPID_TRIGGER);
    }

    #[test]
    fn refusals() {
        let original = region();
        let refused = |changes: &[SlotChange]| plan_slot_edit(&original, changes).is_err();
        assert!(refused(&[SlotChange::Actuation {
            key: LWIN,
            point: (46, 42)
        }]));
        assert!(refused(&[SlotChange::Actuation {
            key: 0x04,
            point: (47, 42)
        }]));
        assert!(refused(&[SlotChange::Actuation {
            key: 0x29,
            point: (46, 42)
        }]));
        assert!(refused(&[SlotChange::Remap { key: 0xE5, to: 0xF0 }]));
        assert!(refused(&[SlotChange::Remap { key: 0xF0, to: 0x04 }]));
        assert!(
            refused(&[SlotChange::Remap { key: 0xE5, to: 0xE5 }]),
            "nothing to change"
        );
        assert!(refused(&[
            SlotChange::Remap { key: 0x04, to: 0x05 },
            SlotChange::Remap { key: 0x04, to: 0x06 }
        ]));

        let mut macro_key = original.clone();
        let at = BASE_MAPPING + ENTRY_LEN * slot_of(0x04).unwrap();
        macro_key[at..at + ENTRY_LEN].copy_from_slice(&[0x62, 0x01, 0, 0, 0]);
        seal(&mut macro_key);
        assert!(plan_slot_edit(&macro_key, &[SlotChange::Remap { key: 0x04, to: 0x05 }]).is_err());

        let mut release = original.clone();
        release[RELEASE + 29] = 1;
        seal(&mut release);
        assert!(plan_slot_edit(&release, &[SlotChange::RapidTrigger { key: 0x04, on: true }]).is_err());

        let mut dual = original.clone();
        let at = DUAL_MAPPING + ENTRY_LEN * 55;
        dual[at..at + ENTRY_LEN].copy_from_slice(&[0x61, 0xE2, 0, 0, 0]);
        (dual[SECOND_FIRE + 55], dual[SECOND_RESET + 55]) = (46, 42);
        seal(&mut dual);
        let off = SlotChange::Second {
            key: 0xE5,
            point: SECOND_POINT_OFF,
        };
        assert!(
            plan_slot_edit(&dual, &[off]).is_err(),
            "a dual binding keeps its second point"
        );

        let mut bad_crc = original.clone();
        bad_crc[200] ^= 1;
        assert!(plan_slot_edit(&bad_crc, &[SlotChange::Remap { key: 0x04, to: 0x05 }]).is_err());

        assert!(ensure_target(1, 1).is_err());
        assert!(ensure_target(1, 5).is_err());
        assert!(ensure_target(1, 2).is_ok());
    }

    #[test]
    fn the_write_plan_is_122_frames_of_the_region_as_read() {
        let data = region();
        let plan = write_plan(4, &data).unwrap();
        assert_eq!(plan.frames.len(), 122);
        assert_eq!(plan.fs_id, PROFILE_FS_BASE + 4);
        assert_eq!(plan.frames[0], OnboardWriteFrame::FileOpen { fs_id: 0x0205 });
        assert_eq!(plan.frames[121], OnboardWriteFrame::Commit { profile: 4 });
        for window in 0..40 {
            let base = 1 + window * 3;
            for half in 0..2 {
                let start = window * 1024 + half * 512;
                assert_eq!(
                    plan.frames[base + half],
                    OnboardWriteFrame::BufferWrite {
                        buffer_offset: (half * 512) as u16,
                        data: data[start..start + 512].to_vec(),
                    }
                );
            }
            assert_eq!(
                plan.frames[base + 2],
                OnboardWriteFrame::Push {
                    fs_id: 0x0205,
                    file_offset: (window * 1024) as u32,
                    size: 1024,
                }
            );
        }
        let mut bad = data.clone();
        bad[10] ^= 1;
        assert!(write_plan(4, &bad).is_err());
    }

    #[test]
    fn a_region_is_assembled_from_full_replies_only() {
        let data = region();
        let reply = |bytes: &[u8]| ReadReply {
            report_id: 0x03,
            reserved: 0,
            header: false,
            offset: 0,
            size: bytes.len() as u16,
            data: bytes.to_vec(),
            all_zero: false,
            all_ff: false,
        };
        let chunks: Vec<ChunkRecord> = (0..40)
            .map(|chunk| ChunkRecord {
                index: chunk,
                fs_id: PROFILE_FS_BASE,
                file_offset: (chunk * 1024) as u32,
                ack_report_id: 0,
                ack_hex: String::new(),
                reads: (0..2)
                    .map(|half| {
                        let start = chunk * 1024 + half * 512;
                        reply(&data[start..start + 512])
                    })
                    .collect(),
            })
            .collect();
        assert_eq!(region_from_chunks(&chunks).unwrap(), data);
        let mut short = chunks.clone();
        short[3].reads[1].data.truncate(100);
        assert!(region_from_chunks(&short).is_err());
        assert!(region_from_chunks(&chunks[..39]).is_err());
    }

    fn with_entry(mut data: Vec<u8>, at: usize, bytes: [u8; ENTRY_LEN]) -> Vec<u8> {
        data[at..at + ENTRY_LEN].copy_from_slice(&bytes);
        seal(&mut data);
        data
    }

    #[test]
    fn meta_changes_that_do_nothing_or_are_not_admitted_are_refused() {
        let original = region();
        let meta = |key, target| SlotChange::Meta { key, target };
        let refused = |region: &[u8], change| plan_slot_edit(region, &[change]).is_err();

        assert!(
            refused(&original, meta(0xE5, MetaTarget::Off)),
            "an empty entry switched off is no change"
        );
        assert!(
            refused(&original, meta(0xF0, MetaTarget::Key(0x46))),
            "the key has no normal slot"
        );
        assert!(
            refused(&original, meta(0xE5, MetaTarget::Key(0xF0))),
            "not a normal key"
        );
        assert!(
            refused(&original, meta(0xE5, MetaTarget::Media(0x01))),
            "not one of GG's media keys"
        );

        let at = META_MAPPING + ENTRY_LEN * slot_of(0xE5).unwrap();
        let gg_action = with_entry(original.clone(), at, [0x62, 0x01, 0, 0, 0]);
        assert!(
            refused(&gg_action, meta(0xE5, MetaTarget::Key(0x46))),
            "a GG META action is left alone"
        );

        let tail = with_entry(original.clone(), at, [0x00, 0, 0x07, 0, 0]);
        assert!(
            refused(&tail, meta(0xE5, MetaTarget::Key(0x46))),
            "an empty entry with a non-zero tail would lose the tail"
        );
    }

    #[test]
    fn a_meta_off_next_to_a_real_change_is_skipped_without_a_plan_line() {
        let original = region();
        let plan = plan_slot_edit(
            &original,
            &[
                SlotChange::Meta {
                    key: 0xE5,
                    target: MetaTarget::Off,
                },
                SlotChange::Remap { key: 0x04, to: 0x05 },
            ],
        )
        .unwrap();
        assert_eq!(plan.entries.len(), 1);
        assert_eq!(plan.entries[0].field, "binding");
    }

    #[test]
    fn the_same_key_may_change_in_different_fields() {
        let original = region();
        let plan = plan_slot_edit(
            &original,
            &[
                SlotChange::Remap { key: 0x04, to: 0x05 },
                SlotChange::Actuation {
                    key: 0x04,
                    point: (128, 118),
                },
                SlotChange::RapidTrigger { key: 0x04, on: true },
            ],
        )
        .unwrap();
        let fields: Vec<_> = plan.entries.iter().map(|e| e.field).collect();
        assert_eq!(fields, ["binding", "actuation", "Rapid Trigger"]);
        let lines: Vec<_> = plan.entries.iter().map(PlanEntry::line).collect();
        assert!(lines[1].contains("2e 2a (1.8 mm) -> 80 76 (3.0 mm)"), "{}", lines[1]);
    }

    #[test]
    fn second_point_edits_check_the_key_the_point_and_the_dual_entry() {
        let original = region();
        let second = |key, point| SlotChange::Second { key, point };

        assert!(
            plan_slot_edit(&original, &[second(0x29, (46, 42))]).is_err(),
            "Esc has no analog switch"
        );
        assert!(
            plan_slot_edit(&original, &[second(0x04, (47, 42))]).is_err(),
            "not a GG step"
        );

        let at = DUAL_MAPPING + ENTRY_LEN * 29;
        let gg_action = with_entry(original.clone(), at, [0x62, 0x01, 0, 0, 0]);
        assert!(plan_slot_edit(&gg_action, &[second(0x04, (46, 42))]).is_err());

        let dual = with_entry(original.clone(), at, [0x51, 0x05, 0, 0, 0]);
        let plan = plan_slot_edit(&dual, &[second(0x04, (128, 118))]).unwrap();
        assert_eq!(plan.entries.len(), 1);
        assert_eq!(
            (plan.image[SECOND_FIRE + 29], plan.image[SECOND_RESET + 29]),
            (128, 118)
        );

        let plan = plan_slot_edit(&original, &[second(0x04, (128, 118))]).unwrap();
        assert_eq!(plan.entries[0].old, [255, 255], "from off");
        assert!(
            plan.entries[0].line().contains("ff ff (off) -> 80 76 (3.0 mm)"),
            "{}",
            plan.entries[0].line()
        );
        assert!(
            plan_slot_edit(&original, &[second(0x04, SECOND_POINT_OFF)]).is_err(),
            "already off"
        );
    }

    #[test]
    fn rapid_trigger_turns_off_again_and_needs_an_analog_key() {
        let original = region();
        let on = plan_slot_edit(&original, &[SlotChange::RapidTrigger { key: 0x04, on: true }]).unwrap();
        assert_eq!(on.image[RELEASE + 29], RELEASE_RAPID_TRIGGER);
        let off = plan_slot_edit(&on.image, &[SlotChange::RapidTrigger { key: 0x04, on: false }]).unwrap();
        assert_eq!(off.image[RELEASE + 29], RELEASE_OFF);
        assert_eq!(off.entries[0].old, [RELEASE_RAPID_TRIGGER]);
        assert!(plan_slot_edit(&original, &[SlotChange::RapidTrigger { key: 0x29, on: true }]).is_err());
        assert!(
            plan_slot_edit(&original, &[SlotChange::RapidTrigger { key: 0x04, on: false }]).is_err(),
            "already off"
        );
    }
}
