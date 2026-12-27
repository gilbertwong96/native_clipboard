//! Parsing helpers shared by the platform backends.

#[cfg(any(target_os = "windows", target_os = "linux", test))]
use crate::clipboard::MAX_CLIPBOARD_BYTES;
#[cfg(any(target_os = "windows", target_os = "linux", test))]
use crate::error::ClipboardError;
#[cfg(any(target_os = "windows", test))]
use crate::error::{Step, TextOrigin};

/// Size of the `DROPFILES` structure that precedes a `CF_HDROP` file list.
#[cfg(any(target_os = "windows", test))]
const DROPFILES_HEADER: usize = 20;

/// Size of a `BITMAPFILEHEADER` prepended to extracted DIB bytes.
#[cfg(any(target_os = "windows", test))]
const BITMAPFILEHEADER: usize = 14;

/// Size of a `BITMAPCOREHEADER`.
#[cfg(any(target_os = "windows", test))]
const BITMAPCOREHEADER: usize = 12;

/// Smallest `BITMAPINFOHEADER` size.
#[cfg(any(target_os = "windows", test))]
const BITMAPINFOHEADER: usize = 40;

#[cfg(any(target_os = "windows", test))]
const BI_BITFIELDS: u32 = 3;
#[cfg(any(target_os = "windows", test))]
const BI_ALPHABITFIELDS: u32 = 6;

/// Decodes UTF-16 code units, rejecting unpaired surrogates.
#[cfg(any(target_os = "windows", test))]
pub fn utf16_to_string(units: &[u16]) -> Result<String, ClipboardError> {
    char::decode_utf16(units.iter().copied())
        .map(|decoded| decoded.map_err(|_| ClipboardError::InvalidText(TextOrigin::Clipboard)))
        .collect()
}

/// Encodes text as UTF-16 code units with the trailing NUL Windows expects.
#[cfg(any(target_os = "windows", test))]
pub fn string_to_utf16_nul(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Splits a `CF_HDROP` payload into its wide flag and path-list bytes.
#[cfg(any(target_os = "windows", test))]
pub fn dropfiles_payload(bytes: &[u8]) -> Result<(bool, &[u8]), ClipboardError> {
    if bytes.len() < DROPFILES_HEADER {
        return Err(malformed_dropfiles());
    }

    let p_files = read_u32(bytes, 0, malformed_dropfiles)? as usize;
    let wide = read_u32(bytes, 16, malformed_dropfiles)? != 0;
    if p_files < DROPFILES_HEADER || p_files > bytes.len() || (wide && !p_files.is_multiple_of(2)) {
        return Err(malformed_dropfiles());
    }

    Ok((wide, &bytes[p_files..]))
}

/// Converts UTF-16LE bytes into code units, ignoring an odd trailing padding byte.
#[cfg(any(target_os = "windows", test))]
pub fn utf16le_units(bytes: &[u8]) -> Vec<u16> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect()
}

/// Parses a double-NUL-terminated UTF-16 path list.
#[cfg(any(target_os = "windows", test))]
pub fn parse_utf16_paths(units: &[u16]) -> Result<Vec<String>, ClipboardError> {
    let mut paths = Vec::new();
    let mut start = 0;
    loop {
        let Some(len) = units
            .get(start..)
            .and_then(|rest| rest.iter().position(|&unit| unit == 0))
        else {
            return Err(malformed_dropfiles());
        };
        if len == 0 {
            return Ok(paths);
        }
        paths.push(utf16_to_string(&units[start..start + len])?);
        start += len + 1;
    }
}

/// Parses a wide `CF_HDROP` payload into its file paths.
#[cfg(test)]
pub fn parse_dropfiles(bytes: &[u8]) -> Result<Vec<String>, ClipboardError> {
    let (wide, payload) = dropfiles_payload(bytes)?;
    if !wide {
        return Err(ClipboardError::Unsupported);
    }
    parse_utf16_paths(&utf16le_units(payload))
}

/// Truncates PNG data at the end of its IEND chunk, dropping allocator padding.
#[cfg(any(target_os = "windows", test))]
pub fn trim_png_padding(mut data: Vec<u8>) -> Vec<u8> {
    if let Some(end) = png_end(&data) {
        data.truncate(end);
    }
    data
}

#[cfg(any(target_os = "windows", test))]
fn png_end(data: &[u8]) -> Option<usize> {
    const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if data.len() < 8 || &data[..8] != PNG_SIGNATURE {
        return None;
    }

    let mut offset = 8;
    loop {
        if data.len().saturating_sub(offset) < 12 {
            return None;
        }
        let length = u32::from_be_bytes(data.get(offset..offset + 4)?.try_into().ok()?) as usize;
        let chunk_type = data.get(offset + 4..offset + 8)?;
        let end = offset.checked_add(12)?.checked_add(length)?;
        if end > data.len() {
            return None;
        }
        if chunk_type == b"IEND" {
            return Some(end);
        }
        offset = end;
    }
}

/// Wraps DIB bytes in a `BITMAPFILEHEADER` so they decode as a BMP image.
#[cfg(any(target_os = "windows", test))]
pub fn dib_to_bmp(dib: &[u8]) -> Result<Vec<u8>, ClipboardError> {
    let pixel_offset = pixel_data_offset(dib)?;
    let total_size = BITMAPFILEHEADER + dib.len();
    if total_size > MAX_CLIPBOARD_BYTES {
        return Err(ClipboardError::TooLarge);
    }

    let mut bmp = Vec::with_capacity(total_size);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&(total_size as u32).to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&((BITMAPFILEHEADER + pixel_offset) as u32).to_le_bytes());
    bmp.extend_from_slice(dib);
    Ok(bmp)
}

/// Computes the pixel data offset for a `BITMAPCOREHEADER` or `BITMAPINFOHEADER` DIB.
#[cfg(any(target_os = "windows", test))]
fn pixel_data_offset(dib: &[u8]) -> Result<usize, ClipboardError> {
    let header_size = read_u32(dib, 0, conversion_error)? as usize;

    let (palette_colors, mask_bytes) = if header_size == BITMAPCOREHEADER {
        let bpp = read_u16(dib, 10)?;
        (palette_entries(bpp), 0)
    } else if header_size >= BITMAPINFOHEADER {
        let bpp = read_u16(dib, 14)?;
        let compression = read_u32(dib, 16, conversion_error)?;
        let color_count = read_u32(dib, 32, conversion_error)?;
        let colors = if color_count == 0 {
            palette_entries(bpp) as u32
        } else {
            color_count
        };
        let masks = if header_size == BITMAPINFOHEADER {
            match compression {
                BI_BITFIELDS => 12,
                BI_ALPHABITFIELDS => 16,
                _ => 0,
            }
        } else {
            0
        };
        (colors as usize, masks)
    } else {
        return Err(conversion_error());
    };

    let palette_bytes = if header_size == BITMAPCOREHEADER {
        palette_colors * 3
    } else {
        palette_colors * 4
    };
    let pixel_offset = header_size + palette_bytes + mask_bytes;
    if pixel_offset > dib.len() {
        return Err(conversion_error());
    }
    Ok(pixel_offset)
}

#[cfg(any(target_os = "windows", test))]
fn palette_entries(bpp: u16) -> usize {
    if bpp <= 8 {
        1 << bpp
    } else {
        0
    }
}

#[cfg(any(target_os = "windows", test))]
fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, ClipboardError> {
    let end = offset.checked_add(2).ok_or_else(conversion_error)?;
    let pair = bytes.get(offset..end).ok_or_else(conversion_error)?;
    Ok(u16::from_le_bytes([pair[0], pair[1]]))
}

#[cfg(any(target_os = "windows", test))]
fn read_u32(
    bytes: &[u8],
    offset: usize,
    error: fn() -> ClipboardError,
) -> Result<u32, ClipboardError> {
    let end = offset.checked_add(4).ok_or_else(error)?;
    let quad = bytes.get(offset..end).ok_or_else(error)?;
    Ok(u32::from_le_bytes([quad[0], quad[1], quad[2], quad[3]]))
}

#[cfg(any(target_os = "windows", test))]
fn malformed_dropfiles() -> ClipboardError {
    ClipboardError::OsError {
        step: Step::DroppedFilesParse,
        code: 0,
    }
}

#[cfg(any(target_os = "windows", test))]
fn conversion_error() -> ClipboardError {
    ClipboardError::OsError {
        step: Step::ImageConvert,
        code: 0,
    }
}

/// Reads the width and height from a TIFF header (classic or BigTIFF), when present.
#[cfg(any(target_os = "macos", test))]
pub fn tiff_dimensions(data: &[u8]) -> Option<(u32, u32)> {
    if data.len() < 8 {
        return None;
    }
    let little_endian = match &data[..2] {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let read_u16 = |offset: usize| -> Option<u16> {
        let bytes = data.get(offset..offset.checked_add(2)?)?;
        Some(if little_endian {
            u16::from_le_bytes([bytes[0], bytes[1]])
        } else {
            u16::from_be_bytes([bytes[0], bytes[1]])
        })
    };
    let read_u32 = |offset: usize| -> Option<u32> {
        let bytes = data.get(offset..offset.checked_add(4)?)?;
        Some(if little_endian {
            u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
        } else {
            u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
        })
    };
    let read_u64 = |offset: usize| -> Option<u64> {
        let bytes = data.get(offset..offset.checked_add(8)?)?;
        let mut raw = [0u8; 8];
        raw.copy_from_slice(bytes);
        Some(if little_endian {
            u64::from_le_bytes(raw)
        } else {
            u64::from_be_bytes(raw)
        })
    };

    let magic = read_u16(2)?;
    let big_tiff = magic == 43;
    if magic != 42 && !big_tiff {
        return None;
    }

    let (entry_count, entries_start, entry_size, value_offset) = if big_tiff {
        let ifd_offset = usize::try_from(read_u64(8)?).ok()?;
        let entry_count = usize::try_from(read_u64(ifd_offset)?).ok()?;
        (entry_count, ifd_offset.checked_add(8)?, 20, 12)
    } else {
        let ifd_offset = read_u32(4)? as usize;
        let entry_count = read_u16(ifd_offset)? as usize;
        (entry_count, ifd_offset.checked_add(2)?, 12, 8)
    };

    let mut width = None;
    let mut height = None;
    for index in 0..entry_count {
        let entry = entries_start.checked_add(index.checked_mul(entry_size)?)?;
        if entry.checked_add(entry_size)? > data.len() {
            break;
        }
        let tag = read_u16(entry)?;
        let field_type = read_u16(entry.checked_add(2)?)?;
        let count = if big_tiff {
            read_u64(entry.checked_add(4)?)?
        } else {
            u64::from(read_u32(entry.checked_add(4)?)?)
        };
        if count != 1 {
            continue;
        }
        let value = match field_type {
            3 => read_u16(entry.checked_add(value_offset)?)? as u32,
            4 => read_u32(entry.checked_add(value_offset)?)?,
            16 if big_tiff => u32::try_from(read_u64(entry.checked_add(value_offset)?)?).ok()?,
            _ => continue,
        };
        match tag {
            256 => width = Some(value),
            257 => height = Some(value),
            _ => {}
        }
    }

    Some((width?, height?))
}

/// Decodes ISO-8859-1 (Latin-1) bytes, the encoding of the X11 `STRING` target.
#[cfg(any(target_os = "linux", test))]
pub fn latin1_to_utf8(bytes: &[u8]) -> String {
    bytes.iter().map(|&byte| char::from(byte)).collect()
}

/// Returns the index into `preferences` of the most preferred offered target.
#[cfg(any(target_os = "linux", test))]
pub fn preferred_index(offered: &[String], preferences: &[&str]) -> Option<usize> {
    preferences
        .iter()
        .position(|preferred| offered.iter().any(|target| target == preferred))
}

/// Accumulates X11 `INCR` chunks while enforcing the clipboard size cap.
#[cfg(any(target_os = "linux", test))]
pub struct IncrBuffer {
    data: Vec<u8>,
}

#[cfg(any(target_os = "linux", test))]
impl IncrBuffer {
    pub fn new() -> Self {
        Self { data: Vec::new() }
    }

    pub fn push(&mut self, chunk: &[u8]) -> Result<(), ClipboardError> {
        if self.data.len().saturating_add(chunk.len()) > MAX_CLIPBOARD_BYTES {
            return Err(ClipboardError::TooLarge);
        }
        self.data.extend_from_slice(chunk);
        Ok(())
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_to_string_decodes_ascii() {
        assert_eq!(utf16_to_string(&[0x68, 0x69]), Ok("hi".to_string()));
    }

    #[test]
    fn utf16_to_string_decodes_surrogate_pair() {
        assert_eq!(utf16_to_string(&[0xD83D, 0xDE00]), Ok("😀".to_string()));
    }

    #[test]
    fn utf16_to_string_rejects_lone_high_surrogate() {
        assert_eq!(
            utf16_to_string(&[0xD83D]),
            Err(ClipboardError::InvalidText(TextOrigin::Clipboard))
        );
    }

    #[test]
    fn utf16_to_string_rejects_lone_low_surrogate() {
        assert_eq!(
            utf16_to_string(&[0xDE00]),
            Err(ClipboardError::InvalidText(TextOrigin::Clipboard))
        );
    }

    #[test]
    fn string_to_utf16_nul_appends_terminator() {
        assert_eq!(string_to_utf16_nul("hi"), vec![0x68, 0x69, 0]);
    }

    #[test]
    fn parse_dropfiles_reads_wide_paths() {
        let bytes = dropfiles(&["C:\\a", "C:\\b"], true);

        assert_eq!(
            parse_dropfiles(&bytes),
            Ok(vec!["C:\\a".to_string(), "C:\\b".to_string()])
        );
    }

    #[test]
    fn parse_dropfiles_rejects_ansi_paths() {
        let bytes = dropfiles(&["C:\\a"], false);

        assert_eq!(parse_dropfiles(&bytes), Err(ClipboardError::Unsupported));
    }

    #[test]
    fn parse_dropfiles_rejects_offset_past_end() {
        let mut bytes = dropfiles(&["C:\\a"], true);
        bytes[0..4].copy_from_slice(&1000u32.to_le_bytes());

        assert_eq!(parse_dropfiles(&bytes), Err(malformed_dropfiles()));
    }

    #[test]
    fn parse_dropfiles_rejects_missing_double_terminator() {
        let mut bytes = dropfiles(&["C:\\a"], true);
        bytes.truncate(bytes.len() - 2);

        assert_eq!(parse_dropfiles(&bytes), Err(malformed_dropfiles()));
    }

    #[test]
    fn parse_dropfiles_ignores_trailing_odd_byte() {
        let mut bytes = dropfiles(&["C:\\a"], true);
        bytes.push(b'x');

        assert_eq!(parse_dropfiles(&bytes), Ok(vec!["C:\\a".to_string()]));
    }

    #[test]
    fn dib_to_bmp_wraps_bitmap_info_header() {
        let mut dib = vec![0u8; 40];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib[14..16].copy_from_slice(&24u16.to_le_bytes());

        let bmp = dib_to_bmp(&dib).expect("valid DIB");

        assert!(bmp.starts_with(b"BM"));
        assert_eq!(bmp.len(), 14 + dib.len());
        assert_eq!(
            u32::from_le_bytes(bmp[2..6].try_into().unwrap()),
            bmp.len() as u32
        );
        assert_eq!(u32::from_le_bytes(bmp[10..14].try_into().unwrap()), 54);
        assert_eq!(&bmp[14..], &dib[..]);
    }

    #[test]
    fn dib_to_bmp_includes_default_palette_for_eight_bpp() {
        let mut dib = vec![0u8; 40 + 1024];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib[14..16].copy_from_slice(&8u16.to_le_bytes());

        let bmp = dib_to_bmp(&dib).expect("valid DIB");

        assert_eq!(u32::from_le_bytes(bmp[10..14].try_into().unwrap()), 1078);
    }

    #[test]
    fn dib_to_bmp_wraps_bitmap_core_header() {
        let mut dib = vec![0u8; 12];
        dib[0..4].copy_from_slice(&12u32.to_le_bytes());
        dib[10..12].copy_from_slice(&24u16.to_le_bytes());

        let bmp = dib_to_bmp(&dib).expect("valid DIB");

        assert_eq!(u32::from_le_bytes(bmp[10..14].try_into().unwrap()), 26);
    }

    #[test]
    fn dib_to_bmp_offsets_bitfields_masks() {
        let mut dib = vec![0u8; 40 + 12];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib[14..16].copy_from_slice(&32u16.to_le_bytes());
        dib[16..20].copy_from_slice(&BI_BITFIELDS.to_le_bytes());

        let bmp = dib_to_bmp(&dib).expect("valid DIB");

        assert_eq!(u32::from_le_bytes(bmp[10..14].try_into().unwrap()), 14 + 52);
    }

    #[test]
    fn dib_to_bmp_offsets_alpha_bitfields_masks() {
        let mut dib = vec![0u8; 40 + 16];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib[14..16].copy_from_slice(&32u16.to_le_bytes());
        dib[16..20].copy_from_slice(&BI_ALPHABITFIELDS.to_le_bytes());

        let bmp = dib_to_bmp(&dib).expect("valid DIB");

        assert_eq!(u32::from_le_bytes(bmp[10..14].try_into().unwrap()), 14 + 56);
    }

    #[test]
    fn dib_to_bmp_rejects_unknown_header_size() {
        let mut dib = vec![0u8; 12];
        dib[0..4].copy_from_slice(&8u32.to_le_bytes());

        assert_eq!(
            dib_to_bmp(&dib),
            Err(ClipboardError::OsError {
                step: Step::ImageConvert,
                code: 0,
            })
        );
    }

    #[test]
    fn dib_to_bmp_rejects_bitmap_over_size_cap() {
        let mut dib = vec![0u8; MAX_CLIPBOARD_BYTES];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib[14..16].copy_from_slice(&24u16.to_le_bytes());

        assert_eq!(dib_to_bmp(&dib), Err(ClipboardError::TooLarge));
    }

    #[test]
    fn latin1_to_utf8_decodes_high_bytes() {
        assert_eq!(latin1_to_utf8(&[0x68, 0xE9]), "hé");
    }

    #[test]
    fn preferred_index_returns_the_matching_preference() {
        let offered = ["image/jpeg".to_string(), "image/png".to_string()];

        assert_eq!(
            preferred_index(&offered, &["image/png", "image/jpeg"]),
            Some(0)
        );
    }

    #[test]
    fn preferred_index_returns_none_for_unsupported_offers() {
        let offered = ["image/avif".to_string()];

        assert_eq!(
            preferred_index(&offered, &["image/png", "image/jpeg"]),
            None
        );
    }

    #[test]
    fn incr_buffer_assembles_chunks() {
        let mut buffer = IncrBuffer::new();

        assert_eq!(buffer.push(b"ab"), Ok(()));
        assert_eq!(buffer.push(b"cd"), Ok(()));
        assert_eq!(buffer.into_bytes(), b"abcd");
    }

    #[test]
    fn incr_buffer_accepts_the_size_cap_and_rejects_more() {
        let mut buffer = IncrBuffer::new();
        buffer
            .push(&vec![0u8; MAX_CLIPBOARD_BYTES])
            .expect("exactly the cap is accepted");

        assert_eq!(buffer.push(b"x"), Err(ClipboardError::TooLarge));
        assert_eq!(buffer.into_bytes().len(), MAX_CLIPBOARD_BYTES);
    }

    #[test]
    fn parse_dropfiles_rejects_unaligned_wide_offset() {
        let mut bytes = dropfiles(&["C:\\a"], true);
        bytes[0..4].copy_from_slice(&21u32.to_le_bytes());

        assert_eq!(parse_dropfiles(&bytes), Err(malformed_dropfiles()));
    }

    #[test]
    fn trim_png_padding_removes_bytes_after_iend() {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend_from_slice(&[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82]);
        png.extend_from_slice(&[0, 0, 0]);

        assert_eq!(trim_png_padding(png.clone()), png[..20].to_vec());
    }

    #[test]
    fn trim_png_padding_keeps_malformed_data() {
        let data = b"not a png".to_vec();

        assert_eq!(trim_png_padding(data.clone()), data);
    }

    #[test]
    fn tiff_dimensions_reads_little_endian_tags() {
        let mut data = vec![0u8; 8 + 2 + 24];
        data[..2].copy_from_slice(b"II");
        data[2..4].copy_from_slice(&42u16.to_le_bytes());
        data[4..8].copy_from_slice(&8u32.to_le_bytes());
        data[8..10].copy_from_slice(&2u16.to_le_bytes());
        data[10..12].copy_from_slice(&256u16.to_le_bytes());
        data[12..14].copy_from_slice(&3u16.to_le_bytes());
        data[14..18].copy_from_slice(&1u32.to_le_bytes());
        data[18..20].copy_from_slice(&640u16.to_le_bytes());
        data[22..24].copy_from_slice(&257u16.to_le_bytes());
        data[24..26].copy_from_slice(&3u16.to_le_bytes());
        data[26..30].copy_from_slice(&1u32.to_le_bytes());
        data[30..32].copy_from_slice(&480u16.to_le_bytes());

        assert_eq!(tiff_dimensions(&data), Some((640, 480)));
    }

    #[test]
    fn tiff_dimensions_reads_big_tiff_tags() {
        let mut data = vec![0u8; 16 + 8 + 40];
        data[..2].copy_from_slice(b"II");
        data[2..4].copy_from_slice(&43u16.to_le_bytes());
        data[4..6].copy_from_slice(&8u16.to_le_bytes());
        data[8..16].copy_from_slice(&16u64.to_le_bytes());
        data[16..24].copy_from_slice(&2u64.to_le_bytes());
        // width = 1920 (SHORT inline)
        data[24..26].copy_from_slice(&256u16.to_le_bytes());
        data[26..28].copy_from_slice(&3u16.to_le_bytes());
        data[28..36].copy_from_slice(&1u64.to_le_bytes());
        data[36..38].copy_from_slice(&1920u16.to_le_bytes());
        // height = 1080 (SHORT inline)
        data[44..46].copy_from_slice(&257u16.to_le_bytes());
        data[46..48].copy_from_slice(&3u16.to_le_bytes());
        data[48..56].copy_from_slice(&1u64.to_le_bytes());
        data[56..58].copy_from_slice(&1080u16.to_le_bytes());

        assert_eq!(tiff_dimensions(&data), Some((1920, 1080)));
    }

    #[test]
    fn tiff_dimensions_ignores_non_tiff_data() {
        assert_eq!(tiff_dimensions(b"not a tiff"), None);
    }

    fn dropfiles(paths: &[&str], wide: bool) -> Vec<u8> {
        let mut bytes = vec![0u8; DROPFILES_HEADER];
        bytes[0..4].copy_from_slice(&(DROPFILES_HEADER as u32).to_le_bytes());
        bytes[16..20].copy_from_slice(&(u32::from(wide)).to_le_bytes());
        for path in paths {
            for unit in path.encode_utf16() {
                bytes.extend_from_slice(&unit.to_le_bytes());
            }
            bytes.extend_from_slice(&0u16.to_le_bytes());
        }
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes
    }
}
