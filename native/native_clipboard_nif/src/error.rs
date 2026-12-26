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
///
/// Each variant is constructed by one backend, so dead-code allowances are
/// scoped to the targets that do not compile that backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    OpenClipboard,
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    EmptyClipboard,
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    SetClipboardData,
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    CreateOwnerWindow,
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    ClipboardRead,
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    ImageRead,
    #[cfg_attr(
        not(any(target_os = "macos", target_os = "windows", test)),
        allow(dead_code)
    )]
    ImageConvert,
    #[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
    DroppedFilesParse,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    X11Connect,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    SelectionRequest,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    SelectionRead,
    #[allow(dead_code)] // macOS reports failed reads through other steps.
    PasteboardRead,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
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
///
/// `Input` is rejected in Elixir; `Clipboard` is produced by the native backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextOrigin {
    #[allow(dead_code)] // Validated in Elixir, so Rust never constructs it.
    Input,
    #[cfg_attr(
        not(any(target_os = "macos", target_os = "windows", target_os = "linux", test)),
        allow(dead_code)
    )]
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
///
/// Variants are constructed per backend, so dead-code allowances are scoped to
/// the targets whose backend does not build them yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardError {
    #[allow(dead_code)] // Elixir maps an unavailable backend before calling the NIF.
    Unavailable,
    #[cfg_attr(
        not(any(target_os = "windows", target_os = "linux", test)),
        allow(dead_code)
    )]
    Unsupported,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Timeout,
    #[cfg_attr(
        not(any(target_os = "macos", target_os = "windows", target_os = "linux")),
        allow(dead_code)
    )]
    TooLarge,
    #[cfg_attr(
        not(any(target_os = "macos", target_os = "windows", target_os = "linux")),
        allow(dead_code)
    )]
    OsError { step: Step, code: i64 },
    #[cfg_attr(
        not(any(target_os = "macos", target_os = "windows", target_os = "linux")),
        allow(dead_code)
    )]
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
