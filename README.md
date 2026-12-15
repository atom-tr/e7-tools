# e7-tools

Small tools for **Epic Seven** on Windows, with an early macOS version. They work with the PC client (Stove/Steam) and with Android
emulators (BlueStacks, LDPlayer, MuMu, Google Play Games), **without ADB**: they read the game
window in the background and post clicks to it, so the mouse stays free and the game may be
covered by other windows.

| Tool | What it does | Download |
|---|---|---|
| [auto-shop](auto-shop) | Refreshes the Secret Shop and buys Covenant bookmarks and Mystic medals | [Releases](../../releases?q=auto-shop) |
| [gear-check](gear-check) | Reads an item from the screen and rates it: Gear Score, score after reforge, odds of reaching a target score. Never clicks | [Releases](../../releases?q=gear-check) |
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

## macOS (early, untested)

Releases also have a `*-macos-arm64.zip` for Apple silicon Macs. It holds an app (`E7 <tool>.app`)
and the console version. It has not been tested on a real Mac yet; reports are welcome.

* The app is not signed by Apple: the first time, right-click it and choose **Open**.
* Allow it under **System Settings > Privacy & Security**: **Screen Recording** (to see the game)
  and **Accessibility** (to click). The window shows which ones are still missing.
* Keep the game window **on top**: macOS sends the clicks through the real mouse.
* Settings and history are saved next to the app.

## Repository layout

```
common/        shared code: window lookup, capture, input, template matching, going back to the
               lobby (nav::Home), GUI helpers
  src/sys/     the parts that differ per system: windows/ and macos/
auto-shop/     Secret Shop tool
gear-check/    equipment rating tool (reads the screen only)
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

GitHub Actions run only when a release tag is pushed; pushes to branches and pull requests run
nothing. A tag `auto-shop-vX.Y.Z` or `forge-event-vX.Y.Z` runs the checks (fmt, clippy, tests on
Windows and macOS), builds that tool and publishes it as a GitHub Release:

```
git tag auto-shop-v1.1.0 && git push origin auto-shop-v1.1.0
```

Run the checks locally before tagging (see Building). The checks can also be started by hand from
the Actions tab.

## Adding a tool

1. Create a folder, e.g. `arena-helper/` (or `events/<name>/` for a limited-time event), with a `Cargo.toml` named `e7-arena-helper`
   (version `1.0.0`), a console binary `e7-arena-helper` and a window binary `e7-arena-helper-gui`
   (copy the layout of `events/forge/`), plus a `README.md`.
2. Add the folder to `members` in the root `Cargo.toml`.
3. Copy `.github/workflows/release-forge-event.yml` to `release-arena-helper.yml` and replace
   `forge-event` / `events/forge` / `Forge Event` with the new tool id, folder and title.

From then on, pushing a tag `arena-helper-vX.Y.Z` releases it.

## Credits and license

The Secret Shop tool is a rewrite of
[Epic-Seven-E7-Secret-Shop-Refresh](https://github.com/Solunium/Epic-Seven-E7-Secret-Shop-Refresh)
by Solunium (Python), including its item templates, click positions and drop-rate estimates.
Gear Check uses the Gear Score weights, substat roll ranges and reforge gains published in
[Fribbels' Epic 7 Gear Optimizer](https://github.com/fribbels/Fribbels-Epic-7-Optimizer).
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
