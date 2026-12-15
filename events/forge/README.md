# Forge Event

Keeps **Artena's Idle Forge** (Epic Seven event) crafting while you are away: Auto Forging stops
when the event storage is full, and this tool empties it.

> **Use at your own risk.** Automating the game may be against its terms of service.

## Quick start

1. Download the latest `e7-forge-event-v*-win64.zip` from the [Releases](../../../../releases?q=forge-event) page and unzip it.
2. Start the game windowed (16:9) and open the Idle Forge event screen with Auto Forging on.
3. Run `e7-forge-event-gui.exe` (it asks for administrator rights only when the game runs as administrator, as the PC client does).
4. Pick the options and press **Start**. **Check** shows what it detects, without clicking.

## What it does

Every few seconds it looks at the screen:

* red **Full** badge, or the storage counter (e.g. `407/650`) at 100 items or more: open Storage,
  press **Sell All** (the game asks no confirmation). Selling often fills the Fever gauge faster;
  change the number with "Also Sell All from" (`--sell-at`, 0 = only when full).
* with upgrades on, when the Upgrade button shows its orange badge: open Upgrade and tap the leftmost
  orange arrow until none is left. The game sorts affordable cards to the left and re-sorts after
  each purchase, so the list never needs scrolling.
* the **mission** card glows (mission complete): tap it to collect the reward.
* all 4 diamonds under **Challenge** are green and nothing is left to upgrade (the Challenge is only
  won with every skill upgraded): start the promotion Challenge. If it fails, the tool
  presses Back, keeps upgrading and tries again 10 minutes later.
* **Fever** gauge at 100%: click it to start Fever (can be turned off).
* a "Tap to close." popup (forge level up, Challenge result): close it.
* any other screen (Exchange, lobby, a popup ...): after 15 seconds it goes back to the lobby
  (Escape until the game asks "quit the game?", then **Cancel**) and opens the Idle Forge
  again from its lobby button. It waits during a battle. It stops if the event screen is not
  back after 2 minutes.

When the tool stops because of an error, it can send a Discord or Telegram message with the
run's totals: open **Notifications** in the window, paste a Discord webhook URL or a Telegram bot
token and chat id, and press **Send test message**. See [Auto Shop](../../auto-shop#notifications)
for the `config.toml` keys and environment variables.

## Console version

```powershell
e7-forge-event                       # Sell All whenever the storage shows "Full", Fever at 100%
e7-forge-event run --upgrade true    # also buy every upgrade marked affordable (orange arrow)
e7-forge-event run --fever false     # leave the Fever gauge alone
e7-forge-event run --sell-at 0       # Sell All only when the storage is full
e7-forge-event run --missions false  # do not collect missions
e7-forge-event run --challenge false # never start the promotion Challenge
e7-forge-event check                 # print what it detects on the current screen; clicks nothing
```

Options: `--poll` (seconds between checks, default 3), `--stop-key` (default `esc`), `--title`,
`--surface-class`, `--input`, `--capture`, `--tap-delay`, `--debug true`, `--save-config`, `-y`.
Settings are saved in `config.toml` next to the exe.

---

<p align="center">
  <a href="https://atomtr.dev">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="../../docs/credit/face-40-dark.svg">
      <img src="../../docs/credit/face-40-light.svg" alt="atomtr" width="312">
    </picture>
  </a>
  <br>
  Made by atomtr — <a href="https://atomtr.dev">https://atomtr.dev</a>
</p>
