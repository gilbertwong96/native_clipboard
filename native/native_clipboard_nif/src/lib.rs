//! NIF boundary: maps clipboard operations to the tagged Elixir term contract.

mod clipboard;
#[cfg(target_os = "macos")]
mod darwin;
mod error;
#[cfg(target_os = "linux")]
mod linux_x11;
#[cfg(any(target_os = "windows", target_os = "linux", test))]
mod parse;
#[cfg(target_os = "windows")]
mod windows;

use rustler::types::binary::{Binary, NewBinary};
use rustler::{Atom, Env, NifResult};

use crate::clipboard::Image;
use crate::error::ClipboardError;

mod atoms {
    rustler::atoms! {
        ok,
    }
}

#[rustler::nif(schedule = "DirtyIo")]
fn get_text() -> NifResult<(Atom, Option<String>)> {
    clipboard::get_text()
        .map(|text| (atoms::ok(), text))
        .map_err(ClipboardError::into_rustler)
}

#[rustler::nif(schedule = "DirtyIo")]
fn set_text(text: String) -> NifResult<Atom> {
    clipboard::set_text(&text)
        .map(|()| atoms::ok())
        .map_err(ClipboardError::into_rustler)
}

#[rustler::nif(schedule = "DirtyIo")]
fn get_image<'a>(env: Env<'a>) -> NifResult<(Atom, Option<(Binary<'a>, &'static str)>)> {
    match clipboard::get_image().map_err(ClipboardError::into_rustler)? {
        Some(Image { data, mime_type }) => {
            let mut binary = NewBinary::new(env, data.len());
            binary.as_mut_slice().copy_from_slice(&data);
            Ok((atoms::ok(), Some((Binary::from(binary), mime_type))))
        }
        None => Ok((atoms::ok(), None)),
    }
}

#[rustler::nif(schedule = "DirtyIo")]
fn get_file_paths() -> NifResult<(Atom, Option<Vec<String>>)> {
    clipboard::get_file_paths()
        .map(|paths| (atoms::ok(), paths))
        .map_err(ClipboardError::into_rustler)
}

rustler::init!("Elixir.NativeClipboard.NIF");
