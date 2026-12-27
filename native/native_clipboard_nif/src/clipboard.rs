//! Clipboard operations shared by the platform backends.
//!
//! Each function dispatches to the backend for the target platform; targets
//! without a backend return `Unsupported`.

use crate::error::ClipboardError;

/// Maximum accepted clipboard value size: 50 MiB.
///
/// Compiled for the targets that have a backend and for tests, which exercise
/// the parsers against the same cap.
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux", test))]
pub const MAX_CLIPBOARD_BYTES: usize = 50 * 1024 * 1024;

pub struct Image {
    pub data: Vec<u8>,
    pub mime_type: &'static str,
}

#[cfg(target_os = "macos")]
pub fn get_text(display: Option<&str>) -> Result<Option<String>, ClipboardError> {
    crate::darwin::get_text(display)
}

#[cfg(target_os = "windows")]
pub fn get_text(display: Option<&str>) -> Result<Option<String>, ClipboardError> {
    crate::windows::get_text(display)
}

#[cfg(target_os = "linux")]
pub fn get_text(display: Option<&str>) -> Result<Option<String>, ClipboardError> {
    crate::linux_x11::get_text(display)
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub fn get_text(_display: Option<&str>) -> Result<Option<String>, ClipboardError> {
    Err(ClipboardError::Unsupported)
}

#[cfg(target_os = "macos")]
pub fn set_text(text: &str, display: Option<&str>) -> Result<(), ClipboardError> {
    crate::darwin::set_text(text, display)
}

#[cfg(target_os = "windows")]
pub fn set_text(text: &str, display: Option<&str>) -> Result<(), ClipboardError> {
    crate::windows::set_text(text, display)
}

#[cfg(target_os = "linux")]
pub fn set_text(text: &str, display: Option<&str>) -> Result<(), ClipboardError> {
    crate::linux_x11::set_text(text, display)
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub fn set_text(_text: &str, _display: Option<&str>) -> Result<(), ClipboardError> {
    Err(ClipboardError::Unsupported)
}

#[cfg(target_os = "macos")]
pub fn get_image(display: Option<&str>) -> Result<Option<Image>, ClipboardError> {
    crate::darwin::get_image(display)
}

#[cfg(target_os = "windows")]
pub fn get_image(display: Option<&str>) -> Result<Option<Image>, ClipboardError> {
    crate::windows::get_image(display)
}

#[cfg(target_os = "linux")]
pub fn get_image(display: Option<&str>) -> Result<Option<Image>, ClipboardError> {
    crate::linux_x11::get_image(display)
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub fn get_image(_display: Option<&str>) -> Result<Option<Image>, ClipboardError> {
    Err(ClipboardError::Unsupported)
}

#[cfg(target_os = "macos")]
pub fn get_file_paths(display: Option<&str>) -> Result<Option<Vec<String>>, ClipboardError> {
    crate::darwin::get_file_paths(display)
}

#[cfg(target_os = "windows")]
pub fn get_file_paths(display: Option<&str>) -> Result<Option<Vec<String>>, ClipboardError> {
    crate::windows::get_file_paths(display)
}

#[cfg(target_os = "linux")]
pub fn get_file_paths(display: Option<&str>) -> Result<Option<Vec<String>>, ClipboardError> {
    crate::linux_x11::get_file_paths(display)
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub fn get_file_paths(_display: Option<&str>) -> Result<Option<Vec<String>>, ClipboardError> {
    Err(ClipboardError::Unsupported)
}
