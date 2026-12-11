# waytorch

[![CI](https://github.com/msdavid/waytorch/actions/workflows/ci.yml/badge.svg)](https://github.com/msdavid/waytorch/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/msdavid/waytorch)](https://github.com/msdavid/waytorch/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

Screenshots for Hyprland, Sway, niri and other wlroots-style Wayland
compositors: pick an area, mark it up, copy or save it.

One static binary. No GTK, no Qt, no fontconfig, no libxkbcommon, no grim or
slurp, and no glibc version requirement: copy it onto any supported machine
and it runs.

![waytorch: drag a region of the screen, then mark it up with arrows, text, speech bubbles, steps, shapes, the eyedropper and emoji](docs/demo.gif)

- **Capture** a region, a window (its own pixels, even when covered), a
  monitor or every monitor; freeze the screen first, or wait a few seconds.
- **Mark up** with arrows of five kinds, shapes, highlighter, text, numbered
  steps, speech bubbles, pixelate, cloned regions, emoji and pictures. Every
  mark stays an object you can move, restyle, restack or undo.
- **Blend in**: added text can take any installed font and imitate the
  screenshot's own rendering, down to the JPEG speckles.
- **Pick colours** from anywhere on screen with a magnifying loupe.
- **Copy, save or pipe** the result; or skip the editor entirely.

## Where it runs

| Compositor | Status |
|---|---|
| Hyprland | Full support (built for it) |
| Sway | Full support: tested on 1.12 |
| niri | Full support: tested on 26.04. Window snapping covers floating windows only, since niri doesn't report tiled windows' positions. |
| labwc, Wayfire, river, COSMIC, other wlroots-based | Capture, picker, editor and clipboard work. No window snapping, and the editor opens wherever the compositor puts new windows. |
| GNOME, KDE Plasma | Not supported: they offer neither screen capture protocol below. |

## Install

Download the binary from the
[latest release](https://github.com/msdavid/waytorch/releases/latest)
(x86_64 Linux), check it, and put it on your `PATH`:

```sh
curl -LO https://github.com/msdavid/waytorch/releases/latest/download/waytorch-x86_64-linux
curl -LO https://github.com/msdavid/waytorch/releases/latest/download/SHA256SUMS
sha256sum --check --ignore-missing SHA256SUMS
install -Dm755 waytorch-x86_64-linux ~/.local/bin/waytorch
```

Each release also has a tarball with the README, the changelog and the
licences of everything compiled in. Its build provenance can be verified with
`gh attestation verify waytorch-x86_64-linux --repo msdavid/waytorch`.

### From source

With Rust 1.95 or newer:

```sh
rustup target add x86_64-unknown-linux-musl
cargo build --release --locked --target x86_64-unknown-linux-musl
install -Dm755 target/x86_64-unknown-linux-musl/release/waytorch ~/.local/bin/waytorch
```

A plain `cargo build --release` also works, but it ties the binary to the
build machine's glibc.

### Bind it to a key

Bind it in `~/.config/hypr/hyprland.lua` (Hyprland 0.55+):

```lua
hl.bind("SUPER + SHIFT + S", hl.dsp.exec_cmd("waytorch"))
hl.bind("Print",             hl.dsp.exec_cmd("waytorch screen"))
```

or in `hyprland.conf` (older versions):

```
bind = SUPER SHIFT, S, exec, waytorch
bind = , Print, exec, waytorch screen
```

Sway (`~/.config/sway/config`):

```
bindsym $mod+Shift+s exec waytorch
```

niri (`~/.config/niri/config.kdl`, inside `binds { }`):

```kdl
Mod+Shift+S { spawn "waytorch"; }
```

## Use

| Command | What it captures |
|---|---|
| `waytorch` | Freezes every monitor. Drag a region, or click a window or monitor. (The settings can make this `full` or `screen` instead.) |
| `waytorch full` | Every monitor as one image. |
| `waytorch screen [-o NAME]` | The focused monitor, or the one named. |
| `waytorch -o NAME` | The named monitor (short for `screen -o NAME`). A bare `-o` lists the monitor names. |
| `waytorch window` | Click a window to take just that window: its own pixels, so whatever overlaps it is left out. `--active` takes the focused window without clicking. |
| `waytorch pick` | Colour picker: the screens freeze and a loupe magnifies the pixels under the cursor. Click (or Enter) prints the colour as `#RRGGBB` and copies it as text; Esc cancels. |
| `waytorch edit FILE` | Opens a PNG, JPEG or SVG in the editor instead of capturing |
| `waytorch config` | Opens the settings window. |

`-d SECONDS` waits before capturing, counting down in the terminal (nothing is
drawn on screen, since it would end up in the shot).

The editor opens after each capture. `-n` skips it: the image is saved to the
configured folder (by default `$XDG_PICTURES_DIR/Screenshots`, usually
`~/Pictures/Screenshots`) and copied.
`-c` copies only, and `-p PATH` saves to a file, a directory, or `-` for stdout.
Saved paths are printed on stdout.

In the region picker: drag to select, click to take the highlighted window
(or the monitor when nothing is under the cursor). Enter takes the whole
monitor, and Esc or right-click cancels.

## Editor

A faded line above the toolbar says what the tool in hand can do (Shift,
the wheel, its handles, the bar at the right). It shows when the tool or the
mark in hand changes, and again after each click, drag or wheel step. It
fades after a few seconds and hides while you drag. Press `?` or F1 to see it
again.

Every mark is an object: pick it with the select tool (`V`) to move it, nudge
it with the arrow keys (Shift for 10 px), or delete it. Double-click text to
edit it again.

A mark you just made stays selected, with the tool still in hand: drag its
handles to reshape it, drag it to move it, or pick a colour, size, fill or
kind to restyle it. A press anywhere else makes the next mark. Press Esc to
let go of it first if the colour or size is meant for the next mark only.
Pencil and highlighter strokes are not selected, so the next stroke can
start on the last.

Rectangles, ellipses, pictures, clones, emoji and plain text can turn: drag the round
handle above a selected one (Shift turns in 15° steps; double-click the handle
to stand it straight again). Boxes turn around their centre, text around where
it starts. Turned text drops its blend-in effects, which need the screen's
pixel grid.

With the Text or speech bubble tool, or while a text is typed or selected,
a second bar stands at the right edge: the font (any installed one; type to
filter the list) and ways to blend in with the screenshot. It changes the
text in hand and what you type next, and is remembered. Click a stepped
button for more, Shift+click for less, or scroll over it. Right-click goes
back to the select tool.

Blending in makes added text look captured rather than drawn on: *Snap to
pixels* lines letters up on whole pixels like screen text, *Colour fringes*
adds the red and blue edges of LCD text, *Softness* blurs it like a resized
shot, and *Compression* runs it through JPEG at the strength you pick, so it
gets the same speckles as a re-saved screenshot. Match the colour with the
eyedropper (`I`) and pick the font the screenshot uses.

| Key | Tool |
|---|---|
| `V` | Select & move |
| `P` | Pencil |
| `L` | Line |
| `A` | Arrow (Shift snaps to 45°). The bar at the right edge picks its kind: plain, tapered, double-headed, curved (drag its middle dot to bend it) or a hollow block arrow; it also restyles a selected arrow |
| `R` | Rectangle |
| `E` | Ellipse |
| `M` | Highlighter |
| `T` | Text: click and type (Esc or Ctrl+Enter finishes). Over any text the pointer is an I-beam: click to type into it. Its border shows move arrows: drag there to move it. Drag a corner handle of selected text to resize it (the opposite corner stays), or scroll |
| `N` | Numbered step with a tail: click for a short one pointing down-left, or drag to aim and stretch it (up to about three and a half radii from the centre); each one counts up. With this tool (or the circle selected), drag the dot at the tail's tip to turn or stretch it (drag it into the circle to hide it) |
| `S` | Speech bubble: click and type; the text sits in a filled bubble in the current colour. With this tool (or the bubble selected), drag the dot at the tail's tip to point it (it reaches up to four text heights out; drag it into the bubble to hide it). Double-click to change the text |
| `B` | Pixelate |
| `K` | Clone region (drag an area; the copy becomes a movable object). The copy has no border: scroll up to add one in the current colour, and scroll down to remove it. A picture works the same way |
| `J` | Emoji (opens the chooser; click to place, drag to size) |
| `C` | Crop. The whole screenshot shows while you adjust; Enter (or any other tool) applies the crop: the view then shows just the result, and the tool you had before comes back. Pick crop again to change it. Drag past the screenshot's edge to make the canvas larger. The bar at the right edge picks what fills the new area: the colour that most of the screenshot's edge has on that side (text there does not change it), or transparency. Marks show only on the canvas, as they will in the copy |
| `F` | Toggle filled shapes |

| Key | Action |
|---|---|
| `1`–`8` | Colour from the palette |
| `I` | Eyedropper: pick a colour from anywhere on screen, this window included |
| Ctrl+O | Add a picture (PNG, JPEG or SVG) from the file dialog |
| Ctrl+V | Add the picture on the clipboard (or a copied image file) |
| `[` `]` or the mouse wheel | Thickness or text size |
| Ctrl+wheel, Ctrl `+` `-` `0` `1` | Zoom (`0` fits, `1` is 100 %) |
| Middle-drag or Alt+drag | Pan |
| Ctrl+Z, Ctrl+Shift+Z / Ctrl+Y | Undo, redo |
| Delete / Backspace | Delete the selected object |
| Page Up / Page Down | Bring the selected object forward / send it backward, past the next one it overlaps |
| Home / End | Bring it to the front / send it to the back |
| Ctrl+click | Select the object underneath; click again to keep digging |
| Enter or Ctrl+C | Copy to the clipboard and close |
| Ctrl+S | Save, copy and close |
| Esc | Deselect, then close (press twice if you have unsaved marks) |

Hover any toolbar button for its name and key. The two stacking buttons
next to undo do the same as Page Up / Page Down; Shift+click sends the
object all the way to the front or back.

Clicking a window, in `region` or `window` mode, captures the window itself
where the compositor supports it (Hyprland 0.57+, Sway 1.11+). niri's IPC
does not identify windows for this, so there the window is cut from the
screen, including anything covering it.

Pictures (PNG, JPEG or SVG) go on top of the screenshot as objects you can
move, resize and stack: Ctrl+O or the toolbar's folder button, Ctrl+V, or
dropping a file on the window. The file dialog is the desktop's own, through
xdg-desktop-portal. To mark up a file rather than a capture, open it with
`waytorch edit FILE`.

Enter copies and closes by default. The settings can make it save instead,
and keep the editor open after copying or saving.

## Settings

`waytorch config` opens a settings window. Changes are saved as you make
them, to `~/.config/waytorch/config.toml` (`$XDG_CONFIG_HOME` is honoured).
The file is plain TOML and every key is optional:

```toml
[save]
dir = "~/Pictures/Screenshots"         # empty: $XDG_PICTURES_DIR/Screenshots
filename = "Screenshot_%Y-%m-%d_%H-%M-%S"   # strftime; .png is added

[after]
enter = "copy"      # or "save" (saves and copies)
close = true        # close the editor after copying or saving

[editor]
tool = "arrow"      # select pencil line arrow rect ellipse marker text counter bubble pixelate clone crop
color = 1           # 1-8, from the palette
palette = ["#FF3B30", "#FF9500", "#FFD60A", "#34C759", "#0A84FF", "#AF52DE", "#1C1C1E", "#FFFFFF"]
filled = false
sizes = { arrow = 4, text = 24, marker = 18 }   # any of the drawing tools
# How new text looks; [editor.bubble] is the same for speech bubbles.
text = { font = "", snap = false, fringe = false, soft = 0.0, noise = 0 }
arrow = "plain"   # plain tapered double curved block
expand = "edge"   # what fills a crop past the screenshot: edge or transparent
hints = true      # show what the tool can do above the toolbar (? or F1 shows it anyway)
# font: an installed family, empty for the built-in Adwaita Sans;
# soft: blur in pixels, 0-1.5 in tenths; noise: JPEG strength, 0-20

[capture]
mode = "region"     # what plain `waytorch` does: region, full or screen
delay = 0           # seconds; -d overrides
dim = 55            # how much the region picker darkens, in percent
protocol = "auto"   # auto, ext or wlr
```

Values out of range are pulled back into range. If the file cannot be read,
waytorch says why on stderr and carries on with the defaults.

## How it fits the compositor

- Capture uses `ext-image-copy-capture` when the compositor has it, and
  otherwise `wlr-screencopy`. The `protocol` setting, or
  `WAYTORCH_CAPTURE=ext` / `=wlr` for one run, forces one. If the compositor sends nothing within 5 s (for
  example while the monitors are asleep) it gives up with an error rather
  than hanging. Mixed-scale layouts are stitched at the highest pixel
  density, so a region spanning 1× and 1.25× monitors keeps full detail.
- The editor floats and centres itself on the monitor you captured from,
  through the compositor's IPC (Hyprland, Sway, niri). On Lua-configured
  Hyprland it registers a window rule before mapping. Elsewhere it floats
  itself right after mapping. No config change is needed. Its app id is
  `waytorch` if you want your own rules.
- Clicking a window in the region picker snaps the selection to it, where
  the IPC reports window positions.
- The clipboard keeps working after the editor closes: a small background
  copy of waytorch serves it until something else is copied, like `wl-copy`.

## Layout

| Path | Role |
|---|---|
| `src/capture.rs` | Capture of every output (ext-image-copy-capture or wlr-screencopy) |
| `src/geom.rs` | Logical/physical geometry and multi-monitor stitching |
| `src/wm/` | Compositor IPC (Hyprland, Sway, niri): windows, focused monitor, editor placement |
| `src/overlay.rs` | Region picker |
| `src/editor/` | Editor: state and actions (`mod.rs`), objects and undo (`doc.rs`), per-tool rules (`tool.rs`), input (`input.rs`), layered cached painting (`render.rs`), zoom/pan (`view.rs`), toolbar and options bars (`toolbar.rs`), behaviour tests (`tests.rs`) |
| `src/ui/` | Wayland front end, keyboard (kbvm), drawing, text |
| `src/export.rs` | PNG, save, clipboard |
| `src/picker.rs` | `waytorch pick`: the colour picker scene and its loupe |
| `src/config.rs` | Settings file: defaults, loading, range checks, atomic save |
| `src/settings/` | The `waytorch config` window and its widgets |
| `src/import.rs` | Opening images: PNG/JPEG/SVG decoding, clipboard, file dialog (portal) |
| `src/editor/emoji.rs` | The bundled emoji and their chooser |
| `src/editor/fonts.rs` | The font list opened from the text options bar |
| `src/editor/blend.rs` | Text that imitates the screenshot's: pixel snapping, fringes, blur, JPEG |
| `src/editor/canvas.rs` | The canvas past the screenshot: edge colours, its fill, and cutting marks at its edge |
| `scripts/` | Release helpers: the third-party licence list |
| `.github/workflows/` | CI (format, lint, tests, static build, minimum Rust) and the tag-triggered release |

## Contributing

Bug reports, compositor test results and pull requests are welcome: see
[CONTRIBUTING.md](CONTRIBUTING.md). Please report security problems privately
([SECURITY.md](SECURITY.md)). Changes are listed in
[CHANGELOG.md](CHANGELOG.md).

## License

[MIT](LICENSE): use, change and share it freely, keeping the copyright
notice and licence text with copies.

The embedded Adwaita Sans font is under the SIL Open Font License (see
`assets/AdwaitaSans-LICENSE.txt`), and the emoji are Noto Emoji drawings under
Apache-2.0 (see `assets/emoji/LICENSE`). The release binary also contains Rust
crates under their own permissive licences; each release's tarball lists them
in `THIRD-PARTY-LICENSES.txt` (`scripts/third-party-licenses.py` makes it).
