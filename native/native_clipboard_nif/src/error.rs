//! Error contract shared by every platform backend.
//!
//! Each variant encodes to the public Elixir error term documented in
//! `DESIGN.md`, so Rust call sites only name the failure and never build terms.

use rustler::{Atom, Encoder, Env, Term};

mod atoms {
    rustler::atoms! {
        unavailable,
        unsupported,
        timeout,
        too_large,
        os_error,
        invalid_text,
        input,
        clipboard,
        open_clipboard,
        empty_clipboard,
        set_clipboard_data,
        create_owner_window,
        clipboard_read,
        image_read,
        image_convert,
        dropped_files_parse,
        x11_connect,
        selection_request,
        selection_read,
        pasteboard_read,
        pasteboard_write,
    }
}

/// Native operation that failed, reported as the first element of `os_error`.
#[allow(dead_code)] // Platform backends construct a subset; the rest land with later backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    OpenClipboard,
    EmptyClipboard,
    SetClipboardData,
    CreateOwnerWindow,
    ClipboardRead,
    ImageRead,
    ImageConvert,
    DroppedFilesParse,
    X11Connect,
    SelectionRequest,
    SelectionRead,
    PasteboardRead,
    PasteboardWrite,
}

impl Step {
    fn as_atom(self) -> Atom {
        match self {
            Step::OpenClipboard => atoms::open_clipboard(),
            Step::EmptyClipboard => atoms::empty_clipboard(),
            Step::SetClipboardData => atoms::set_clipboard_data(),
            Step::CreateOwnerWindow => atoms::create_owner_window(),
            Step::ClipboardRead => atoms::clipboard_read(),
            Step::ImageRead => atoms::image_read(),
            Step::ImageConvert => atoms::image_convert(),
            Step::DroppedFilesParse => atoms::dropped_files_parse(),
            Step::X11Connect => atoms::x11_connect(),
            Step::SelectionRequest => atoms::selection_request(),
            Step::SelectionRead => atoms::selection_read(),
            Step::PasteboardRead => atoms::pasteboard_read(),
            Step::PasteboardWrite => atoms::pasteboard_write(),
        }
    }
}

impl Encoder for Step {
    fn encode<'a>(&self, env: Env<'a>) -> Term<'a> {
        self.as_atom().encode(env)
    }
}

/// Side that produced invalid text.
#[allow(dead_code)] // Clipboard is constructed by the backend; Input is validated in Elixir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextOrigin {
    Input,
    Clipboard,
}

impl TextOrigin {
    fn as_atom(self) -> Atom {
        match self {
            TextOrigin::Input => atoms::input(),
            TextOrigin::Clipboard => atoms::clipboard(),
        }
    }
}

impl Encoder for TextOrigin {
    fn encode<'a>(&self, env: Env<'a>) -> Term<'a> {
        self.as_atom().encode(env)
    }
}

/// Failure returned by a clipboard operation.
#[allow(dead_code)] // Platform backends construct a subset; the rest land with later backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardError {
    Unavailable,
    Unsupported,
    Timeout,
    TooLarge,
    OsError { step: Step, code: i64 },
    InvalidText(TextOrigin),
}

impl ClipboardError {
    /// Turns the error into the `{:error, reason}` term Rustler returns to Elixir.
    pub fn into_rustler(self) -> rustler::Error {
        rustler::Error::Term(Box::new(self))
    }
}

impl Encoder for ClipboardError {
    fn encode<'a>(&self, env: Env<'a>) -> Term<'a> {
        match self {
            ClipboardError::Unavailable => atoms::unavailable().encode(env),
            ClipboardError::Unsupported => atoms::unsupported().encode(env),
            ClipboardError::Timeout => atoms::timeout().encode(env),
            ClipboardError::TooLarge => atoms::too_large().encode(env),
            ClipboardError::OsError { step, code } => {
                (atoms::os_error(), (*step, *code)).encode(env)
            }
            ClipboardError::InvalidText(origin) => (atoms::invalid_text(), *origin).encode(env),
        }
    }
}
