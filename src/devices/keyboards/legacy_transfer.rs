//! The legacy on-board profile transfer ("macho": `90`, `85`, `83`, `88`, `03 00`, `05`, `EB`, `89`), shared by the
//! keyboards whose row in the model table carries an [`OnboardGeometry`]: the Apex 7 `0x1612` (read, write and
//! deploy confirmed on hardware, Linux, 2026-10-20) and the Apex Pro (2024) `0x1640` (`[EXPERIMENTAL]`, the same
//! frames as OpenGG 73a99390 sends them, fw 4.16.8, Windows; not yet sent from `ssgg`).
//!
//! Frame construction, reply parsing and payload geometry live in
//! [`crate::devices::keyboards::apex_7_profile`]. This module is the transfer machinery: the firmware poll, the pull
//! frames, the pacing read that follows each pull, the payload reads and the write frames. The values that differ
//! between the boards come from the row's [`OnboardGeometry`].
//!
//! Transfers run on the handle the keyboard already owns - the collection the device manager opened (the `0xFFC0`
//! control page, else interface 1), held open for the whole transfer, the same handle lighting uses. `usbhid` polls a
//! collection's interrupt endpoint only while a descriptor on that node is open, so the interrupt reports the
//! transfers consume (the `0x90` answer, the packet after each pull) only arrive on a handle that stays open.

use std::time::{Duration, Instant};

use super::apex_7_profile::{
    ChunkRecord, DEVICE_RESOURCE_BUFFER_LEN, GG_GAP_MS, GG_INPUT_READ_BYTES, MAX_READ_LEN, OnboardWritePlan,
    PAYLOAD_READ_LEN, READ_REPLY_FRAMING_LEN, READ_REPORT_LEN, READS_PER_PULL, ReadReply, WriteStats, hex_of,
    parse_firmware_version, parse_read_reply_at, profile_file_id, reply_mismatch, schema_of, validate_profile,
};
use super::apex_pro_2024_profile;
use super::apex_pro_tkl_2023::ApexProTkl2023;
use super::models::{OnboardGeometry, keyboard_model};
use super::onboard::OnboardWriteFrame;
use crate::devices::Device;
use crate::devices::hid_reports::{
    CommandCode, FirmwareSource, HidCommand, ONBOARD_FEATURE_REPORT_SIZE, ONBOARD_OUTPUT_REPORT_SIZE,
    OnboardBufferReadCommand, OnboardBufferWriteCommand, OnboardFileCommitCommand, OnboardFileOpenCommand,
    OnboardFirmwareVersionCommand, OnboardPayloadPullCommand, OnboardPayloadPushCommand, OnboardProfileDeployCommand,
};
use crate::error::{Error, Result};

/// Input-report polls allowed after the commit when the geometry waits for one: 100 x 50 ms = 5000 ms (OpenGG).
const COMMIT_ANSWER_ATTEMPTS: u32 = 100;

/// Report number to ask for when reading a payload read back: **0** - `GET_REPORT wValue 0x0300 wIndex 1`
/// in the reference capture. The kernel writes the device's own report-ID byte into byte 0, so the reply's
/// leading `03` arrives there whatever we ask for. Confirmed on hardware on an Apex 7 (`0x1612`).
const READ_REPLY_ID: u8 = 0x00;
/// Buffer size to hand the transport when reading a payload read back: [`READ_REPORT_LEN`] + 1 (643). The
/// buffer carries the report-number byte (0) in front of the data, and with report number 0 the kernel drops
/// that byte from the request, so the wire `wLength` is [`READ_REPORT_LEN`] (642), the value the capture shows.
/// It is the `wLength` that must not be 643: a 643-byte `GET_REPORT` never completes.
const READ_REPLY_BUFFER_LEN: usize = READ_REPORT_LEN + 1;
/// Poll acknowledges and status reports the reply collector skips.
const ACK_REPORT_IDS: [u8; 2] = [0x0B, 0x12];
/// Bytes to read for the pacing packet that follows a pull. The pull has no answer of its own: the device
/// keeps streaming its ordinary input reports (report `0x01`, all-zero on an idle keyboard, 1.7-3.7 ms after
/// the pull in the capture) and GG consumes one packet per chunk as pacing, taking no bytes from it.
const PULL_ACK_LEN: usize = GG_INPUT_READ_BYTES;
/// Polls per reply collection round, in milliseconds.
const REPLY_POLL_MS: u64 = 50;
/// Reply budget for one payload read, in milliseconds: the feature-report poll loop runs until this
/// expires, then the input-endpoint fallback starts. A fixed budget, not a caller-set deadline.
const REPLY_BUDGET_MS: u64 = 2_000;
/// Input-report polls allowed per reply before giving up.
const REPLY_INPUT_ATTEMPTS: u32 = 20;
/// Reads allowed per pull before giving up (the device streams input reports, so one answer is expected).
const PULL_ACK_ATTEMPTS: u32 = 4;
/// Bytes to read for the firmware poll's answer: GG's input read size, [`GG_INPUT_READ_BYTES`] (a
/// report-ID slot plus 64 data bytes), which the answer fits (`0x6E` with the ASCII version).
const FIRMWARE_REPLY_LEN: usize = GG_INPUT_READ_BYTES;
/// Reads allowed for the firmware poll's answer. One: the version is informational, so the read must not
/// spend time waiting on a keyboard that answers nothing.
const FIRMWARE_REPLY_ATTEMPTS: u32 = 1;
/// Size of the schema probe pull, in bytes: the 2-byte probe on the profile file of slot 0 the reference
/// capture shows in front of the file read (`[85][00][0201][0][2]`, answered `03 0b 00`).
const PROBE_PULL_LEN: u16 = 2;
/// Largest input report a profile collection can return (Apex 7 profile collections report 1024).
const INPUT_REPORT_MAX_LEN: usize = 1024;
/// Input-report polls allowed while waiting for a push answer (0x05): 5 ms after the frame in the capture.
const WRITE_PUSH_ACK_ATTEMPTS: u32 = 20;
/// Status byte every write-side answer carries. Confirmed on hardware on an Apex 7 (`0x1612`): every
/// answer a write gets carries it. What it means beyond "accepted" is observed, not proven; a write stops
/// on any other value, because the frames after a refused one build on it.
const WRITE_ACK_STATUS_OK: u8 = 0x01;

/// A payload read reply arrives as `[report ID][641 bytes]`, and a header-echoing reply spends
/// [`READ_REPLY_FRAMING_LEN`] of those bytes on its header: that is why a read frame never asks for more
/// than [`MAX_READ_LEN`] (636) - a larger ask could not be carried by any reply.
const _: () = assert!(MAX_READ_LEN + READ_REPLY_FRAMING_LEN < READ_REPLY_BUFFER_LEN);

// Transfers use the packet I/O of the keyboard this device owns: `write_profile_packet` for output frames
// (not `send_report`, whose padded write drops a report byte-identical to one sent in the last 50 ms - see
// [`ApexProTkl2023::write_output_command`]), `send_feature` for the feature-report read request, and
// `read_profile_feature_packet` / `read_profile_input_packet` for the two reply shapes.
//
// Confirmed on hardware on an Apex 7 (`0x1612`): the firmware poll, the pull, the pacing read, the payload
// read-back, the write-side frames and the deploy all complete. A profile slot is collected without GG's
// opening chain and closing sequence, so this crate sends neither.

impl ApexProTkl2023 {
    /// The transfer geometry of this keyboard's row in the model table; an error on a board without one.
    pub(super) fn onboard_geometry(&self) -> Result<OnboardGeometry> {
        let product_id = self.info().product_id;
        keyboard_model(product_id)
            .and_then(|model| model.onboard)
            .ok_or_else(|| Error::DeviceCommunication(format!("{product_id:#06x} has no on-board profile transfer")))
    }

    /// Reads one slot's profile file: the schema probe when `geometry` asks for one, then
    /// [`OnboardGeometry::read_pulls`] pulls of [`DEVICE_RESOURCE_BUFFER_LEN`] bytes, each drained by
    /// [`READS_PER_PULL`] payload reads. Sends no write frame. Blocks the calling thread (GG's pacing).
    ///
    /// # Errors
    ///
    /// A slot out of range, a refused frame, a schema the probe does not expect, or a payload read never answered.
    pub(super) fn read_onboard_chunks(&self, profile: u8, geometry: &OnboardGeometry) -> Result<Vec<ChunkRecord>> {
        validate_profile(profile)?;
        let fs_id = profile_file_id(profile);
        if let Some(schema) = geometry.probe_schema {
            self.probe_schema(fs_id, schema)?;
        }
        let read_len = PAYLOAD_READ_LEN as u16;
        let mut chunks: Vec<ChunkRecord> = Vec::with_capacity(geometry.read_pulls);
        for chunk in 0..geometry.read_pulls {
            let file_offset = (chunk * DEVICE_RESOURCE_BUFFER_LEN) as u32;
            let (ack_report_id, ack_hex) = self.pull_window(fs_id, file_offset, DEVICE_RESOURCE_BUFFER_LEN as u16)?;
            let mut reads: Vec<ReadReply> = Vec::with_capacity(READS_PER_PULL);
            for read in 0..READS_PER_PULL {
                let buffer_offset = (read * PAYLOAD_READ_LEN) as u16;
                reads.push(self.read_window(&format!("chunk {chunk}"), buffer_offset, read_len)?);
            }
            chunks.push(ChunkRecord {
                index: chunk,
                fs_id,
                file_offset,
                ack_report_id,
                ack_hex,
                reads,
            });
        }
        Ok(chunks)
    }

    /// Sends a write plan frame by frame and no deploy: the file open and every push must be answered with status
    /// `01`, the buffer writes have no answer, [`GG_GAP_MS`] after every frame. After the commit it waits as
    /// [`OnboardGeometry::commit_settle_ms`] says. Blocks the calling thread for the whole write.
    ///
    /// # Errors
    ///
    /// A refused frame, or an open or push left unanswered or answered with another status: the write stops there,
    /// leaving the slot as the frames already sent left it.
    pub(super) fn send_onboard_write(&self, plan: &OnboardWritePlan, geometry: &OnboardGeometry) -> Result<WriteStats> {
        let mut stats = WriteStats::default();
        for frame in &plan.frames {
            match frame {
                OnboardWriteFrame::FileOpen { fs_id } => {
                    self.write_output_command(OnboardFileOpenCommand { fs_id: *fs_id })
                        .map_err(|e| self.frame_error("file open", &format!("file {fs_id:04X}"), e))?;
                    stats.frames_sent += 1;
                    stats.acks +=
                        self.await_write_ack(CommandCode::OnboardFileOpen as u8, geometry.open_ack_polls, "file open")?;
                }
                OnboardWriteFrame::BufferWrite { buffer_offset, data } => {
                    self.write_feature_command(OnboardBufferWriteCommand {
                        buffer_offset: *buffer_offset,
                        data,
                    })
                    .map_err(|e| {
                        self.frame_error(
                            "buffer write",
                            &format!("buffer offset {buffer_offset} size {}", data.len()),
                            e,
                        )
                    })?;
                    stats.frames_sent += 1;
                    stats.bytes_written += data.len();
                }
                OnboardWriteFrame::Push {
                    fs_id,
                    file_offset,
                    size,
                } => {
                    self.write_output_command(OnboardPayloadPushCommand {
                        fs_id: *fs_id,
                        file_offset: *file_offset,
                        size: *size,
                    })
                    .map_err(|e| {
                        self.frame_error("push", &format!("file {fs_id:04X} offset {file_offset} size {size}"), e)
                    })?;
                    stats.frames_sent += 1;
                    stats.pushes += 1;
                    stats.acks +=
                        self.await_write_ack(CommandCode::OnboardPayloadPush as u8, WRITE_PUSH_ACK_ATTEMPTS, "push")?;
                }
                OnboardWriteFrame::Commit { profile } => {
                    self.write_output_command(OnboardFileCommitCommand { profile: *profile })
                        .map_err(|e| self.frame_error("commit", &format!("slot {profile}"), e))?;
                    stats.frames_sent += 1;
                    // The Apex 7 capture answers the commit with nothing of its own, so that write does not wait.
                    // OpenGG waits for any input report as pacing (not as proof), then settles.
                    if let Some(settle_ms) = geometry.commit_settle_ms {
                        if self
                            .read_protocol_report(PULL_ACK_LEN, COMMIT_ANSWER_ATTEMPTS, |report| !report.is_empty())
                            .is_none()
                        {
                            tracing::debug!("onboard write: no input report within 5000 ms after the commit");
                        }
                        std::thread::sleep(Duration::from_millis(settle_ms));
                    }
                }
            }
            if GG_GAP_MS > 0 {
                std::thread::sleep(Duration::from_millis(GG_GAP_MS));
            }
        }
        Ok(stats)
    }

    /// The geometry of a keyboard whose row allows a slot edit; an error on every other keyboard.
    fn slot_edit_geometry(&self) -> Result<OnboardGeometry> {
        let product_id = self.info().product_id;
        match keyboard_model(product_id) {
            Some(model) if model.can_edit_profile_slot => self.onboard_geometry(),
            _ => Err(Error::DeviceCommunication(format!(
                "{product_id:#06x}: ssgg does not edit the on-board profile slots of this keyboard"
            ))),
        }
    }

    /// `[EXPERIMENTAL]` The `90 00` firmware version of a keyboard that allows a slot edit.
    pub(super) fn profile_slot_firmware(&self) -> Result<Option<String>> {
        self.slot_edit_geometry()?;
        self.legacy_firmware_version(FirmwareSource::Keyboard)
    }

    /// `[EXPERIMENTAL]` The whole 40,960-byte region of one slot, as read (no schema or checksum check).
    pub(super) fn read_profile_slot(&self, slot: u8) -> Result<Vec<u8>> {
        let geometry = self.slot_edit_geometry()?;
        apex_pro_2024_profile::region_from_chunks(&self.read_onboard_chunks(slot, &geometry)?)
    }

    /// `[EXPERIMENTAL]` Writes a checked region back to one slot as it is; sends no deploy.
    pub(super) fn write_profile_slot(&self, slot: u8, region: &[u8]) -> Result<WriteStats> {
        let geometry = self.slot_edit_geometry()?;
        let plan = apex_pro_2024_profile::write_plan(slot, region)?;
        self.send_onboard_write(&plan, &geometry)
    }

    /// `[EXPERIMENTAL]` Makes the keyboard run one slot (`89 <slot + 1>`).
    pub(super) fn deploy_profile_slot(&self, slot: u8) -> Result<()> {
        self.slot_edit_geometry()?;
        validate_profile(slot)?;
        self.deploy_frame(slot)
    }

    /// Sends the profile deploy frame (0x89) and reads nothing back
    pub(super) fn deploy_frame(&self, profile: u8) -> Result<()> {
        self.write_output_command(OnboardProfileDeployCommand { profile })
            .map_err(|e| self.frame_error("deploy", &format!("slot {profile}"), e))
    }

    /// A frame refusal, named with the frame and the collection it went out on.
    pub(super) fn frame_error(&self, kind: &str, what: &str, e: Error) -> Error {
        Error::DeviceCommunication(format!(
            "onboard write frame {kind} ({what}) on {} rejected: {e}",
            self.collection_label()
        ))
    }

    /// Waits the answer a write-side frame gets: the capture answers the file open with `88 01 …` (305 ms
    /// after the frame) and every push with `05 01 …` (5 ms after it), so this is
    /// [`Self::read_protocol_report`] filtered by report number.
    /// Confirmed on hardware on an Apex 7 (`0x1612`): the status byte is `01` in every answer a write gets,
    /// and any other value, and any frame left unanswered, stops the write - the frames after it build on
    /// the one that was refused.
    pub(super) fn await_write_ack(&self, expected_id: u8, attempts: u32, label: &str) -> Result<usize> {
        let path = self.collection_label();
        let answer = self
            .read_protocol_report(PULL_ACK_LEN, attempts, |report| report.first() == Some(&expected_id))
            .ok_or_else(|| {
                Error::DeviceCommunication(format!(
                    "onboard write on {path}: {label} answered nothing in {} ms; the capture answers every \
                     frame of this kind, so the write stops here",
                    u64::from(attempts) * REPLY_POLL_MS
                ))
            })?;
        let status = answer.get(1).copied().unwrap_or(0);
        if status != WRITE_ACK_STATUS_OK {
            return Err(Error::DeviceCommunication(format!(
                "onboard write on {path}: {label} answered status {status:#04x}; the capture only \
                 ever shows {WRITE_ACK_STATUS_OK:#04x}, so the write stops here"
            )));
        }
        Ok(1)
    }

    /// Runs GG's 2-byte probe in front of the file read and checks the schema word it answers: a pull of
    /// [`PROBE_PULL_LEN`] bytes at file offset 0 - the shape the capture shows for the profile file of slot
    /// 0 - followed by one payload read at buffer offset 0, whose answer starts with the schema word
    /// (`03 0b 00 …` on the Apex 7, i.e. `expected` = [`SCHEMA_B`](super::apex_7_profile::SCHEMA_B)).
    ///
    /// The read decodes `expected` only, so any other answer stops the read here: nothing has been
    /// written yet, and a schema the decoder cannot lay out would surface later as a profile whose
    /// checksum never matches. Confirmed on hardware on an Apex 7 (`0x1612`): the schema word answers
    /// `SCHEMA_B`.
    pub(super) fn probe_schema(&self, fs_id: u16, expected: u16) -> Result<u16> {
        self.pull_window(fs_id, 0, PROBE_PULL_LEN)?;
        let reply = self.read_window("schema probe", 0, PAYLOAD_READ_LEN as u16)?;
        let schema = schema_of(&reply.data);
        if schema != expected {
            return Err(Error::Profile(format!(
                "device answers schema {schema:#06x} at payload offset 0; this read is implemented for \
                 {expected:#06x} and measured on hardware with that schema only"
            )));
        }
        Ok(schema)
    }

    /// Fills the device's resource buffer with one pull frame and drains the pacing packet that follows it.
    ///
    /// Returns the pacing packet's report ID and hex text for the chunk record (`(0, "")` when nothing
    /// arrived, which is logged, not an error - see [`Self::read_pull_ack`]).
    pub(super) fn pull_window(&self, fs_id: u16, file_offset: u32, size: u16) -> Result<(u8, String)> {
        let path = self.collection_label();
        self.write_output_command(OnboardPayloadPullCommand {
            fs_id,
            file_offset,
            size,
        })
        .map_err(|e| {
            Error::DeviceCommunication(format!(
                "onboard pull frame (file {fs_id:04X} offset {file_offset} size {size}) on {path} rejected: {e}"
            ))
        })?;
        match self.read_pull_ack() {
            Some(report) if !report.is_empty() => Ok((report[0], hex_of(&report))),
            _ => {
                tracing::debug!(
                    "no input report arrived after the pull for file {fs_id:04X} offset {file_offset} on {path}"
                );
                Ok((0, String::new()))
            }
        }
    }

    /// Requests one payload window and collects its reply, then paces the way GG's read spec paces
    /// ([`GG_GAP_MS`] between transfers).
    pub(super) fn read_window(&self, label: &str, buffer_offset: u16, read_len: u16) -> Result<ReadReply> {
        let path = self.collection_label();
        self.write_feature_command(OnboardBufferReadCommand {
            buffer_offset,
            size: read_len,
        })
        .map_err(|e| {
            Error::DeviceCommunication(format!(
                "onboard read request for {label} buffer offset {buffer_offset} on {path} rejected: {e}"
            ))
        })?;
        // If there's no wait there's a race of whether the device prepares the buffer in time, resulting
        // in garbage reads
        std::thread::sleep(Duration::from_millis(1));
        let reply = self.read_reply_report(PAYLOAD_READ_LEN)?;
        let parsed = parse_read_reply_at(&reply, read_len, READ_REPLY_FRAMING_LEN)?;
        if let Some(msg) = reply_mismatch(&parsed, buffer_offset, read_len) {
            tracing::debug!("onboard read: {msg}");
        }
        if GG_GAP_MS > 0 {
            std::thread::sleep(Duration::from_millis(GG_GAP_MS));
        }
        Ok(parsed)
    }

    /// Polls GG's firmware version ([`OnboardFirmwareVersionCommand`]) and decodes its answer. The source
    /// byte selects it: [`FirmwareSource::Keyboard`] (`90 00`) is the firmware running the keyboard,
    /// [`FirmwareSource::Led`] (`90 01`) the LED controller's. Both answer on hardware (Apex 7 `0x1612`).
    ///
    /// The read calls this with [`FirmwareSource::Keyboard`] for the version line of a
    /// [`ProfileImage`](crate::devices::keyboards::apex_7_profile::ProfileImage); a keyboard that accepts
    /// the frame and answers nothing is not an error, `None` is returned.
    ///
    /// # Errors
    ///
    /// Returns an error when the device refuses the frame.
    pub(super) fn legacy_firmware_version(&self, source: FirmwareSource) -> Result<Option<String>> {
        let path = self.collection_label();
        let frame = OnboardFirmwareVersionCommand { source };
        self.write_output_command(frame).map_err(|e| {
            Error::DeviceCommunication(format!(
                "onboard firmware poll {} on {path} rejected: {e}",
                frame.description()
            ))
        })?;
        // The answer lands 1-3 ms after the frame; GG's own cadence is one frame per GG_GAP_MS.
        if GG_GAP_MS > 0 {
            std::thread::sleep(Duration::from_millis(GG_GAP_MS));
        }
        let answer =
            self.read_protocol_report(FIRMWARE_REPLY_LEN, FIRMWARE_REPLY_ATTEMPTS, |report| !report.is_empty());
        if answer.is_none() {
            tracing::debug!("onboard firmware poll on {path} answered nothing");
        }
        Ok(answer.as_deref().and_then(parse_firmware_version))
    }

    /// Collects one payload reply: the feature-report reply the capture shows, then the interrupt
    /// endpoint. Returns `[report ID][payload…]`, the shape `parse_read_reply_at` consumes.
    pub(super) fn read_reply_report(&self, payload_len: usize) -> Result<Vec<u8>> {
        let path = self.collection_label();
        let stop = Instant::now() + Duration::from_millis(REPLY_BUDGET_MS);
        let mut empty_answers = 0u32;
        let mut last_error: Option<Error> = None;

        while Instant::now() < stop {
            match self.read_profile_feature_packet(READ_REPLY_ID, READ_REPLY_BUFFER_LEN) {
                Ok(report) if reply_carries_payload(&report, payload_len) => return Ok(report),
                Ok(report) => {
                    empty_answers = empty_answers.saturating_add(1);
                    tracing::debug!(
                        "onboard read on {path}: feature reply of {} bytes (report {:#04X}) carries no \
                         payload of {payload_len} bytes",
                        report.len(),
                        report.first().copied().unwrap_or(0),
                    );
                }
                Err(e) => {
                    last_error = Some(Error::DeviceCommunication(format!("payload read on {path}: {e}")));
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(REPLY_POLL_MS));
        }

        let mut input_attempts = 0u32;
        while input_attempts < REPLY_INPUT_ATTEMPTS {
            input_attempts = input_attempts.saturating_add(1);
            match poll_outcome(
                self.read_profile_input_packet(INPUT_REPORT_MAX_LEN, REPLY_POLL_MS),
                &|report: &[u8]| reply_carries_payload(report, payload_len),
            ) {
                PollOutcome::Match(report) => {
                    tracing::debug!(
                        "onboard read: reply arrived on {path} as a {}-byte input report",
                        report.len()
                    );
                    return Ok(report);
                }
                PollOutcome::Skip(report) if !is_ack(&report) => {
                    tracing::debug!(
                        "onboard read on {path}: ignored a {}-byte input report (report {:#04X})",
                        report.len(),
                        report.first().copied().unwrap_or(0),
                    );
                }
                // A window that carried nothing is one of the attempts, not a failure of them.
                PollOutcome::Skip(_) | PollOutcome::Silence => {}
                PollOutcome::Failure(e) => {
                    tracing::debug!("onboard read on {path}: input report read failed: {e}");
                    break;
                }
            }
        }

        let reason = match last_error {
            Some(e) => e.to_string(),
            None => format!("{empty_answers} feature reply answer(s) carried no payload of {payload_len} bytes"),
        };
        Err(Error::DeviceCommunication(format!(
            "no profile payload reply from {path}: {reason}"
        )))
    }

    /// Reads the pacing packet that follows a pull. Its content is not looked at - GG's read specifiers keep
    /// zero bytes of it - and the pull has no answer of its own: the device keeps streaming reports on this
    /// endpoint (report `0x01`, all-zero on an idle keyboard, 1.7-3.7 ms after the pull in the capture). The
    /// drain is load-bearing: skip it and every payload read-back fails.
    pub(super) fn read_pull_ack(&self) -> Option<Vec<u8>> {
        self.read_protocol_report(PULL_ACK_LEN, PULL_ACK_ATTEMPTS, |report| !report.is_empty())
    }

    /// Identity of the collection the read runs on, for logs and read errors.
    pub(super) fn collection_label(&self) -> String {
        let info = self.info();
        format!(
            "vid {:04x}:pid {:04x} interface {} ({})",
            info.vendor_id, info.product_id, info.interface_number, info.path
        )
    }

    /// Polls the collection's interrupt endpoint for the next report this transfer is looking for.
    /// `want` names the report to stop on; a report that arrives and does not match is logged and skipped,
    /// which is what the read side needs (the device streams all-zero reports, report `0x01`, and GG's
    /// transfers consume them as pacing) and what lets the write side wait for a specific frame's answer.
    /// `None` when nothing matched within `attempts` polls.
    ///
    /// Keystrokes are not on this endpoint: the profile collection runs at `2.2` (interrupt endpoint `0x82`),
    /// the key reports come from the keyboard collection - so the traffic this sees is protocol traffic.
    pub(super) fn read_protocol_report(
        &self,
        len: usize,
        attempts: u32,
        want: impl Fn(&[u8]) -> bool,
    ) -> Option<Vec<u8>> {
        let path = self.collection_label();
        for _ in 0..attempts {
            match poll_outcome(self.read_profile_input_packet(len, REPLY_POLL_MS), &want) {
                PollOutcome::Match(report) => return Some(report),
                PollOutcome::Skip(report) if !report.is_empty() => {
                    tracing::debug!(
                        "onboard poll on {path}: skipped report {:#04x} ({} bytes)",
                        report[0],
                        report.len()
                    );
                }
                // Every window is one of the attempts: a window that carried nothing is polled again.
                PollOutcome::Skip(_) | PollOutcome::Silence => {}
                PollOutcome::Failure(e) => {
                    tracing::debug!("onboard input-report poll on {path}: {e}");
                    break;
                }
            }
        }
        None
    }

    /// Serializes a command through the keyboard's [`HidReportBuilder`] and sends it as an output report:
    /// report number 0 plus the 64-byte data stage, i.e. `SET_REPORT wValue 0x0200 wLength 64` as the
    /// reference capture shows (the kernel takes the report number out of the data stage, so the buffer is
    /// one byte longer than the wire).
    ///
    /// This is [`GenericKeyboard::write_profile_packet`], deliberately not [`GenericKeyboard::send_report`]:
    /// `send_report` writes through [`crate::devices::write_padded_report`], whose global
    /// [`crate::devices::HidOptimizer`] skips any report byte-identical to one sent in the last 50 ms, and
    /// profile-protocol transfers repeat identical frames (GG polls `90 00` and `90 01` 5 ms apart).
    pub(super) fn write_output_command<C: HidCommand>(&self, command: C) -> Result<()> {
        let mut buffer = [0u8; ONBOARD_OUTPUT_REPORT_SIZE];
        let len = self.report_builder.build_report(command, &mut buffer)?;
        if len != buffer.len() {
            return Err(Error::DeviceCommunication(format!(
                "onboard output report built {len} of {} bytes",
                buffer.len()
            )));
        }
        self.write_profile_packet(&buffer)
    }

    /// Serializes a command through the keyboard's [`HidReportBuilder`] and sends it as a feature report on
    /// report number 0 (`SET_REPORT wValue 0x0300 wLength 642` in the capture).
    pub(super) fn write_feature_command<C: HidCommand>(&self, command: C) -> Result<()> {
        let mut buffer = [0u8; ONBOARD_FEATURE_REPORT_SIZE];
        let len = self.report_builder.build_report(command, &mut buffer)?;
        if len != buffer.len() {
            return Err(Error::DeviceCommunication(format!(
                "onboard feature report built {len} of {} bytes",
                buffer.len()
            )));
        }
        self.send_feature(&buffer, ONBOARD_FEATURE_REPORT_SIZE)
    }
}

/// One poll of the interrupt endpoint, in the terms a poll loop acts on.
///
/// The distinction the loops live by is `Silence` from `Failure`: a window that carried nothing is the normal
/// state of a transfer waiting on this endpoint, so the loop spends another attempt on it; a read failure is
/// not a state to wait out and ends the transfer. Treating a timeout as a failure would burn the whole budget
/// on the first window.
pub(super) enum PollOutcome {
    /// The report this transfer was looking for.
    Match(Vec<u8>),
    /// The window carried nothing: poll again.
    Silence,
    /// A report arrived and is not the one wanted: skip it and poll again.
    Skip(Vec<u8>),
    /// The read itself failed - the device is not answering on a later attempt either.
    Failure(String),
}

pub(super) fn poll_outcome(read: Result<Option<Vec<u8>>>, want: &dyn Fn(&[u8]) -> bool) -> PollOutcome {
    match read {
        Ok(Some(report)) if want(&report) => PollOutcome::Match(report),
        Ok(Some(report)) => PollOutcome::Skip(report),
        Ok(None) => PollOutcome::Silence,
        Err(e) => PollOutcome::Failure(e.to_string()),
    }
}

/// A reply carries a payload when it is long enough to hold `payload_len` bytes behind its report-ID byte
/// and its report ID is not a poll acknowledge.
pub(super) fn reply_carries_payload(report: &[u8], payload_len: usize) -> bool {
    if report.is_empty() {
        return false;
    }
    !ACK_REPORT_IDS.contains(&report[0]) && report.len() > payload_len
}

pub(super) fn is_ack(report: &[u8]) -> bool {
    report.first().is_some_and(|id| ACK_REPORT_IDS.contains(id))
}
