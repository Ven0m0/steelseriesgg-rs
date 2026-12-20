//! Apex Pro TKL 2023 (`0x1628`) 128x40 monochrome OLED frames: file parsing for
//! [`Apex2022DisplayCommand::Oled`](crate::devices::hid_reports::Apex2022DisplayCommand::Oled) and
//! [`OnboardImage`](crate::devices::hid_reports::Apex2022DisplayCommand::OnboardImage). The 640 bytes are the
//! image row-major, 16 bytes per row, MSB = leftmost pixel (the PBM `P4` raster layout): confirmed on hardware
//! 2026-11-10 (firmware 1.19.7) with the test pattern (a one-pixel line across the top), a border-and-diagonal
//! image and the image GG itself had sent.

use super::oled_font::{GLYPH_WIDTH, glyph};
use crate::{Error, Result};

pub const OLED_WIDTH: usize = 128;
pub const OLED_HEIGHT: usize = 40;
/// One bit per pixel.
pub const OLED_FRAME_LEN: usize = OLED_WIDTH * OLED_HEIGHT / 8;

/// A frame whose first 16 bytes are `0xFF`: a one-pixel line across the top (confirmed 2026-11-10).
pub fn test_pattern() -> [u8; OLED_FRAME_LEN] {
    let mut frame = [0u8; OLED_FRAME_LEN];
    frame[..16].fill(0xFF);
    frame
}

/// Frame from a file's bytes: exactly [`OLED_FRAME_LEN`] bytes are a raw row-major frame; anything else must be a
/// 128x40 binary PBM (`P4`), whose raster is row-major too. A column-packed screen gets [`column_packed`] of it.
pub fn frame_from_file(bytes: &[u8]) -> Result<[u8; OLED_FRAME_LEN]> {
    if let Ok(raw) = bytes.try_into() {
        return Ok(raw);
    }
    parse_pbm(bytes)
}

/// Most frames an OLED animation may hold: one minute at [`ANIMATION_FRAME_INTERVAL`], as in the OpenGG fork.
pub const MAX_ANIMATION_FRAMES: usize = 600;
/// Time each frame of an animation stays on screen.
pub const ANIMATION_FRAME_INTERVAL: std::time::Duration = std::time::Duration::from_millis(100);
/// File in `Config::data_dir()` holding the picture or animation the editor saved: row-major frames back to back.
pub const ANIMATION_FILE: &str = "oled-animation.bin";

/// The frames of an animation file: 1 to [`MAX_ANIMATION_FRAMES`] whole row-major frames.
pub fn animation_frames(bytes: &[u8]) -> Result<Vec<[u8; OLED_FRAME_LEN]>> {
    let (frames, rest) = bytes.as_chunks::<OLED_FRAME_LEN>();
    if !rest.is_empty() || frames.is_empty() || frames.len() > MAX_ANIMATION_FRAMES {
        return Err(Error::InvalidConfig(format!(
            "OLED animation: {} bytes is not 1 to {MAX_ANIMATION_FRAMES} frames of {OLED_FRAME_LEN} bytes",
            bytes.len()
        )));
    }
    Ok(frames.to_vec())
}

/// Draw `text` into a row-major frame with its top-left corner at pixel (`x`, `y`), in the 8x16 Unifont glyphs of
/// [`oled_font`](super::oled_font). Pixels are set, never cleared. Anything past the 128x40 frame is clipped and a
/// character outside space..tilde is drawn as `?`.
pub fn draw_text(frame: &mut [u8; OLED_FRAME_LEN], text: &str, x: usize, y: usize) {
    const ROW_BYTES: usize = OLED_WIDTH / 8;
    let fallback = glyph('?');
    for (n, character) in text.chars().enumerate() {
        let Some(rows) = glyph(character).or(fallback) else {
            continue;
        };
        let left = x + n * GLYPH_WIDTH;
        let (byte, shift) = (left / 8, left % 8);
        for (row, &bits) in rows.iter().enumerate().take_while(|(row, _)| y + row < OLED_HEIGHT) {
            let line = (y + row) * ROW_BYTES;
            // `shift` is 0 when `x` is a multiple of 8; a glyph then lies in one byte, otherwise in two.
            if byte < ROW_BYTES {
                frame[line + byte] |= bits >> shift;
            }
            if shift != 0 && byte + 1 < ROW_BYTES {
                frame[line + byte + 1] |= bits << (8 - shift);
            }
        }
    }
}

/// Draw `icon` into a row-major frame with its top-left corner at pixel (`x`, `y`). Pixels are set, never cleared;
/// anything past the frame is clipped.
pub fn draw_icon(frame: &mut [u8; OLED_FRAME_LEN], icon: &super::oled_icons::Icon, x: usize, y: usize) {
    for (row, bytes) in icon.rows.iter().enumerate() {
        for (column, &byte) in bytes.iter().enumerate() {
            for bit in 0..8 {
                let (px, py) = (x + column * 8 + bit, y + row);
                if byte & (0x80 >> bit) != 0 && px < OLED_WIDTH && py < OLED_HEIGHT {
                    frame[py * OLED_WIDTH / 8 + px / 8] |= 0x80 >> (px % 8);
                }
            }
        }
    }
}

/// A row-major frame as text, one string per pixel row (`#` lit, `.` dark), for `--dry-run` output.
pub fn render_rows_ascii(frame: &[u8; OLED_FRAME_LEN]) -> Vec<String> {
    frame
        .chunks(OLED_WIDTH / 8)
        .map(|row| {
            (0..OLED_WIDTH)
                .map(|x| if row[x / 8] & (0x80 >> (x % 8)) != 0 { '#' } else { '.' })
                .collect()
        })
        .collect()
}

/// `[EXPERIMENTAL]` A row-major frame (16 bytes per row, MSB = leftmost pixel) in the column-packed layout: byte
/// `x + 128 * (y / 8)`, bit `y % 8` (LSB at the top). From the OpenGG fork (`BitmapLayout::Vertical`, commit
/// d31ce99d, ported 2026-12-11), which matches GG's `convert-to-column-packed-byte-format` for the 2024 boards;
/// shown on the Apex Pro (2024) `0x1640` in that fork, not yet from `ssgg`.
pub fn column_packed(frame: &[u8; OLED_FRAME_LEN]) -> [u8; OLED_FRAME_LEN] {
    let mut out = [0u8; OLED_FRAME_LEN];
    for y in 0..OLED_HEIGHT {
        for x in 0..OLED_WIDTH {
            if frame[y * OLED_WIDTH / 8 + x / 8] & (0x80 >> (x % 8)) != 0 {
                out[x + OLED_WIDTH * (y / 8)] |= 1 << (y % 8);
            }
        }
    }
    out
}

/// Raster of a binary PBM (`P4`) that must be exactly 128x40. Header comments (`#` to end of line) are allowed.
pub fn parse_pbm(bytes: &[u8]) -> Result<[u8; OLED_FRAME_LEN]> {
    let invalid = |msg: String| Error::InvalidConfig(format!("OLED image: {msg}"));
    let rest = bytes.strip_prefix(b"P4").ok_or_else(|| {
        invalid(format!(
            "expected a binary PBM (P4) file or a raw {OLED_FRAME_LEN}-byte frame, got {} bytes",
            bytes.len()
        ))
    })?;
    let mut pos = 0;
    let mut size = [0usize; 2];
    for field in &mut size {
        loop {
            match rest.get(pos) {
                Some(b) if b.is_ascii_whitespace() => pos += 1,
                Some(b'#') => {
                    while rest.get(pos).is_some_and(|&b| b != b'\n') {
                        pos += 1;
                    }
                }
                _ => break,
            }
        }
        let start = pos;
        while rest.get(pos).is_some_and(u8::is_ascii_digit) {
            pos += 1;
        }
        *field = std::str::from_utf8(&rest[start..pos])
            .ok()
            .and_then(|digits| digits.parse().ok())
            .ok_or_else(|| invalid("malformed PBM header".to_string()))?;
    }
    if size != [OLED_WIDTH, OLED_HEIGHT] {
        return Err(invalid(format!(
            "PBM is {}x{}, the OLED is {OLED_WIDTH}x{OLED_HEIGHT}",
            size[0], size[1]
        )));
    }
    // Exactly one whitespace byte separates the header from the raster.
    if !rest.get(pos).is_some_and(u8::is_ascii_whitespace) {
        return Err(invalid("malformed PBM header".to_string()));
    }
    let raster = &rest[pos + 1..];
    raster.try_into().map_err(|_| {
        invalid(format!(
            "PBM raster is {} bytes, a {OLED_WIDTH}x{OLED_HEIGHT} image has {OLED_FRAME_LEN}",
            raster.len()
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animation_files_hold_whole_frames_up_to_the_limit() {
        assert_eq!(animation_frames(&[0u8; OLED_FRAME_LEN * 3]).unwrap().len(), 3);
        assert!(animation_frames(&[]).is_err());
        assert!(animation_frames(&[0u8; OLED_FRAME_LEN + 1]).is_err());
        assert!(animation_frames(&vec![0u8; OLED_FRAME_LEN * (MAX_ANIMATION_FRAMES + 1)]).is_err());
        assert!(animation_frames(&vec![0u8; OLED_FRAME_LEN * MAX_ANIMATION_FRAMES]).is_ok());
    }

    /// Raster with pixels (0,0), (9,0) and (127,39) lit.
    fn three_pixels() -> [u8; OLED_FRAME_LEN] {
        let mut raster = [0u8; OLED_FRAME_LEN];
        raster[0] = 0x80; // (0,0)
        raster[1] = 0x40; // (9,0)
        raster[39 * 16 + 15] = 0x01; // (127,39)
        raster
    }

    #[test]
    fn a_glyph_lands_at_its_row_and_column() {
        let mut frame = [0u8; OLED_FRAME_LEN];
        draw_text(&mut frame, "A", 8, 2);
        let rows = glyph('A').unwrap();
        for (row, &bits) in rows.iter().enumerate() {
            assert_eq!(frame[(2 + row) * 16 + 1], bits, "row {row}");
        }
        assert!(frame[..2 * 16].iter().all(|&b| b == 0), "nothing above y = 2");
        assert!(
            frame[(2 + 16) * 16..].iter().all(|&b| b == 0),
            "nothing below the glyph"
        );
    }

    #[test]
    fn an_unaligned_glyph_spans_two_bytes() {
        let mut frame = [0u8; OLED_FRAME_LEN];
        draw_text(&mut frame, "A", 4, 0);
        let rows = glyph('A').unwrap();
        assert_eq!(frame[4 * 16], rows[4] >> 4);
        assert_eq!(frame[4 * 16 + 1], rows[4] << 4);
    }

    #[test]
    fn text_off_the_frame_is_clipped_and_unknown_characters_are_question_marks() {
        let mut clipped = [0u8; OLED_FRAME_LEN];
        draw_text(&mut clipped, "ABCDEFGHIJKLMNOPQRSTUVWXYZ", 5, 30);
        assert!(clipped.iter().any(|&b| b != 0));
        let mut unknown = [0u8; OLED_FRAME_LEN];
        draw_text(&mut unknown, "\u{e9}", 0, 0);
        let mut question = [0u8; OLED_FRAME_LEN];
        draw_text(&mut question, "?", 0, 0);
        assert_eq!(unknown, question);
    }

    fn pbm(header: &str, raster: &[u8]) -> Vec<u8> {
        let mut file = header.as_bytes().to_vec();
        file.extend_from_slice(raster);
        file
    }

    #[test]
    fn frame_from_pbm_with_comment() {
        let file = pbm("P4\n# made by hand\n128 40\n", &three_pixels());
        assert_eq!(frame_from_file(&file).unwrap(), three_pixels());
    }

    #[test]
    fn frame_from_raw_640_bytes_is_sent_as_is() {
        let raw = three_pixels();
        assert_eq!(frame_from_file(&raw).unwrap(), raw);
    }

    #[test]
    fn pbm_rejects_wrong_dimensions() {
        let err = parse_pbm(&pbm("P4 128 32\n", &[0u8; 512])).unwrap_err().to_string();
        assert!(err.contains("128x32"), "{err}");
        assert!(parse_pbm(&pbm("P4 40 128\n", &[0u8; OLED_FRAME_LEN])).is_err());
    }

    #[test]
    fn pbm_rejects_bad_header_and_short_raster() {
        assert!(parse_pbm(&pbm("P1 128 40\n", &[0u8; OLED_FRAME_LEN])).is_err());
        assert!(parse_pbm(b"P4 128").is_err());
        assert!(parse_pbm(&pbm("P4 128 40\n", &[0u8; 639])).is_err());
        assert!(frame_from_file(&[0u8; 639]).is_err());
    }

    /// One lit pixel at `(x, y)` in the row-major layout.
    fn pixel(x: usize, y: usize) -> [u8; OLED_FRAME_LEN] {
        let mut frame = [0u8; OLED_FRAME_LEN];
        frame[y * 16 + x / 8] = 0x80 >> (x % 8);
        frame
    }

    #[test]
    fn column_packing_moves_each_pixel_to_its_column_byte() {
        // (x, y, packed byte, bit)
        for (x, y, byte, bit) in [
            (0, 0, 0, 0x01),
            (127, 0, 127, 0x01),
            (0, 7, 0, 0x80),
            (0, 8, 128, 0x01),
            (0, 39, 512, 0x80),
            (127, 39, 639, 0x80),
            (9, 0, 9, 0x01),
        ] {
            let packed = column_packed(&pixel(x, y));
            let mut expected = [0u8; OLED_FRAME_LEN];
            expected[byte] = bit;
            assert_eq!(packed, expected, "({x}, {y})");
        }
        assert_eq!(column_packed(&[0xFF; OLED_FRAME_LEN]), [0xFF; OLED_FRAME_LEN]);
        let top_line = column_packed(&test_pattern());
        assert!(top_line[..128].iter().all(|&b| b == 0x01));
        assert!(top_line[128..].iter().all(|&b| b == 0));
    }

    #[test]
    fn test_pattern_is_16_lit_bytes() {
        let frame = test_pattern();
        assert!(frame[..16].iter().all(|&b| b == 0xFF));
        assert!(frame[16..].iter().all(|&b| b == 0));
    }
}
