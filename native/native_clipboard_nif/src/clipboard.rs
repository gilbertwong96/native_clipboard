//! Clipboard operations shared by the platform backends.
//!
//! The scaffold returns `Unsupported` for every operation so the NIF contract
//! can be exercised before the platform backends exist.

use crate::error::ClipboardError;

/// Maximum accepted clipboard value size: 50 MiB.
#[allow(dead_code)] // Enforced by the platform readers; the scaffold has none yet.
pub const MAX_CLIPBOARD_BYTES: usize = 50 * 1024 * 1024;

pub struct Image {
    pub data: Vec<u8>,
    pub mime_type: &'static str,
}

pub fn get_text() -> Result<Option<String>, ClipboardError> {
    Err(ClipboardError::Unsupported)
}

pub fn set_text(_text: &str) -> Result<(), ClipboardError> {
    Err(ClipboardError::Unsupported)
}

pub fn get_image() -> Result<Option<Image>, ClipboardError> {
    Err(ClipboardError::Unsupported)
}

pub fn get_file_paths() -> Result<Option<Vec<String>>, ClipboardError> {
    Err(ClipboardError::Unsupported)
}
