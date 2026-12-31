//! Accept the game's single, opaque PNG frame. Don't keep an arbitrary file
//! with a PNG prefix, ancillary metadata, or data after the image.

use std::io::Cursor;

use base64::{engine::general_purpose::STANDARD, Engine};
use flate2::{Decompress, FlushDecompress, Status};
use protocol::feedback::{MAX_SCREENSHOT_BYTES, MAX_SCREENSHOT_HEIGHT, MAX_SCREENSHOT_WIDTH};

pub(super) fn decode(encoded: &str) -> Option<Vec<u8>> {
    let bytes = STANDARD.decode(encoded).ok()?;
    if bytes.len() > MAX_SCREENSHOT_BYTES {
        return None;
    }
    let mut decoder = png::Decoder::new_with_limits(
        Cursor::new(&bytes),
        png::Limits {
            bytes: 2 * 1024 * 1024,
        },
    );
    decoder.ignore_checksums(false);
    let info = decoder.read_header_info().ok()?;
    if !(1..=MAX_SCREENSHOT_WIDTH).contains(&info.width)
        || !(1..=MAX_SCREENSHOT_HEIGHT).contains(&info.height)
        || info.bit_depth != png::BitDepth::Eight
        || info.color_type != png::ColorType::Rgb
        || info.interlaced
    {
        return None;
    }

    // PNG readers tolerate extra bytes within IDAT, even extra scanlines.
    // Require exactly one zlib stream of the expected length (one filter
    // byte per row). Its output buffer is bounded by the checked dimensions.
    let expected = (1 + 3 * info.width as usize) * info.height as usize;
    let compressed = image_data(&bytes)?;
    let mut stream = Decompress::new(true);
    let status = stream
        .decompress(
            &compressed,
            &mut vec![0; expected + 1],
            FlushDecompress::Finish,
        )
        .ok()?;
    if status != Status::StreamEnd
        || stream.total_in() != compressed.len() as u64
        || stream.total_out() != expected as u64
    {
        return None;
    }
    // Verify every row, filter and chunk checksum with the PNG decoder.
    let mut reader = decoder.read_info().ok()?;
    while reader.next_row().ok()?.is_some() {}
    reader.finish().ok()?;
    Some(bytes)
}

/// A 13-byte IHDR, consecutive IDAT chunks and a final, empty IEND.
/// The PNG decoder verifies the signature, IHDR contents and CRCs.
fn image_data(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut chunks = bytes
        .strip_prefix(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")?
        .get(17..)?;
    let mut compressed = Vec::new();
    loop {
        let len = u32::from_be_bytes(chunks.get(..4)?.try_into().ok()?) as usize;
        let end = 8_usize.checked_add(len)?;
        match chunks.get(4..8)? {
            b"IDAT" => compressed.extend_from_slice(chunks.get(8..end)?),
            b"IEND" if len == 0 && chunks.len() == 12 => return Some(compressed),
            _ => return None,
        }
        chunks = chunks.get(end.checked_add(4)?..)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32, color: png::ColorType, text: bool) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(color);
        if text {
            encoder
                .add_text_chunk("Comment".into(), "Private".into())
                .unwrap();
        }
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(&vec![
                0x80;
                width as usize * height as usize * color.samples()
            ])
            .unwrap();
        writer.finish().unwrap();
        bytes
    }

    #[test]
    fn accepts_only_bounded_complete_unadorned_rgb_frames() {
        use png::ColorType::{Rgb, Rgba};
        let valid = png(MAX_SCREENSHOT_WIDTH, MAX_SCREENSHOT_HEIGHT, Rgb, false);
        assert_eq!(decode(&STANDARD.encode(&valid)), Some(valid.clone()));
        let mut crc = valid.clone();
        crc[29] ^= 1;
        for invalid in [
            b"not an image".to_vec(),
            png(MAX_SCREENSHOT_WIDTH + 1, 1, Rgb, false),
            png(1, MAX_SCREENSHOT_HEIGHT + 1, Rgb, false),
            png(1, 1, Rgba, false),
            png(1, 1, Rgb, true),
            crc,
            valid[..valid.len() - 1].to_vec(),
            [valid.as_slice(), b"more"].concat(),
            vec![0; MAX_SCREENSHOT_BYTES + 1],
        ] {
            assert!(decode(&STANDARD.encode(invalid)).is_none());
        }
        assert!(decode("???").is_none());
    }

    #[test]
    fn rejects_trailing_data_inside_idat_even_with_a_correct_crc() {
        let mut compressed = image_data(&png(1, 1, png::ColorType::Rgb, false)).unwrap();
        compressed.extend_from_slice(b"extra");
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
        encoder.set_color(png::ColorType::Rgb);
        let mut writer = encoder.write_header().unwrap();
        writer.write_chunk(png::chunk::IDAT, &compressed).unwrap();
        writer.finish().unwrap();
        assert!(decode(&STANDARD.encode(bytes)).is_none());
    }
}
