# Contributing to waytorch

Thanks for taking the time. Bug reports, compositor test results and pull
requests are all welcome.

## Reporting a bug

Open an issue with the bug template. The most useful details are your
compositor and its version, `waytorch --version`, the exact command, and what
you saw versus what you expected. For crashes, run with `RUST_BACKTRACE=1` and
paste the output.

Security problems go through [SECURITY.md](SECURITY.md), not public issues.

## Suggesting a feature

Open an issue before writing a large change, so we can agree on the shape
first. waytorch aims to stay one small static binary with sensible defaults,
so features that need a new runtime dependency or a pile of options are a
harder sell than ones that fit what is already there.

## Building and testing

You need a recent stable Rust (see `rust-version` in `Cargo.toml`).

```sh
cargo build                 # debug build, uses your system's glibc
cargo test                  # unit and editor behaviour tests; no display needed
cargo clippy --all-targets -- -D warnings
cargo fmt
```

The release binary is static and built for musl:

```sh
rustup target add x86_64-unknown-linux-musl
cargo build --release --target x86_64-unknown-linux-musl
```

Editor changes can be checked without a display: the `preview` tests render
the editor to PNG files when `WAYTORCH_PREVIEW` names a directory, for example
`WAYTORCH_PREVIEW=/tmp/preview cargo test preview` (the `render_editor` and
`readme_screenshot` renders need an `in.png` there to draw on).

The README's "Layout" section maps the source tree.

## Pull requests

- Keep a pull request to one change, and include tests for behaviour changes.
- Run `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and
  `cargo test`; CI runs the same.
- Update the README when you change a key, command, flag or setting, and add a
  line under `[Unreleased]` in [CHANGELOG.md](CHANGELOG.md).
- By submitting a pull request you agree to license your contribution under
  the project's [MIT licence](LICENSE).

## Releasing (maintainers)

1. Move the `[Unreleased]` notes in `CHANGELOG.md` under a new version heading
   and update the compare links at the bottom.
2. Set the same version in `Cargo.toml` and run `cargo check` so `Cargo.lock`
   follows.
3. Commit, then tag and push: `git tag -a vX.Y.Z -m vX.Y.Z && git push origin vX.Y.Z`.

The release workflow checks that the tag matches `Cargo.toml`, builds and
tests the static binary, and publishes it with checksums, third-party
licences, a build attestation, and that version's changelog notes.

## Code of conduct

This project follows the [Code of Conduct](CODE_OF_CONDUCT.md).
