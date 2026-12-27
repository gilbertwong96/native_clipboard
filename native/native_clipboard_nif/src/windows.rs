//! Windows clipboard backend using the Win32 clipboard API.
//!
//! Every operation opens the clipboard through [`ClipboardGuard`], which
//! closes it on drop; writes use a message-only owner window so the clipboard
//! keeps working after the call returns.

use std::time::Duration;

use windows::core::w;
use windows::Win32::Foundation::{GetLastError, GlobalFree, HANDLE, HGLOBAL, HINSTANCE, HWND};
use windows::Win32::Globalization::{MultiByteToWideChar, CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
};

use crate::clipboard::{Image, MAX_CLIPBOARD_BYTES};
use crate::error::{ClipboardError, Step, TextOrigin};
use crate::parse;

const OPEN_ATTEMPTS: usize = 10;
const OPEN_RETRY_DELAY: Duration = Duration::from_millis(5);

pub fn get_text(_display: Option<&str>) -> Result<Option<String>, ClipboardError> {
    let format = CF_UNICODETEXT.0 as u32;
    if !is_format_available(format) {
        return Ok(None);
    }

    let _clipboard = ClipboardGuard::open(None)?;
    let Some(bytes) = clipboard_bytes(format, Step::ClipboardRead)? else {
        return Ok(None);
    };

    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|&unit| unit != 0)
        .collect();
    let text = parse::utf16_to_string(&units)?;
    if text.len() > MAX_CLIPBOARD_BYTES {
        return Err(ClipboardError::TooLarge);
    }
    Ok(Some(text))
}

pub fn set_text(text: &str, _display: Option<&str>) -> Result<(), ClipboardError> {
    if text.len() > MAX_CLIPBOARD_BYTES {
        return Err(ClipboardError::TooLarge);
    }

    let bytes: Vec<u8> = parse::string_to_utf16_nul(text)
        .iter()
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    if bytes.len() > MAX_CLIPBOARD_BYTES {
        return Err(ClipboardError::TooLarge);
    }

    let window = OwnerWindow::create()?;
    let _clipboard = ClipboardGuard::open(Some(window.0))?;
    let global = allocate_global(&bytes)?;

    if unsafe { EmptyClipboard() }.is_err() {
        let error = os_error(Step::EmptyClipboard);
        unsafe {
            let _ = GlobalFree(Some(global));
        }
        return Err(error);
    }

    if unsafe { SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(global.0))) }.is_err() {
        let error = os_error(Step::SetClipboardData);
        unsafe {
            let _ = GlobalFree(Some(global));
        }
        return Err(error);
    }

    Ok(())
}

pub fn get_image(_display: Option<&str>) -> Result<Option<Image>, ClipboardError> {
    let png_format = unsafe { RegisterClipboardFormatW(w!("PNG")) };
    let png_available = png_format != 0 && is_format_available(png_format);
    let dibv5_available = is_format_available(CF_DIBV5.0 as u32);
    let dib_available = is_format_available(CF_DIB.0 as u32);
    if !png_available && !dibv5_available && !dib_available {
        return Ok(None);
    }

    let _clipboard = ClipboardGuard::open(None)?;

    if png_available {
        if let Some(data) = read_image_candidate(png_format)? {
            if !data.is_empty() {
                return Ok(Some(Image {
                    data: parse::trim_png_padding(data),
                    mime_type: "image/png",
                }));
            }
        }
    }

    let mut conversion_error = None;
    for (available, format) in [(dibv5_available, CF_DIBV5), (dib_available, CF_DIB)] {
        if available {
            if let Some(dib) = read_image_candidate(format.0 as u32)? {
                if !dib.is_empty() {
                    match dib_to_bmp_image(&dib) {
                        Ok(Some(image)) => return Ok(Some(image)),
                        Ok(None) => {}
                        Err(
                            error @ ClipboardError::OsError {
                                step: Step::ImageConvert,
                                ..
                            },
                        ) => {
                            conversion_error = Some(error);
                        }
                        Err(error) => return Err(error),
                    }
                }
            }
        }
    }

    if let Some(error) = conversion_error {
        return Err(error);
    }

    Ok(None)
}

pub fn get_file_paths(_display: Option<&str>) -> Result<Option<Vec<String>>, ClipboardError> {
    let format = CF_HDROP.0 as u32;
    if !is_format_available(format) {
        return Ok(None);
    }

    let _clipboard = ClipboardGuard::open(None)?;
    let Some(bytes) = clipboard_bytes(format, Step::ClipboardRead)? else {
        return Ok(None);
    };
    if bytes.is_empty() {
        return Ok(None);
    }

    let (wide, payload) = parse::dropfiles_payload(&bytes)?;
    let units = if wide {
        parse::utf16le_units(payload)
    } else {
        ansi_to_utf16(payload)?
    };
    let paths = parse::parse_utf16_paths(&units)?;
    if paths.is_empty() {
        return Ok(None);
    }

    let total_bytes = paths
        .iter()
        .fold(0usize, |total, path| total.saturating_add(path.len()));
    if total_bytes > MAX_CLIPBOARD_BYTES {
        return Err(ClipboardError::TooLarge);
    }

    Ok(Some(paths))
}

fn read_image_candidate(format: u32) -> Result<Option<Vec<u8>>, ClipboardError> {
    match clipboard_bytes(format, Step::ImageRead) {
        Err(ClipboardError::OsError {
            step: Step::ImageRead,
            ..
        }) => Ok(None),
        result => result,
    }
}

fn ansi_to_utf16(bytes: &[u8]) -> Result<Vec<u16>, ClipboardError> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }

    let flags = MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0);
    let length = unsafe { MultiByteToWideChar(CP_ACP, flags, bytes, None) };
    if length <= 0 {
        return Err(ClipboardError::InvalidText(TextOrigin::Clipboard));
    }

    let mut units = vec![0u16; length as usize];
    let written = unsafe { MultiByteToWideChar(CP_ACP, flags, bytes, Some(&mut units)) };
    if written <= 0 {
        return Err(ClipboardError::InvalidText(TextOrigin::Clipboard));
    }
    units.truncate(written as usize);
    Ok(units)
}

fn dib_to_bmp_image(dib: &[u8]) -> Result<Option<Image>, ClipboardError> {
    let data = parse::dib_to_bmp(dib)?;
    Ok(Some(Image {
        data,
        mime_type: "image/bmp",
    }))
}

/// Clipboard opened by this guard; closed when the guard goes out of scope.
struct ClipboardGuard;

impl ClipboardGuard {
    fn open(owner: Option<HWND>) -> Result<Self, ClipboardError> {
        for attempt in 0..OPEN_ATTEMPTS {
            if unsafe { OpenClipboard(owner) }.is_ok() {
                return Ok(Self);
            }
            if attempt + 1 < OPEN_ATTEMPTS {
                std::thread::sleep(OPEN_RETRY_DELAY);
            }
        }
        Err(os_error(Step::OpenClipboard))
    }
}

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

/// Message-only window that owns clipboard writes on this thread.
struct OwnerWindow(HWND);

impl OwnerWindow {
    fn create() -> Result<Self, ClipboardError> {
        let module =
            unsafe { GetModuleHandleW(None) }.map_err(|_| os_error(Step::CreateOwnerWindow))?;
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!(""),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(HINSTANCE(module.0)),
                None,
            )
        }
        .map_err(|_| os_error(Step::CreateOwnerWindow))?;
        Ok(Self(hwnd))
    }
}

impl Drop for OwnerWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

/// Copies a clipboard `HGLOBAL` into a byte vector, rejecting oversized values.
fn clipboard_bytes(format: u32, step: Step) -> Result<Option<Vec<u8>>, ClipboardError> {
    if !is_format_available(format) {
        return Ok(None);
    }

    let handle = unsafe { GetClipboardData(format) }.map_err(|_| os_error(step))?;
    let global = HGLOBAL(handle.0);
    let size = unsafe { GlobalSize(global) };
    if size == 0 {
        return Ok(Some(Vec::new()));
    }
    if size > MAX_CLIPBOARD_BYTES {
        return Err(ClipboardError::TooLarge);
    }

    let ptr = unsafe { GlobalLock(global) };
    if ptr.is_null() {
        return Err(os_error(step));
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), size) }.to_vec();
    unsafe {
        let _ = GlobalUnlock(global);
    }
    Ok(Some(bytes))
}

fn allocate_global(bytes: &[u8]) -> Result<HGLOBAL, ClipboardError> {
    let global = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) }
        .map_err(|_| os_error(Step::SetClipboardData))?;
    let ptr = unsafe { GlobalLock(global) };
    if ptr.is_null() {
        let error = os_error(Step::SetClipboardData);
        unsafe {
            let _ = GlobalFree(Some(global));
        }
        return Err(error);
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast::<u8>(), bytes.len());
        let _ = GlobalUnlock(global);
    }
    Ok(global)
}

fn is_format_available(format: u32) -> bool {
    unsafe { IsClipboardFormatAvailable(format) }.is_ok()
}

fn os_error(step: Step) -> ClipboardError {
    ClipboardError::OsError {
        step,
        code: unsafe { GetLastError().0 as i64 },
    }
}
