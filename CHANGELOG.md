# Changelog

All notable changes to waytorch are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html). Until 1.0, a minor
release (0.x.0) may change command-line flags or settings keys; patch releases
(0.x.y) only fix things.

## [Unreleased]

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

[Unreleased]: https://github.com/msdavid/waytorch/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/msdavid/waytorch/releases/tag/v0.1.0
