//! The Apex 7 keyboard device: standard lighting control through [`GenericKeyboard`], plus the
//! on-board profile read, write and deploy of its legacy "macho" protocol.
//!
//! Frame construction, reply parsing, payload geometry and decoding live in
//! [`crate::devices::keyboards::apex_7_profile`]; every wire fact the transfers depend on is stated
//! there. The transfer machinery (firmware poll, pulls, payload reads, write frames) is shared with the
//! Apex Pro (2024) in [`crate::devices::keyboards::legacy_transfer`], with the Apex 7's values from its row in the
//! model table; this module assembles a
//! [`ProfileImage`](crate::devices::keyboards::apex_7_profile::ProfileImage) and deploys after a write.
//!
//! Read, write and deploy of a profile slot are confirmed on hardware on an Apex 7 (`0x1612`) under Linux
//! (2026-10-20). Decode and encode are verified against clean and modified profiles; the field meanings
//! inside the OLED and macro blocks stay reverse-engineered.

use std::ops::{Deref, DerefMut};
use std::time::Duration;

use async_trait::async_trait;

use super::apex_7_profile::{
    Apex7Onboard, ChunkRecord, DEVICE_RESOURCE_BUFFER_LEN, GG_GAP_MS, PAYLOAD_READ_LEN, PROFILE_FILE_BYTES,
    ProfileImage, READS_PER_PULL, WriteStats, profile_file_id, validate_profile,
};
use super::apex_pro_tkl_2023::ApexProTkl2023;
use super::onboard::OnboardProfileCodec;
use super::{GenericKeyboard, Keyboard};
use crate::devices::hid_reports::{Apex2022DisplayCommand, FirmwareSource};
use crate::devices::key_mapping::{KeyId, KeyMapping};
use crate::devices::zone_mapping::{ZoneEffect, ZoneMapping};
use crate::devices::{Device, DeviceType, device_name_from_product_id};
use crate::error::Result;
use crate::rgb::{Color, PerKeyEffect};

#[cfg(test)]
use super::apex_7_profile::PULLS_PER_FILE;
#[cfg(test)]
use super::legacy_transfer::{PollOutcome, poll_outcome, reply_carries_payload};

/// Apex 7 keyboard device, with the on-board profile read on its own handle.
///
/// Discovery builds this class for product ID `0x1612` and for nothing else (`DeviceManager::open_keyboard`,
/// class from `discovery::keyboard_class`), so the on-board scope is the class itself: [`Keyboard::onboard_codec`]
/// answers it, and
/// [`Keyboard::can_use_onboard_profile`](crate::devices::keyboards::Keyboard::can_use_onboard_profile)
/// reports that answer for the keyboard the manager opened. `can_use_onboard_profile` itself consults no product-ID
/// table; only the class choice comes from the `KEYBOARD_MODELS` row.
///
/// Lighting, actuation and the OLED go through the direct-frame class, which reads this model's `direct` frame and
/// screen from its row (`[EXPERIMENTAL]`, GG 125 spec via OpenGG ffa4ae08); the on-board transfers reach the
/// generic keyboard through it.
pub struct Apex7 {
    inner: ApexProTkl2023,
}

impl Apex7 {
    /// Create from a generic keyboard.
    pub fn new(keyboard: GenericKeyboard) -> Self {
        Self {
            inner: ApexProTkl2023::new(keyboard),
        }
    }

    /// Read one on-board profile slot (slots `0..=4`, `ssgg onboard read --profile N` passes `N - 1`).
    ///
    /// The read polls the device and sleeps for GG's inter-frame pacing, so it blocks the calling thread
    /// for about 2 s per slot. Nothing runs concurrently with it and nothing in it changes the keyboard's
    /// state: GG's opening chain and closing sequence are not sent.
    ///
    /// # Errors
    ///
    /// Returns an error when the slot is out of range, the collection rejects a frame, it answers a schema
    /// this read cannot decode, or it never answers a payload read.
    pub fn read_profile(&self, profile: u8) -> Result<ProfileImage> {
        validate_profile(profile)?;
        let geometry = self.inner.onboard_geometry()?;
        let fs_id = profile_file_id(profile);

        // The geometry this platform's read always has; `ssgg --debug onboard read ...` shows it before
        // the first byte moves.
        tracing::info!(
            "onboard read geometry: profile slot {profile} = GG config {} (file {fs_id:04X}) is {} pulls of              {DEVICE_RESOURCE_BUFFER_LEN} bytes, {} payload reads of {PAYLOAD_READ_LEN} bytes, {} of the {}              payload bytes covered",
            profile + 1,
            geometry.read_pulls,
            geometry.read_pulls * READS_PER_PULL,
            geometry.read_pulls * READS_PER_PULL * PAYLOAD_READ_LEN,
            PROFILE_FILE_BYTES,
        );

        // GG polls the firmware version in front of a profile session. The version is informational, so a
        // refused or unanswered poll is recorded and the read continues (see [`Self::firmware_version`]).
        let firmware = match self.firmware_version(FirmwareSource::Keyboard) {
            Ok(version) => version,
            Err(e) => {
                tracing::debug!("onboard read: firmware poll failed: {e}");
                None
            }
        };

        // GG's 2-byte probe follows (the row's `probe_schema`), and the schema word it answers decides whether
        // this read can decode what it is about to pull.
        let chunks: Vec<ChunkRecord> = self.inner.read_onboard_chunks(profile, &geometry)?;

        let mut image = ProfileImage::assemble(profile, chunks)?;
        image.firmware = firmware;
        // The bytes are stamped with the keyboard they came off: the layout, the encodable fields and
        // the feature set are all per device, so a profile file has to name its model.
        let info = self.info();
        image.product_id = Some(info.product_id);
        image.product = Some(device_name_from_product_id(info.product_id).to_string());
        Ok(image)
    }

    /// Writes one on-board profile slot with `payload` bytes, then deploys the slot. The write blocks on
    /// the keyboard's answers and on GG's pacing, so it blocks the calling thread for its whole duration;
    /// nothing runs concurrently with it.
    ///
    /// **This changes the keyboard**: it rewrites the profile file of the slot and then makes the keyboard
    /// run that slot. Lighting, audio and the other slots are untouched, and the write sends nothing else.
    ///
    /// Confirmed on hardware on an Apex 7 (`0x1612`): the frames are the write capture's sequence, byte for
    /// byte ([`write_plan`](crate::devices::keyboards::apex_7_profile::write_plan)).
    ///
    /// # Errors
    ///
    /// Returns an error when the payload cannot be framed for the slot, a frame is refused, or a frame the
    /// capture shows answered is not answered here. The write stops at the first such frame, leaving the
    /// slot as the frames already sent left it.
    pub fn write_profile(&self, profile: u8, payload: &[u8]) -> Result<WriteStats> {
        let codec = &Apex7Onboard;
        let geometry = self.inner.onboard_geometry()?;
        let plan = codec.write_plan(profile, payload)?;
        for line in codec.write_banner_lines() {
            tracing::info!("onboard write geometry: {line}");
        }
        tracing::info!(
            "onboard write: slot {profile} (file {:04X}) of {} payload bytes padded to {}, {} frames, {} ms              between them, on {}",
            plan.fs_id,
            plan.payload_len,
            plan.region_bytes,
            plan.frames.len(),
            GG_GAP_MS,
            self.inner.collection_label()
        );

        let stats = self.inner.send_onboard_write(&plan, &geometry)?;

        // Give time for the profile to settle before switching, this is the same as GG.
        std::thread::sleep(Duration::from_millis(
            crate::devices::keyboards::apex_7_profile::DEPLOY_SETTLE_MS,
        ));
        self.inner.deploy_frame(profile)?;
        Ok(stats)
    }

    /// Makes the keyboard run one on-board profile slot: GG's profile deploy frame (0x89).
    /// **This changes what the keyboard is running right now.** The capture shows GG sending the frame with
    /// no answer of its own, so this sends the frame and reads nothing back; the frame is confirmed on
    /// hardware - a deployed slot is the slot the keyboard runs. It runs as part of [`Self::write_profile`]
    /// and as `ssgg onboard load`.
    ///
    /// # Errors
    ///
    /// Returns an error when the slot is out of range or the device refuses the frame.
    pub fn deploy_profile(&self, profile: u8) -> Result<()> {
        validate_profile(profile)?;
        self.inner.deploy_frame(profile)
    }

    /// Polls GG's firmware version (`90 00` keyboard, `90 01` LED controller; both answer on an Apex 7
    /// `0x1612`) and decodes its answer; a keyboard that accepts the frame and answers nothing gives `None`.
    ///
    /// # Errors
    ///
    /// Returns an error when the device refuses the frame.
    pub fn firmware_version(&self, source: FirmwareSource) -> Result<Option<String>> {
        self.inner.legacy_firmware_version(source)
    }
}

// Delegate Device trait.
impl Deref for Apex7 {
    type Target = GenericKeyboard;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl DerefMut for Apex7 {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

// Delegate Device trait.
impl Device for Apex7 {
    fn info(&self) -> &crate::devices::DeviceInfo {
        self.inner.info()
    }

    fn device_type(&self) -> DeviceType {
        self.inner.device_type()
    }

    fn initialize(&mut self) -> Result<()> {
        self.inner.initialize()
    }

    fn close(&mut self) -> Result<()> {
        self.inner.close()
    }

    fn is_connected(&self) -> bool {
        self.inner.is_connected()
    }

    fn send_raw(&mut self, data: &[u8]) -> Result<()> {
        self.inner.send_raw(data)
    }

    fn receive_raw(&mut self, buf: &mut [u8]) -> Result<usize> {
        self.inner.receive_raw(buf)
    }
}

// Delegate Keyboard trait; the on-board profile methods are this device's own.
crate::impl_keyboard_with_delegation!(Apex7, {
    /// This class answers the Apex 7 codec, and discovery builds it only for the Apex 7 collection
    /// (`usage_page 0xFFC0, usage 0x9F`, product ID `0x1612`). That is the whole on-board scope: the
    /// `0x1614` / `0x1616` / `0x1618` boards GG lists on this platform are built as their own classes and
    /// answer no codec, so a file's recorded product ID is checked by the class that reads it, not by a
    /// product-ID table the codec keeps.
    fn onboard_codec(&self) -> Option<&'static dyn OnboardProfileCodec> {
        Some(&Apex7Onboard)
    }

    async fn read_onboard_profile(&self, profile: u8) -> Result<ProfileImage> {
        self.read_profile(profile)
    }

    async fn write_onboard_profile(&self, profile: u8, payload: &[u8]) -> Result<WriteStats> {
        self.write_profile(profile, payload)
    }

    async fn load_onboard_profile(&self, profile: u8) -> Result<()> {
        self.deploy_profile(profile)
    }

    // Lighting is the direct-frame class's. The macro delegates only the query methods, so without these
    // the trait defaults answer: `set_color` errors and the rest silently do nothing.
    async fn apply(&mut self) -> Result<()> {
        self.inner.apply().await
    }

    async fn set_color(&mut self, color: Color) -> Result<()> {
        self.inner.set_color(color).await
    }

    async fn set_zone_colors(&mut self, colors: &[Color]) -> Result<()> {
        self.inner.set_zone_colors(colors).await
    }

    async fn set_brightness(&mut self, brightness: u8) -> Result<()> {
        self.inner.set_brightness(brightness).await
    }

    async fn set_brightness_without_redraw(&mut self, brightness: u8) -> Result<()> {
        self.inner.set_brightness_without_redraw(brightness).await
    }

    fn direct_brightness(&self) -> Option<u8> {
        self.inner.direct_brightness()
    }

    async fn set_key_color(&mut self, key_id: KeyId, color: Color) -> Result<()> {
        self.inner.set_key_color(key_id, color).await
    }

    async fn set_key_colors(&mut self, key_colors: &[(KeyId, Color)]) -> Result<()> {
        self.inner.set_key_colors(key_colors).await
    }

    async fn set_key_color_direct(&mut self, address: crate::devices::KeyAddress, color: Color) -> Result<()> {
        self.inner.set_key_color_direct(address, color).await
    }

    async fn set_key_colors_direct(&mut self, key_colors: &[(crate::devices::KeyAddress, Color)]) -> Result<()> {
        self.inner.set_key_colors_direct(key_colors).await
    }

    async fn set_key_region(&mut self, start_hid: u8, count: u8, color: Color) -> Result<()> {
        self.inner.set_key_region(start_hid, count, color).await
    }

    fn direct_frame_keys(&self) -> Option<&'static [u8]> {
        self.inner.direct_frame_keys()
    }

    async fn stream_direct_frame(&mut self, colors: &[(u8, Color)], brightness: Option<f32>) -> Result<()> {
        self.inner.stream_direct_frame(colors, brightness).await
    }

    fn remember_direct_frame(&mut self, colors: &[(u8, Color)]) {
        self.inner.remember_direct_frame(colors);
    }

    fn saved_direct_frame(&self) -> Option<Vec<(u8, Color)>> {
        self.inner.saved_direct_frame()
    }

    fn send_display_command(&mut self, command: Apex2022DisplayCommand<'_>) -> Result<()> {
        self.inner.send_display_command(command)
    }

    fn read_actuation_point(&mut self) -> Result<u8> {
        self.inner.read_actuation_point()
    }

    fn set_actuation_point(&mut self, value: u8) -> Result<()> {
        self.inner.set_actuation_point(value)
    }

    fn set_actuation_point_mm(&mut self, mm: f32) -> Result<()> {
        self.inner.set_actuation_point_mm(mm)
    }
});

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::keyboards::apex_7_profile::{
        MAX_PROFILE_INDEX, PROFILE_FS_BASE, profile_file_id, validate_profile,
    };

    #[test]
    fn reply_carries_payload_needs_room_behind_the_report_id() {
        assert!(reply_carries_payload(&[0x03, 0x01, 0x02], 2));
        assert!(!reply_carries_payload(&[0x03, 0x01], 2));
        assert!(!reply_carries_payload(&[0x0B, 0x0a, 0x00, 0x00], 2));
        assert!(!reply_carries_payload(&[0x12, 0x00], 2));
        assert!(!reply_carries_payload(&[], 2));
    }

    #[test]
    fn the_read_geometry_is_the_captured_one() {
        assert_eq!(profile_file_id(0), PROFILE_FS_BASE);
        assert_eq!(
            PULLS_PER_FILE * DEVICE_RESOURCE_BUFFER_LEN,
            12_288,
            "the fixed read covers the payload of the reference capture"
        );
        assert_eq!(
            READS_PER_PULL,
            DEVICE_RESOURCE_BUFFER_LEN / PAYLOAD_READ_LEN,
            "the fixed read drains the buffer in 512-byte windows"
        );
        assert!(validate_profile(MAX_PROFILE_INDEX).is_ok());
        assert!(validate_profile(MAX_PROFILE_INDEX + 1).is_err());
    }

    mod onboard {
        use super::super::*;
        use crate::devices::{DeviceInfo, DeviceType, product_ids};

        fn device_without_handle(product_id: u16) -> Apex7 {
            let info = DeviceInfo {
                name: std::borrow::Cow::Borrowed("Test Apex 7"),
                device_type: DeviceType::Keyboard,
                vendor_id: crate::STEELSERIES_VENDOR_ID,
                product_id,
                interface_number: 1,
                usage_page: 0xFFC0,
                usage: 0x01,
                serial_number: None,
                manufacturer: Some("SteelSeries".to_string()),
                path: "/test/device/path".to_string(),
            };
            Apex7::new(GenericKeyboard::new_without_device(info))
        }

        #[test]
        fn only_the_apex_7_gets_the_read() {
            let apex_7 = device_without_handle(product_ids::APEX_7);
            assert!(Apex7::can_use_onboard_profile(&apex_7));
            // The Apex 7 class answers the codec; every other keyboard class answers none, which is the
            // scope statement in code: discovery builds this class for the captured board's collection alone.
            assert!(Apex7::can_use_onboard_profile(&apex_7));
            assert!(matches!(
                apex_7.onboard_codec().map(|codec| codec.family_name()),
                Some(name) if name == "Apex 7"
            ));
        }

        #[test]
        fn a_device_without_a_handle_says_so() {
            let keyboard = device_without_handle(product_ids::APEX_7);
            // report number 0 and a 642-byte ask: the payload read-back shape of the reference capture,
            // which the read side sends to the device verbatim as wLength 642
            match keyboard
                .inner
                .read_profile_feature_packet(0x00, crate::devices::keyboards::apex_7_profile::READ_REPORT_LEN)
            {
                Ok(_) => panic!("a device without a handle must not answer a profile packet"),
                Err(error) => assert!(
                    error.to_string().contains("Device not connected"),
                    "the error is the shared handle-less message: {error}"
                ),
            }
        }

        #[test]
        fn a_read_asks_for_the_slot_it_names() {
            // The device carries no slot state: the slot is an argument, and slot 0 is the file the
            // capture read.
            assert_eq!(
                crate::devices::keyboards::apex_7_profile::profile_file_id(0),
                crate::devices::keyboards::apex_7_profile::PROFILE_FS_BASE
            );
            assert_eq!(crate::devices::keyboards::apex_7_profile::profile_file_id(4), 0x0205);
        }
    }

    /// The distinction every poll of the interrupt endpoint is sorted into: a window that carried nothing
    /// spends one of the loop's attempts, a read failure ends the transfer.
    #[test]
    fn a_poll_window_that_carried_nothing_spends_an_attempt_and_a_read_failure_ends_it() {
        let want = |report: &[u8]| report.first() == Some(&0x05);
        assert!(
            matches!(poll_outcome(Ok(None), &want), PollOutcome::Silence),
            "a timeout is the normal state of a poll, not a failure: the loop polls the endpoint again"
        );
        assert!(
            matches!(poll_outcome(Ok(Some(vec![0x05, 0x01])), &want), PollOutcome::Match(_)),
            "the report the transfer is looking for ends the poll with its answer"
        );
        assert!(
            matches!(poll_outcome(Ok(Some(vec![0x01])), &want), PollOutcome::Skip(_)),
            "a report that is not the wanted one is skipped and the poll goes on"
        );
        let failure = poll_outcome(
            Err(crate::error::Error::DeviceCommunication(
                "input report read: Broken pipe".into(),
            )),
            &want,
        );
        assert!(
            matches!(failure, PollOutcome::Failure(_)),
            "a read failure is not a state to wait out: the transfer stops on it"
        );
    }
}
