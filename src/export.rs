//! Getting the finished image out: PNG files and the clipboard.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result};
use tiny_skia::Pixmap;

/// Hidden subcommand the clipboard server runs as.
pub const CLIPBOARD_SERVER_ARG: &str = "__serve-clipboard";

pub fn encode_png(img: &Pixmap) -> Result<Vec<u8>> {
    // Pixmaps are premultiplied; for opaque pixels (every screenshot) that
    // is already plain RGBA, so skip the full-size copy.
    let demultiplied: Vec<u8>;
    let data = if img.pixels().iter().all(|p| p.alpha() == 255) {
        img.data()
    } else {
        demultiplied = img
            .pixels()
            .iter()
            .flat_map(|p| {
                let c = p.demultiply();
                [c.red(), c.green(), c.blue(), c.alpha()]
            })
            .collect();
        &demultiplied
    };
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, img.width(), img.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    enc.write_header()?.write_image_data(data)?;
    Ok(out)
}

/// `$XDG_PICTURES_DIR/Screenshots`, falling back to `~/Pictures/Screenshots`.
pub fn screenshots_dir() -> PathBuf {
    let home = crate::config::home();
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
    let pictures = std::fs::read_to_string(config.join("user-dirs.dirs"))
        .ok()
        .and_then(|s| {
            s.lines().find_map(|l| {
                let v = l.strip_prefix("XDG_PICTURES_DIR=")?.trim_matches('"');
                Some(PathBuf::from(v.replace("$HOME", &home.to_string_lossy())))
            })
        })
        .unwrap_or_else(|| home.join("Pictures"));
    pictures.join("Screenshots")
}

/// Write the PNG. `target` may be a file, a directory, `-` for stdout, or
/// `None` for the configured folder. Returns where it went.
pub fn save(png: &[u8], target: Option<&Path>, cfg: &crate::config::Save) -> Result<PathBuf> {
    if target == Some(Path::new("-")) {
        std::io::stdout().write_all(png)?;
        return Ok(PathBuf::from("-"));
    }
    let path = match target {
        Some(p) if !p.is_dir() => p.to_path_buf(),
        dir => unique_name(&dir.map(Path::to_path_buf).unwrap_or_else(|| cfg.folder()), &cfg.filename),
    };
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).with_context(|| format!("cannot create {}", parent.display()))?;
    }
    std::fs::write(&path, png).with_context(|| format!("cannot write {}", path.display()))?;
    Ok(path)
}

/// `dir/<pattern>.png`, numbered if taken. `pattern` must pass
/// [`crate::config::filename_ok`].
fn unique_name(dir: &Path, pattern: &str) -> PathBuf {
    let stamp = file_stamp(pattern);
    let mut path = dir.join(format!("{stamp}.png"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stamp}_{n}.png"));
        n += 1;
    }
    path
}

/// The file name (without `.png`) `pattern` gives right now.
pub fn file_stamp(pattern: &str) -> String {
    chrono::Local::now().format(pattern).to_string()
}

/// What goes on the clipboard.
#[derive(Clone, Copy)]
pub enum Clip {
    Png,
    Text,
}

impl Clip {
    fn arg(self) -> &'static str {
        match self {
            Clip::Png => "png",
            Clip::Text => "text",
        }
    }
}

/// Put `bytes` on the clipboard. Wayland drops a selection when its owner
/// exits, so a detached copy of this binary keeps serving it until something
/// else is copied.
pub fn copy_to_clipboard(bytes: &[u8], kind: Clip) -> Result<()> {
    let mut child = Command::new(std::env::current_exe()?)
        .args([CLIPBOARD_SERVER_ARG, kind.arg()])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .context("cannot start the clipboard server")?;
    child.stdin.take().context("no stdin")?.write_all(bytes)?;
    Ok(())
}

/// Body of the detached clipboard server: read the data on stdin and serve
/// it as `kind` (the [`Clip`] argument).
pub fn serve_clipboard(kind: Option<&str>) -> Result<()> {
    use wl_clipboard_rs::copy::{MimeType, Options, Source};
    let mut bytes = Vec::new();
    std::io::stdin().read_to_end(&mut bytes)?;
    let mime = if kind == Some(Clip::Text.arg()) { MimeType::Text } else { MimeType::Specific("image/png".into()) };
    let mut opts = Options::new();
    opts.foreground(true);
    opts.copy(Source::Bytes(bytes.into()), mime)?;
    Ok(())
}

use std::os::unix::process::CommandExt as _;
