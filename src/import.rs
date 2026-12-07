//! Bringing images in: from a file, the clipboard, a drag-and-drop or the
//! desktop's file dialog.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use tiny_skia::{Pixmap, PremultipliedColorU8};
use wl_clipboard_rs::paste::{self, ClipboardType, MimeType, Seat};
use zbus::{OwnedVariant, Variant};

/// Decode PNG, JPEG or SVG bytes (sniffed from the content) into a pixmap.
pub fn decode(bytes: &[u8]) -> Result<Pixmap> {
    if bytes.starts_with(b"\x89PNG") {
        Pixmap::decode_png(bytes).context("decoding the PNG")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        decode_jpeg(bytes).context("decoding the JPEG")
    } else if looks_like_svg(bytes) {
        decode_svg(bytes).context("drawing the SVG")
    } else {
        bail!("unsupported image format (PNG, JPEG or SVG only)")
    }
}

/// An `<svg` tag near the start, after any XML prolog or comments.
fn looks_like_svg(bytes: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]);
    head.trim_start_matches('\u{feff}').trim_start().starts_with('<') && head.contains("<svg")
}

/// Shortest side an SVG is drawn at, so small icons arrive big enough to mark
/// up; larger drawings keep their own size, up to a sane maximum.
const SVG_MIN: f32 = 1024.0;
const SVG_MAX: f32 = 8192.0;

/// How every SVG is read: text in it uses the bundled font, so drawings look
/// the same on any machine and no system fonts are needed.
pub fn svg_options() -> resvg::usvg::Options<'static> {
    use resvg::usvg::{self, fontdb::Database};
    static FONTS: std::sync::LazyLock<std::sync::Arc<Database>> = std::sync::LazyLock::new(|| {
        let mut db = Database::new();
        db.load_font_data(crate::ui::text::DATA.to_vec());
        for set in [Database::set_serif_family, Database::set_sans_serif_family, Database::set_monospace_family] {
            set(&mut db, crate::ui::text::BUILTIN_FONT);
        }
        std::sync::Arc::new(db)
    });
    usvg::Options { font_family: crate::ui::text::BUILTIN_FONT.into(), fontdb: FONTS.clone(), ..usvg::Options::default() }
}

fn decode_svg(bytes: &[u8]) -> Result<Pixmap> {
    let tree = resvg::usvg::Tree::from_data(bytes, &svg_options())?;
    let size = tree.size();
    let short = size.width().min(size.height());
    let long = size.width().max(size.height());
    let k = (SVG_MIN / short).max(1.0).min(SVG_MAX / long);
    let (w, h) = ((size.width() * k).ceil() as u32, (size.height() * k).ceil() as u32);
    let mut px = Pixmap::new(w, h).context("the SVG has no size")?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(k, k), &mut px.as_mut());
    Ok(px)
}

fn decode_jpeg(bytes: &[u8]) -> Result<Pixmap> {
    use zune_jpeg::JpegDecoder;
    use zune_jpeg::zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};

    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    let rgba = decoder.decode().map_err(|e| anyhow!("{e:?}"))?;
    let info = decoder.info().context("no image info")?;
    let mut pixmap = Pixmap::new(info.width.into(), info.height.into()).context("image has no pixels")?;
    // JPEG has no alpha, so straight RGBA is already premultiplied.
    for (dst, px) in pixmap.pixels_mut().iter_mut().zip(rgba.as_chunks::<4>().0) {
        *dst = PremultipliedColorU8::from_rgba(px[0], px[1], px[2], 255).context("bad pixel")?;
    }
    Ok(pixmap)
}

/// Read and decode an image file.
pub fn load_file(path: &Path) -> Result<Pixmap> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    decode(&bytes).with_context(|| path.display().to_string())
}

/// The image on the Wayland clipboard: PNG, else JPEG, else SVG, else the first file in
/// a copied `text/uri-list` that decodes.
pub fn paste() -> Result<Pixmap> {
    let types = paste::get_mime_types(ClipboardType::Regular, Seat::Unspecified).context("reading the clipboard")?;
    let read = |mime: &str| clipboard(MimeType::Specific(mime)).with_context(|| format!("reading {mime} from the clipboard"));
    for mime in ["image/png", "image/jpeg", "image/svg+xml"] {
        if types.contains(mime) {
            return decode(&read(mime)?);
        }
    }
    if types.contains("text/uri-list") {
        let list = String::from_utf8_lossy(&read("text/uri-list")?).into_owned();
        if let Some(pixmap) = uri_paths(&list).iter().find_map(|p| load_file(p).ok()) {
            return Ok(pixmap);
        }
    }
    bail!("the clipboard holds no image")
}

/// The clipboard's contents as `mime`.
pub fn clipboard(mime: MimeType) -> Result<Vec<u8>> {
    let (mut pipe, _) = paste::get_contents(ClipboardType::Regular, Seat::Unspecified, mime)?;
    let mut data = Vec::new();
    pipe.read_to_end(&mut data)?;
    Ok(data)
}

/// Ask the desktop's file dialog (xdg-desktop-portal) for an image. `None`
/// when the user cancels. Blocks until the dialog closes.
pub fn pick_file() -> Result<Option<PathBuf>> {
    zbus::block_on(pick_file_async())
}

async fn pick_file_async() -> Result<Option<PathBuf>> {
    use std::future::poll_fn;
    use std::pin::Pin;
    use zbus::export::futures_core::Stream;

    const DEST: &str = "org.freedesktop.portal.Desktop";
    let conn = zbus::Connection::session().await.context("no D-Bus session bus")?;

    // The Request object's path is predictable from our bus name and a token,
    // so subscribe to its Response before calling and the reply can't be missed.
    let sender = conn.unique_name().context("no bus name")?.trim_start_matches(':').replace('.', "_");
    let token = format!("waytorch{}", std::process::id());
    let request_path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    let request = zbus::Proxy::new(&conn, DEST, request_path, "org.freedesktop.portal.Request").await?;
    let mut responses = request.receive_signal("Response").await?;

    // Filter rule type 1 is a MIME type (0 would be a glob).
    let filters = vec![("Images", vec![(1u32, "image/png"), (1u32, "image/jpeg"), (1u32, "image/svg+xml")])];
    let options = HashMap::from([("handle_token", Variant::from(token.as_str())), ("filters", Variant::from(filters))]);
    let portal = zbus::Proxy::new(&conn, DEST, "/org/freedesktop/portal/desktop", "org.freedesktop.portal.FileChooser").await?;
    portal.call_method("OpenFile", &("", "Open an image", options)).await.map_err(|e| match e {
        zbus::Error::MethodError(ref name, ..) if matches!(name.as_str(), "org.freedesktop.DBus.Error.ServiceUnknown" | "org.freedesktop.DBus.Error.NameHasNoOwner") => {
            anyhow!("no file dialog is available (an xdg-desktop-portal backend such as xdg-desktop-portal-gtk is needed)")
        }
        e => anyhow!(e).context("opening the file dialog"),
    })?;

    let msg = poll_fn(|cx| Pin::new(&mut responses).poll_next(cx)).await.context("the file dialog went away")?;
    let (code, results): (u32, HashMap<String, OwnedVariant>) = msg.body().deserialize().context("odd portal response")?;
    if code != 0 {
        return Ok(None);
    }
    let uris = results.get("uris").and_then(|v| Vec::<String>::try_from(v.try_clone().ok()?).ok()).unwrap_or_default();
    Ok(uris.iter().find_map(|u| uri_paths(u).into_iter().next()))
}

/// Local file paths in a `text/uri-list` (what file managers put on the
/// clipboard and in drags). Comments and non-`file://` URIs are skipped.
pub fn uri_paths(list: &str) -> Vec<PathBuf> {
    list.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.strip_prefix("file://"))
        // `file://host/path`: only the local host (empty or localhost) is ours.
        .filter_map(|l| l.strip_prefix("localhost").unwrap_or(l).strip_prefix('/').map(|p| format!("/{p}")))
        .filter_map(|p| percent_decode(&p))
        .map(PathBuf::from)
        .collect()
}

fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const JPEG_HEX: &str = "ffd8ffe000104a46494600010100000100010000ffdb0043000302020302020303030304030304050805050404050a070706080c0a0c0c0b0a0b0b0d0e12100d0e110e0b0b1016101113141515150c0f171816141812141514ffdb00430103040405040509050509140d0b0d1414141414141414141414141414141414141414141414141414141414141414141414141414141414141414141414141414ffc00011080002000303011100021101031101ffc40014000100000000000000000000000000000008ffc40014100100000000000000000000000000000000ffc4001501010100000000000000000000000000000709ffc40014110100000000000000000000000000000000ffda000c03010002110311003f003a03154dffd9";

    #[test]
    fn svg_is_drawn_big_enough_to_mark_up() {
        let svg = br##"<?xml version="1.0"?>
<!-- a red square -->
<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="10" height="10" fill="#ff0000"/><text x="12" y="9" font-size="8">A</text></svg>"##;
        let px = decode(svg).unwrap();
        assert_eq!((px.width(), px.height()), (2048, 1024));
        let c = px.pixel(100, 100).unwrap();
        assert_eq!((c.red(), c.green(), c.blue(), c.alpha()), (255, 0, 0, 255));
        // The text drew with the bundled font: something dark-ish in its box.
        assert!((1250..2000).any(|x| (100..900).any(|y| px.pixel(x, y).unwrap().alpha() > 0)));
    }

    #[test]
    fn uri_lists_become_local_paths() {
        let list = "# from nautilus\r\nfile:///home/me/My%20Shots/a.png\r\nhttps://example.com/b.png\r\nfile://localhost/tmp/c.jpg\nfile://otherhost/d.png\n";
        assert_eq!(uri_paths(list), [PathBuf::from("/home/me/My Shots/a.png"), PathBuf::from("/tmp/c.jpg")]);
        assert!(uri_paths("file:///bad%zz").is_empty());
    }

    #[test]
    fn png_round_trips() {
        let mut src = Pixmap::new(3, 2).unwrap();
        src.fill(tiny_skia::Color::from_rgba8(10, 20, 30, 255));
        let out = decode(&src.encode_png().unwrap()).unwrap();
        assert_eq!((out.width(), out.height()), (3, 2));
        assert_eq!(out.data(), src.data());
    }

    #[test]
    fn jpeg_decodes_opaque() {
        // 3x2 solid red, made with ImageMagick.
        let jpeg: Vec<u8> = (0..JPEG_HEX.len()).step_by(2).map(|i| u8::from_str_radix(&JPEG_HEX[i..i + 2], 16).unwrap()).collect();
        let out = decode(&jpeg).unwrap();
        assert_eq!((out.width(), out.height()), (3, 2));
        let px = out.pixels()[0];
        assert!(px.red() > 240 && px.green() < 15 && px.blue() < 15 && px.alpha() == 255);
    }

    #[test]
    fn other_formats_are_refused() {
        let err = decode(b"GIF89a....").unwrap_err().to_string();
        assert_eq!(err, "unsupported image format (PNG, JPEG or SVG only)");
        assert!(decode(&[]).is_err());
    }
}
