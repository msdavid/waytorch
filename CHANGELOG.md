# Changelog

All notable changes to waytorch are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html). Until 1.0, a minor
release (0.x.0) may change command-line flags or settings keys; patch releases
(0.x.y) only fix things.

## [Unreleased]

## [0.2.1] - 2026-12-11

### Fixed

- A turned emoji now turns in place. Before, it stayed upright and moved
  away from its handles.

## [0.2.0] - 2026-12-11

### Added

- The crop can reach past the screenshot to make the canvas larger. Each new
  area takes the colour that most of the screenshot's edge has on that side,
  or stays transparent; the crop tool's bar picks which, and waytorch keeps
  the choice for the next time.
- Rectangles, ellipses, pictures, clones, emoji and plain text turn with a handle
  above them when selected; Shift turns in 15° steps, and a double-click on
  the handle stands the object straight.
- Selected text has corner handles that resize it, as well as the wheel.
- A faded hint above the toolbar tells what the tool in hand can do. It
  shows again after each click, drag or wheel step, fades after a few
  seconds and hides during a drag. `?` or F1 shows it again, and
  `hints = false` turns it off.

### Changed

- Enter, or picking another tool, applies the crop: the editor then shows
  only the cropped image, as copy and save will have it, and goes back to the
  tool used before. Picking crop again shows the whole screenshot to adjust it.
- A mark you just made stays selected, so the tool in hand can reshape, move
  or restyle it at once (not pencil or highlighter strokes).
- Marks that reach past the canvas are cut in the editor, as they are in the
  copy and the saved file.
- A cloned region has no border. Scroll up to give a clone or a picture a
  border in the current colour, and scroll down to remove it.

## [0.1.0] - 2026-12-07

First public release.

### Added

- Capture modes: region picker with window and monitor snapping (default),
  `full`, `screen [-o NAME]`, `window [--active]`, and a delay (`-d`).
- Window capture of the window's own pixels on Hyprland 0.57+ and Sway 1.11+.
- `waytorch pick`: a colour picker with a magnifying loupe.
- The editor: pencil, line, arrows (plain, tapered, double-headed, curved,
  block), rectangle, ellipse, highlighter, text, numbered steps with aimable
  tails, speech bubbles, pixelate, clone region, emoji, crop; every mark is a
  movable, restylable object with undo and redo.
- Text in any installed font, with optional effects that make it blend in
  with the screenshot (pixel snapping, colour fringes, softness, JPEG noise).
- Pictures (PNG, JPEG, SVG) added as objects from a file, the clipboard, or
  drag and drop; `waytorch edit FILE` opens a file instead of capturing.
- Copy to the clipboard, save, or write to stdout; `-n` skips the editor.
- `waytorch config`: a settings window over a plain TOML file.
- Hyprland, Sway and niri integration; other wlroots compositors work without
  window snapping.
- One static x86_64 Linux binary with no runtime library requirements.
- Released under the MIT licence.

[Unreleased]: https://github.com/msdavid/waytorch/compare/v0.2.1...HEAD
[0.2.1]: https://github.com/msdavid/waytorch/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/msdavid/waytorch/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/msdavid/waytorch/releases/tag/v0.1.0
