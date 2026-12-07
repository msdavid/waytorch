mod capture;
mod config;
mod editor;
mod export;
mod geom;
mod import;
mod overlay;
mod picker;
mod settings;
mod ui;
mod wl;
mod wm;

use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};

use geom::{Rect, Shot};
use overlay::Pick;

/// Screenshots for Hyprland, Sway, niri and other wlroots-style compositors:
/// pick an area, mark it up, copy or save it.
///
/// With no command it does what the settings say (dragging a region, unless
/// changed); with just `-o NAME` it takes that monitor. Settings live in
/// ~/.config/waytorch/config.toml; `waytorch config` edits them.
#[derive(Parser)]
#[command(version, args_conflicts_with_subcommands = false)]
struct Cli {
    #[command(subcommand)]
    mode: Option<Mode>,
    /// Take this monitor (implies `screen`). Names as in `hyprctl monitors`,
    /// `swaymsg -t get_outputs` or `niri msg outputs`
    /// (a bare `-o` lists them)
    #[arg(short, long, global = true, value_name = "NAME", num_args = 0..=1, default_missing_value = "")]
    output: Option<String>,
    /// Wait this many seconds before capturing [default: from the settings]
    #[arg(short, long, global = true, value_name = "SECONDS", value_parser = clap::value_parser!(u32).range(0..=600))]
    delay: Option<u32>,
    #[command(flatten)]
    out: OutArgs,
}

#[derive(Subcommand)]
enum Mode {
    /// Drag a region, or click a window or monitor
    Region,
    /// Every monitor as one image
    Full,
    /// One monitor (the focused one unless -o is given)
    Screen,
    /// Click a window to take just that window, even where others cover it
    Window {
        /// Take the focused window, no clicking
        #[arg(short, long)]
        active: bool,
    },
    /// Pick a colour from anywhere on screen; prints and copies its #RRGGBB
    Pick,
    /// Open the settings window
    Config,
    /// Open an image file (PNG, JPEG or SVG) in the editor
    Edit {
        /// The image to mark up
        file: PathBuf,
    },
    /// `pick` without the clipboard, for the editor's eyedropper.
    #[command(name = PICK_QUIET_ARG, hide = true)]
    PickQuiet,
}

pub const PICK_QUIET_ARG: &str = "__pick-quiet";

#[derive(Args)]
struct OutArgs {
    /// Skip the editor and output the capture straight away
    #[arg(short = 'n', long, global = true)]
    no_edit: bool,
    /// Save here: a file, a directory, or `-` for stdout
    /// [default: the settings' folder, else $XDG_PICTURES_DIR/Screenshots]
    #[arg(short, long, global = true, value_name = "PATH")]
    path: Option<PathBuf>,
    /// With --no-edit, copy to the clipboard (with neither -c nor -p it saves and copies)
    #[arg(short, long, global = true)]
    copy: bool,
}

fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() == Some(export::CLIPBOARD_SERVER_ARG) {
        return report(export::serve_clipboard(std::env::args().nth(2).as_deref()));
    }
    report(run(Cli::parse()))
}

fn report(r: Result<()>) -> ExitCode {
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("waytorch: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<()> {
    let (cfg, problem) = config::load();
    if matches!(cli.mode, Some(Mode::Config)) {
        return settings::run(cfg, problem);
    }
    if let Some(p) = problem {
        eprintln!("waytorch: using default settings: {p}");
    }
    if let Some(Mode::Edit { file }) = &cli.mode {
        anyhow::ensure!(cli.output.is_none(), "-o picks a monitor to capture, so it does not go with `edit`");
        return edit_file(file, cli.out.path.clone(), &cfg);
    }
    let mode = match (cli.mode, &cli.output) {
        (None, Some(_)) => Mode::Screen,
        (Some(Mode::Full | Mode::Region | Mode::Window { .. } | Mode::Pick | Mode::PickQuiet | Mode::Config | Mode::Edit { .. }), Some(_)) => {
            bail!("-o picks a monitor, so it goes with `screen` (or on its own)")
        }
        (Some(mode), _) => mode,
        (None, None) => match cfg.capture.mode {
            config::Mode::Region => Mode::Region,
            config::Mode::Full => Mode::Full,
            config::Mode::Screen => Mode::Screen,
        },
    };
    // Check the name before capturing: a typo should not cost a capture,
    // and the list works even while the monitors sleep.
    if let Some(name) = &cli.output {
        let names = capture::monitor_names()?;
        if !names.contains(name) {
            let what = if name.is_empty() { "-o needs a monitor name".to_string() } else { format!("no monitor named {name}") };
            bail!("{what}; available: {}", names.join(", "));
        }
    }
    // The eyedropper is mid-edit: no countdown.
    countdown(if matches!(mode, Mode::PickQuiet) { 0 } else { cli.delay.unwrap_or(cfg.capture.delay) });
    // Ask the compositor for its windows while the screens are captured.
    let windows = std::thread::spawn(wm::visible_windows);
    let shots = Rc::new(capture::capture_all(cfg.capture.protocol)?);
    if let Mode::Pick | Mode::PickQuiet = mode {
        return pick_color(shots, matches!(mode, Mode::Pick));
    }
    let pick = match mode {
        Mode::Full => Pick::Region(geom::desktop(&shots)),
        Mode::Screen => Pick::Region(monitor_rect(&shots, cli.output)?),
        Mode::Config | Mode::Edit { .. } | Mode::Pick | Mode::PickQuiet => unreachable!("handled above"),
        Mode::Window { active: true } => {
            let windows = windows.join().unwrap_or_default();
            Pick::Window(windows.into_iter().find(|w| w.focused).context("no focused window on screen")?)
        }
        Mode::Region | Mode::Window { .. } => {
            let windows_only = matches!(mode, Mode::Window { .. });
            match pick_region(shots.clone(), windows.join().unwrap_or_default(), windows_only, cfg.capture.dim)? {
                Some(p) => p,
                None => return Ok(()), // cancelled
            }
        }
    };
    let region = pick.rect();
    let image = match &pick {
        Pick::Window(w) => window_image(w, &shots)?,
        Pick::Region(r) => geom::compose(&shots, *r).context("the region is outside every monitor")?,
    };
    let o = &cli.out;
    if !o.no_edit {
        // Open on the monitor the capture came from, sized to show it at 100 %.
        let (cx, cy) = region.center();
        let home = shots.iter().find(|s| s.rect.contains(cx, cy)).or(shots.first()).context("no monitors")?;
        let monitor = capture::Monitor { name: home.name.clone(), rect: home.rect, scale: home.scale() };
        let img_scale = image.width() as f64 / region.w;
        return edit(&monitor, image, img_scale, o.path.clone(), &cfg);
    }
    let png = export::encode_png(&image)?;
    if o.copy || o.path.is_none() {
        export::copy_to_clipboard(&png, export::Clip::Png)?;
    }
    if o.path.is_some() || !o.copy {
        print_saved(&export::save(&png, o.path.as_deref(), &cfg.save)?);
    }
    Ok(())
}

fn print_saved(path: &std::path::Path) {
    if path.as_os_str() != "-" {
        println!("{}", path.display());
    }
}

/// Freeze every monitor and let the user pick; None if they cancel.
/// Wait before capturing, counting down on a terminal. Nothing is drawn on
/// screen: it would end up in the screenshot.
fn countdown(seconds: u32) {
    use std::io::{IsTerminal, Write};
    let tty = std::io::stderr().is_terminal();
    for left in (1..=seconds).rev() {
        if tty {
            eprint!("\rwaytorch: capturing in {left} s ");
            let _ = std::io::stderr().flush();
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    if tty && seconds > 0 {
        eprint!("\r\x1b[K");
    }
}

/// Freeze the screens and let the user click a pixel; print and copy it.
fn pick_color(shots: Rc<Vec<Shot>>, copy: bool) -> Result<()> {
    let monitors = shots.iter().map(|s| (s.name.clone(), s.rect, s.scale())).collect();
    let picker = ui::app::run(picker::Picker::new(shots), ui::app::Surfaces::Overlay(monitors))?;
    let Some(color) = picker.result() else { return Ok(()) }; // cancelled
    let hex = String::from(color);
    if copy {
        export::copy_to_clipboard(hex.as_bytes(), export::Clip::Text)?;
    }
    println!("{hex}");
    Ok(())
}

/// A window's own pixels when the compositor can capture windows, else the
/// window cut from the frozen screens (with whatever covered it).
fn window_image(w: &wm::Window, shots: &[Shot]) -> Result<tiny_skia::Pixmap> {
    if let Some(id) = &w.id {
        match capture::capture_window(id) {
            Ok(Some(image)) => return Ok(image),
            Ok(None) => {}
            Err(e) => eprintln!("waytorch: {e:#}; taking the window from the screen instead"),
        }
    }
    geom::compose(shots, w.rect).context("the window is outside every monitor")
}

fn pick_region(shots: Rc<Vec<Shot>>, windows: Vec<wm::Window>, windows_only: bool, dim: u32) -> Result<Option<Pick>> {
    let monitors = shots.iter().map(|s| (s.name.clone(), s.rect, s.scale())).collect();
    let overlay = overlay::Overlay::new(shots, windows, windows_only, dim);
    let overlay = ui::app::run(overlay, ui::app::Surfaces::Overlay(monitors))?;
    Ok(overlay.result())
}

/// `waytorch edit FILE`: no capture, just the picture, on the focused monitor
/// and shown at 100 %, like a capture of it.
fn edit_file(file: &std::path::Path, target: Option<PathBuf>, cfg: &config::Config) -> Result<()> {
    let image = import::load_file(file)?;
    let monitors = capture::monitors()?;
    let focused = wm::focused_monitor();
    let home = monitors.iter().find(|m| Some(&m.name) == focused.as_ref()).or(monitors.first()).context("no monitors found")?;
    edit(home, image, home.scale, target, cfg)
}

/// The editor in its own window on `home`; `img_scale` is image pixels per
/// logical pixel.
fn edit(home: &capture::Monitor, image: tiny_skia::Pixmap, img_scale: f64, target: Option<PathBuf>, cfg: &config::Config) -> Result<()> {
    let editor = editor::Editor::new(image, img_scale, target, cfg);
    let (w, h) = editor.preferred_size(home.rect.w * 0.9, home.rect.h * 0.88);
    let place = wm::place_editor(&home.name, w, h);
    let editor = ui::app::run(editor, ui::app::Surfaces::Window { title: "waytorch".into(), size: (w, h), scale: home.scale, place })?;
    editor.saved().iter().for_each(|p| print_saved(p));
    Ok(())
}

fn monitor_rect(shots: &[Shot], name: Option<String>) -> Result<Rect> {
    let name = name.or_else(wm::focused_monitor);
    match name {
        Some(n) => shots.iter().find(|s| s.name == n).map(|s| s.rect).with_context(|| {
            let known: Vec<_> = shots.iter().map(|s| s.name.as_str()).collect();
            format!("no monitor named {n} (have: {})", known.join(", "))
        }),
        None => Ok(shots[0].rect),
    }
}
