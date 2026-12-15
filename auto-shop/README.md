# Auto Shop

Refreshes the Secret Shop in **Epic Seven** and buys Covenant bookmarks and Mystic medals for you.
Windows only. Works with the PC client (Stove/Steam) and with Android emulators
(BlueStacks, LDPlayer, MuMu, Google Play Games), **without ADB**.

* Window version with live counters, or a console version for scripts.
* The mouse stays free and the game may be covered by other windows.
* Buys the most valuable item first, and counts a purchase only when the game shows it as sold,
  so the totals match the gold and skystones the game spent.
* Gets back to the shop by itself when a popup or another screen hides it (never during a battle),
  and stops instead of clicking blindly when it cannot.
* Sends a Discord or Telegram message when it buys a Covenant bookmark or Mystic medal, and when
  a run ends or stops on an error.
* Keeps statistics over all runs (refreshes, skystones, gold, your real hit rates) and exports
  them to one CSV.
* Estimates how many refreshes a summon goal is likely to take.

> **Use at your own risk.** Automating the game may be against its terms of service.

## Quick start

1. Download the latest `e7-auto-shop-v*-win64.zip` from the [Releases](../../../releases?q=auto-shop) page and unzip it.
2. Start the game **windowed** (not maximized) and open the Secret Shop.
3. Run `e7-auto-shop-gui.exe`. If the game runs as administrator (the PC client does), it asks
   for administrator rights too, because Windows blocks clicks from programs with fewer rights.
   A game running as a normal user needs no administrator rights.
4. Press **Check**: the preview shows what the tool sees and where it would click. Nothing is clicked.
5. Set the skystones to spend and press **Start**. Press **Stop** (or the stop key, `esc` by default,
   from any window) to stop.

Settings are saved to `config.toml` next to the exe. Every run adds a row to
`ShopRefreshHistory\refreshAttempt<items>.csv`.

Compared with the original Python tools:

| | Python mouse mode | Python ADB mode | This tool |
|---|---|---|---|
| ADB / debug bridge needed | no | yes | **no** |
| Mouse free while running | no | yes | **yes** (`input = "background"`) |
| Game may be covered by other windows | no | yes | **yes** |
| Game may be minimized | no | yes | no (it is restored automatically, without stealing focus) |
| Fixed resolution needed | window resized to 906x539 | 1920x1080 | **any 16:9 size** |

## How it works

* **Capture:** `PrintWindow(PW_RENDERFULLCONTENT)` reads the emulator's own frame from DWM,
  so other windows on top do not matter. If an emulator returns a black frame, `capture = "auto"`
  falls back to copying from the screen (then the emulator must be visible).
* **Input:** mouse messages are posted straight to the emulator's render window
  (`PostMessage WM_LBUTTONDOWN/UP/MOUSEMOVE`), so the real cursor is never touched.
  For clients that ignore posted messages, `input = "foreground"` moves the real cursor
  like the old mouse mode.
* **Detection:** each frame is scaled to a 960x540 canvas and matched against the ADB
  templates (`TM_CCOEFF_NORMED`, same math as OpenCV) with a coarse-to-fine search.
  All click positions are fractions of the game area, so the window size does not matter.
* The templates are embedded in the exe. To use your own, put `cov.png`, `mys.png`
  or `fb.png` (cut from a 1920x1080 screenshot) in an `assets` folder next to the exe.

## Console version

`e7-auto-shop.exe` does the same from a terminal (run it as administrator for the PC client):

```powershell
e7-auto-shop windows --children   # list windows; * = recognized automatically
e7-auto-shop check                # open the secret shop first; clicks nothing
e7-auto-shop run --budget 3000    # spend 3000 skystones (0 = until stopped)
```

Double-clicking `e7-auto-shop.exe` runs `run` with the settings in `config.toml`.

**Always run `check` first** with the secret shop open. It prints the match score of each item
and saves `debug\check.png` with the click targets drawn on it
(green = item found, red = Buy, magenta = Buy confirm, blue = Refresh, yellow = scroll).
Check that the boxes sit on the real buttons before letting it run unsupervised.
`check --image shot.png` does the same on a saved screenshot of the game area.

Press the stop key (default `esc`, works from any window) or Ctrl+C to stop. Since the mouse is
free in background mode, consider a key you do not use elsewhere, e.g. `--stop-key f10`.

Every run appends a row to `ShopRefreshHistory\refreshAttempt<items>.csv`, same columns as the Python tool.

## Statistics

The **Statistics (all runs)** section of the window adds up every row of `ShopRefreshHistory`:
runs, refreshes, skystones and gold spent, and how often you really saw each item compared with
the expected rate. **Export CSV** writes one row per run to `ShopStats.csv` next to the exe.

```powershell
e7-auto-shop stats                          # print the totals
e7-auto-shop stats --export my-stats.csv    # and export them
```

## Estimator

Enter how many Covenant and Mystic summons you want, and how many bookmarks and medals you
already have. The estimator shows how many refreshes (and skystones and gold) that takes on
average, and how many give a 50% and a 90% chance. **Use the 90% amount as the budget** copies it
into the skystones to spend. With at least 1000 shop lists in your history, you can use your own
hit rates instead of the built-in ones.

```powershell
e7-auto-shop estimate --covenant 10 --mystic 1 --bookmarks 12 --budget 3000
e7-auto-shop estimate --mystic 2 --own-rates
```

The built-in rates are Solunium's drop-rate estimates: a Covenant bookmark in about 1 of 25 shop
lists and a Mystic medal in about 1 of 98.

## Notifications

Open **Notifications** in the window and paste a Discord webhook URL, or a Telegram bot token
and chat id, then press **Send test message**. The tool then sends a message when it buys a
Covenant bookmark or Mystic medal, and a summary when a run ends or stops on an error.
The settings are saved in `config.toml` (`discord_webhook`, `telegram_token`,
`telegram_chat_id`); environment variables `E7_DISCORD_WEBHOOK`, `E7_TELEGRAM_TOKEN` and
`E7_TELEGRAM_CHAT_ID` override them, so the token does not have to be in the file.
Messages are sent with the `curl.exe` that comes with Windows 10 and 11.

### Options (`run` and `check`, also keys in `config.toml`)

| Option | Default | Meaning |
|---|---|---|
| `--title` | auto | Exact window title of the emulator |
| `--surface-class` | largest child | Class of the child window that shows the game (see `windows --children`) |
| `--budget` | 0 | Skystones to spend, 3 per refresh; 0 = until stopped |
| `--covenant false`, `--mystic false` | true | Do not buy that item |
| `--friendship true` | false | Also buy Friendship bookmarks/points (cheap), to test detection and buying |
| `--input` | background | `background` (mouse free) or `foreground` (moves the real cursor) |
| `--capture` | auto | `auto`, `printwindow` or `screen` |
| `--tap-delay` | 0.3 | Wait after each click, seconds ("mouse speed") |
| `--screenshot-delay` | 0.3 | Extra wait for loading after buy/refresh ("screenshot speed") |
| `--threshold` | 0.8 | Match threshold |
| `--stop-key` | esc | esc, f1-f24, a-z, 0-9, pause, end ... |
| `--random-offset true` | false | Randomize clicks inside each button |
| `--auto-escape false` | true | Press Escape when a popup or another screen hides the shop (never during a battle) |
| `--debug true` | false | Print scores and save an annotated screenshot for every match to `debug\` |
| `--save-config` | | Write the given options to `config.toml` |
| `-y` | | Start without waiting for Enter |

### Notes

* The new **PC client** (and any game running as administrator): run this tool as administrator
  too, otherwise Windows blocks the clicks.
* Run the game **windowed**, not maximized: a maximized game can return black frames to
  background capture, and the tool then has to copy from the screen (the game must be uncovered).
* While running, the PC is kept awake so the idle lock screen does not start. A manual lock
  (Win+L) still stops the capture; the tool then stops safely without clicking.
* If the shop is hidden (popup, lobby, another menu) the tool presses Escape and reopens the
  Secret Shop from the lobby. During a battle it only waits. If it cannot get back, it stops.
* A purchase is counted only when the game shows the item as sold, and a refresh only when the
  skystone dialog opened and closed, so the totals match what the game spent.
* When fewer than 3 skystones are left, the game offers to buy more ("Purchase Skystone"):
  the tool presses **Cancel** and stops. It never opens the paid shop.
* Anything that almost matched an item is saved to `debug\` (near misses), to check for misses.
* If clicks do nothing in background mode with your emulator, try `--input foreground`, or pick
  another child window with `--surface-class`.

## Credits

A rewrite of [Epic-Seven-E7-Secret-Shop-Refresh](https://github.com/Solunium/Epic-Seven-E7-Secret-Shop-Refresh)
by Solunium, including its item templates, click positions and drop-rate estimates. GPL-3.0.

---

<p align="center">
  <a href="https://atomtr.dev">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="../docs/credit/face-40-dark.svg">
      <img src="../docs/credit/face-40-light.svg" alt="atomtr" width="312">
    </picture>
  </a>
  <br>
  Made by atomtr — <a href="https://atomtr.dev">https://atomtr.dev</a>
</p>
