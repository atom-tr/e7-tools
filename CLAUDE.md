# e7-tools

This is a Rust workspace of Epic Seven helpers, licensed GPL-3.0. Keep the credits to Solunium and Arkysuite.

## Layout

- `common/` holds everything shared. Check it before writing a helper inside a tool, and move a helper here once a second tool needs it.
  - `app`: open the game window, console main, stop key
  - `capture`, `input`, `window`, `sys/{windows,macos}`: per-system code
  - `vision`, `pixels`, `screens`: template matching and known screens
  - `gui`: `Shell`, settings, log panel, `rgba_texture`, `dock_beside`
  - `config`: `exe_dir`, `debug_dir`, `ToolConfig`
  - `net` (`Http` over curl, config passed on stdin so URLs and tokens stay off the command line; `query`), `notify` (Discord/Telegram), `debug` (`DebugDir`, `rotating`), `stop` (`StopFlag`), `log` (`say!`), `remote`
- `auto-shop/`, `events/forge/` and `draft-helper/` are one tool each, independent of each other. Read only the tool you work on, plus `common`.

Skip `target/`, `dist/`, `Cargo.lock` and `tests/fixtures/*.jpg` unless the task needs them.

## Code rules

- No comments, except a real warning. Use doc comments only where they become CLI help (clap) or GUI text.
- `StopFlag::sleep` returns true when the sleep finished and false when the flag was stopped.
- Handle errors. Never drop one with `let _ =` unless losing the result is harmless.
- rustfmt uses `max_width = 120`. Clippy runs with `-D warnings`, and the workspace lints are in the root `Cargo.toml`.
- New dependencies go in `[workspace.dependencies]`, and crates use them with `.workspace = true`.
- Template PNGs are matched in grayscale, so they are stored as grayscale PNGs written by the `image` crate (`to_luma8`). Recompress them only losslessly.
- Use LF line endings and end each file with one newline.

## Build and check

The workstation has no MSVC linker. Run cargo from PowerShell, with a copy of `llvm-ar.exe` named `dlltool.exe` first on PATH:

```powershell
cargo fmt --all; cargo +stable-x86_64-pc-windows-gnu clippy -q --workspace --all-targets -- -D warnings; cargo +stable-x86_64-pc-windows-gnu test -q --workspace
```

A running GUI locks its exe, so build a single binary with `--bin` while it is open.

## CI and releases

- CI runs on pull requests, or when started by hand: fmt, clippy and tests on Windows; only clippy (no tests, no Draft Helper) on macOS, whose runners are slow to start. Releases test on Windows only.
- A release is built only from a tag `<tool>-vX.Y.Z`. Plain pushes run nothing.
- Only `auto-shop` and `forge-event` are released. Draft Helper is personal: no release workflow, build it from source.

## Git

Write commit messages as plain sentences, with no attribution lines. Do not open a pull request unless asked.
