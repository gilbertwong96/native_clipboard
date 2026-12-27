//! macOS clipboard backend using `NSPasteboard`.
//!
//! Each operation runs on the NIF's DirtyIo thread, so it opens its own
//! autorelease pool: AppKit's convenience constructors return autoreleased
//! objects and the scheduler threads are long-lived.

use objc2::class;
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSBitmapImageRepPropertyKey, NSPasteboard,
    NSPasteboardReadingOptionKey, NSPasteboardTypePNG, NSPasteboardTypeString,
    NSPasteboardTypeTIFF, NSPasteboardURLReadingFileURLsOnlyKey,
};
use objc2_foundation::{
    NSArray, NSData, NSDictionary, NSNumber, NSString, NSUTF8StringEncoding, NSURL,
};

use crate::clipboard::{Image, MAX_CLIPBOARD_BYTES};
use crate::error::{ClipboardError, Step, TextOrigin};

/// Upper bound for the decoded bitmap TIFF conversion may allocate.
const MAX_DECODED_IMAGE_BYTES: u64 = 256 * 1024 * 1024;

pub fn get_text(_display: Option<&str>) -> Result<Option<String>, ClipboardError> {
    autoreleasepool(|_| {
        let pasteboard = NSPasteboard::generalPasteboard();
        let Some(text) = pasteboard.stringForType(unsafe { NSPasteboardTypeString }) else {
            return Ok(None);
        };
        if text.len() > MAX_CLIPBOARD_BYTES {
            return Err(ClipboardError::TooLarge);
        }
        nsstring_to_utf8(&text).map(Some)
    })
}

pub fn set_text(text: &str, _display: Option<&str>) -> Result<(), ClipboardError> {
    if text.len() > MAX_CLIPBOARD_BYTES {
        return Err(ClipboardError::TooLarge);
    }

    autoreleasepool(|_| {
        let pasteboard = NSPasteboard::generalPasteboard();
        let text = NSString::from_str(text);
        pasteboard.clearContents();
        if pasteboard.setString_forType(&text, unsafe { NSPasteboardTypeString }) {
            Ok(())
        } else {
            Err(ClipboardError::OsError {
                step: Step::PasteboardWrite,
                code: 0,
            })
        }
    })
}

pub fn get_image(_display: Option<&str>) -> Result<Option<Image>, ClipboardError> {
    autoreleasepool(|_| {
        let pasteboard = NSPasteboard::generalPasteboard();

        if let Some(png) = pasteboard.dataForType(unsafe { NSPasteboardTypePNG }) {
            if let Some(image) = png_image(&png)? {
                return Ok(Some(image));
            }
        }

        let Some(tiff) = pasteboard.dataForType(unsafe { NSPasteboardTypeTIFF }) else {
            return Ok(None);
        };
        if tiff.len() > MAX_CLIPBOARD_BYTES {
            return Err(ClipboardError::TooLarge);
        }
        if let Some((width, height)) =
            crate::parse::tiff_dimensions(unsafe { tiff.as_bytes_unchecked() })
        {
            let pixels = u64::from(width).saturating_mul(u64::from(height));
            if pixels.saturating_mul(4) > MAX_DECODED_IMAGE_BYTES {
                return Err(ClipboardError::TooLarge);
            }
        }

        let bitmap = NSBitmapImageRep::imageRepWithData(&tiff).ok_or_else(conversion_error)?;
        let properties = NSDictionary::<NSBitmapImageRepPropertyKey, AnyObject>::new();
        let png = unsafe {
            bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &properties)
        }
        .ok_or_else(conversion_error)?;

        png_image(&png)
    })
}

pub fn get_file_paths(_display: Option<&str>) -> Result<Option<Vec<String>>, ClipboardError> {
    autoreleasepool(|_| {
        let pasteboard = NSPasteboard::generalPasteboard();
        let classes = NSArray::from_slice(&[class!(NSURL)]);
        let file_urls_only: Retained<AnyObject> = NSNumber::numberWithBool(true).into();
        let options: Retained<NSDictionary<NSPasteboardReadingOptionKey, AnyObject>> =
            NSDictionary::from_slices(
                &[unsafe { NSPasteboardURLReadingFileURLsOnlyKey }],
                &[&*file_urls_only],
            );

        let Some(urls) =
            (unsafe { pasteboard.readObjectsForClasses_options(&classes, Some(&options)) })
        else {
            return Ok(None);
        };

        let mut paths = Vec::with_capacity(urls.count());
        let mut total_bytes: usize = 0;
        for index in 0..urls.count() {
            let url = urls
                .objectAtIndex(index)
                .downcast::<NSURL>()
                .map_err(|_| ClipboardError::InvalidText(TextOrigin::Clipboard))?;
            let path = url
                .path()
                .ok_or(ClipboardError::InvalidText(TextOrigin::Clipboard))?;
            total_bytes = total_bytes.saturating_add(path.len());
            if total_bytes > MAX_CLIPBOARD_BYTES {
                return Err(ClipboardError::TooLarge);
            }
            paths.push(nsstring_to_utf8(&path)?);
        }

        if paths.is_empty() {
            Ok(None)
        } else {
            Ok(Some(paths))
        }
    })
}

fn png_image(png: &NSData) -> Result<Option<Image>, ClipboardError> {
    if png.is_empty() {
        return Ok(None);
    }
    if png.len() > MAX_CLIPBOARD_BYTES {
        return Err(ClipboardError::TooLarge);
    }
    Ok(Some(Image {
        data: png.to_vec(),
        mime_type: "image/png",
    }))
}

fn nsstring_to_utf8(text: &NSString) -> Result<String, ClipboardError> {
    let data = text
        .dataUsingEncoding(NSUTF8StringEncoding)
        .ok_or(ClipboardError::InvalidText(TextOrigin::Clipboard))?;
    let text = String::from_utf8(data.to_vec())
        .map_err(|_| ClipboardError::InvalidText(TextOrigin::Clipboard))?;
    if text.len() > MAX_CLIPBOARD_BYTES {
        return Err(ClipboardError::TooLarge);
    }
    Ok(text)
}

fn conversion_error() -> ClipboardError {
    ClipboardError::OsError {
        step: Step::ImageConvert,
        code: 0,
    }
}
