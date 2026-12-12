# e7-tools

Small Windows tools for **Epic Seven**. They work with the PC client (Stove/Steam) and with Android
emulators (BlueStacks, LDPlayer, MuMu, Google Play Games), **without ADB**: they read the game
window in the background and post clicks to it, so the mouse stays free and the game may be
covered by other windows.

| Tool | What it does | Download |
|---|---|---|
| [auto-shop](auto-shop) | Refreshes the Secret Shop and buys Covenant bookmarks and Mystic medals | [Releases](../../releases?q=auto-shop) |
| [forge-event](events/forge) | Event: keeps Artena's Idle Forge event crafting: Sell All when full, Fever, upgrades | [Releases](../../releases?q=forge-event) |

Each tool comes as a window version (`*-gui.exe`) and a console version, in one zip.

> **Use at your own risk.** Automating the game may be against its terms of service.
> This project is not affiliated with Smilegate or Super Creative.

## Tips that apply to every tool

* Run the tool **as administrator** when the game runs as administrator (the PC client does).
  The window versions ask for it themselves. Without it, Windows blocks the clicks.
* Keep the game **windowed** (not maximized) at a **16:9** size, such as 1280x720 or 1920x1080.
* Press **Check** first: it shows what the tool detects, without clicking.
* The stop key (`esc` by default) works from any window.

## Repository layout

```
common/        shared code: window lookup, capture, input, template matching, going back to the
               lobby (nav::Home), GUI helpers
auto-shop/     Secret Shop tool
events/        tools for limited-time events
  forge/       Artena's Idle Forge event tool
```

## Build

```powershell
cargo build --release      # needs Rust and the Visual Studio C++ Build Tools (MSVC)
cargo test --release
cargo fmt --all -- --check
cargo clippy --release --workspace --all-targets -- -D warnings
```

## Releases

Every push to `main` that changes a tool's folder (or `common/`) builds that tool and publishes a
GitHub Release with its own tag, `auto-shop-v1.0.N` or `forge-event-v1.0.N`. The patch number goes
up by one on each release. To start a new minor or major version, change `version` in the tool's
`Cargo.toml`. A release can also be started by hand from the Actions tab.

## Adding a tool

1. Create a folder, e.g. `arena-helper/` (or `events/<name>/` for a limited-time event), with a `Cargo.toml` named `e7-arena-helper`
   (version `1.0.0`), a console binary `e7-arena-helper` and a window binary `e7-arena-helper-gui`
   (copy the layout of `events/forge/`), plus a `README.md`.
2. Add the folder to `members` in the root `Cargo.toml`.
3. Copy `.github/workflows/release-forge-event.yml` to `release-arena-helper.yml` and replace
   `forge-event` / `events/forge` / `Forge Event` with the new tool id, folder and title.

From then on, every change in that folder is released with its own tag, `arena-helper-v1.0.N`.

## Credits and license

The Secret Shop tool is a rewrite of
[Epic-Seven-E7-Secret-Shop-Refresh](https://github.com/Solunium/Epic-Seven-E7-Secret-Shop-Refresh)
by Solunium (Python), including its item templates, click positions and drop-rate estimates.
Licensed under the [GNU GPL v3](LICENSE), like the original.

---

<p align="center">
  <a href="https://atomtr.dev">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/credit/face-40-dark.svg">
      <img src="docs/credit/face-40-light.svg" alt="atomtr" width="312">
    </picture>
  </a>
  <br>
  Made by atomtr — <a href="https://atomtr.dev">https://atomtr.dev</a>
</p>
