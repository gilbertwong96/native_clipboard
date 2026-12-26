//! Parsing helpers shared by the platform backends.

use crate::clipboard::MAX_CLIPBOARD_BYTES;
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

/// Parses a `CF_HDROP` payload into its file paths.
#[cfg(any(target_os = "windows", test))]
pub fn parse_dropfiles(bytes: &[u8]) -> Result<Vec<String>, ClipboardError> {
    if bytes.len() < DROPFILES_HEADER {
        return Err(malformed_dropfiles());
    }

    let p_files = read_u32(bytes, 0, malformed_dropfiles)? as usize;
    let wide = read_u32(bytes, 16, malformed_dropfiles)?;
    if wide == 0 {
        return Err(ClipboardError::Unsupported);
    }
    if p_files < DROPFILES_HEADER || p_files > bytes.len() {
        return Err(malformed_dropfiles());
    }

    let units: Vec<u16> = bytes[p_files..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();

    let mut paths = Vec::new();
    let mut start = 0;
    loop {
        let Some(len) = units[start..].iter().position(|&unit| unit == 0) else {
            return Err(malformed_dropfiles());
        };
        if len == 0 {
            return Ok(paths);
        }
        paths.push(utf16_to_string(&units[start..start + len])?);
        start += len + 1;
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
    let pair = bytes.get(offset..offset + 2).ok_or_else(conversion_error)?;
    Ok(u16::from_le_bytes([pair[0], pair[1]]))
}

#[cfg(any(target_os = "windows", test))]
fn read_u32(
    bytes: &[u8],
    offset: usize,
    error: fn() -> ClipboardError,
) -> Result<u32, ClipboardError> {
    let quad = bytes.get(offset..offset + 4).ok_or_else(error)?;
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
