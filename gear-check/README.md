# Gear Check

Reads an equipment item from the **Epic Seven** screen and rates it:

* its **Gear Score** now,
* its score **after reforge** (level 85 items at +15), from the number of times each substat
  was rolled,
* for items below +15, the **chance to reach a target score** at +15, and after reforge.

It only reads the screen. It never clicks, types or presses a key in the game.
Windows only for reading the screen (it uses the OCR built into Windows 10 and 11); on any
system you can type the stats by hand.

## Quick start

1. Download the latest `e7-gear-check-v*-win64.zip` from the [Releases](../../../releases?q=gear-check) page and unzip it.
2. Start the game windowed (16:9) and open an item's details (inventory or hero equipment).
3. Run `e7-gear-check-gui.exe` and press **Read from game**. The form fills in the rank, slot,
   item level, enhance level, main stat and substats it read.
4. Check the form and fix anything misread. The results update as you edit.
5. Set the **Target score** you aim for.

**Watch** mode: press **Watch** and the window shrinks to a small panel that stays on top of the
game. It looks at the game about once a second and, when you open a different item, reads it and
shows its odds. Click through your items in game; press **Stop watching** to get the full form
back. Like the rest of the tool it only reads the screen and never clicks.

The OCR needs an English language pack in Windows (Settings > Time & language > Language).
Turn on "Save debug screenshots" in the advanced settings to see every line it read in the log
and save the captured frame to `debug\gear.png`. The level badge on the item icon is often not
readable, and neither is the "+N" badge: the tool then picks the lowest enhance level and level 85
that the values fit, or a reforged level 90 item at +15 when level 85 cannot fit. Check both on the form.

## Gear Score

The usual community formula:

| Substat | Weight |
|---|---|
| Attack %, Defense %, Health %, Effectiveness, Effect Resistance | 1 |
| Speed | 2 |
| Crit Chance | 8/5 = 1.6 |
| Crit Damage | 8/7 = 1.14 |
| flat Attack | 3.46/39 |
| flat Defense | 4.99/31 |
| flat Health | 3.09/174 |

The game also shows its own **Equipment Score** on the item card. It uses a different formula
(on 16 fresh +0 items it was 4 to 5 points higher, and on a reforged +15 ring 111 against 86.0,
which suggests it also counts the main stat); the tool reads it and shows it next to the Gear Score.

## How it estimates

* **Rolls:** an Epic item starts with 4 substats, Heroic 3, Rare 2, Good 1, Normal 0. At +3, +6,
  +9, +12 and +15 the item either gains a new substat (until it has 4) or one substat is rolled
  again. From the values and the roll ranges of the item level (85 or 88) the tool finds how many
  times each substat was rolled; when several splits fit, it picks the most likely one and shows
  the reforge range over all of them.
* **Reforge:** the gain per substat depends on its number of rolls (for example Speed +0/+1/+2/+3/+4
  for 1 to 5 rolls, Attack % +1/+3/+4/+5/+7).
* **Chance at +15:** 20,000 simulated enhances from the current state: each remaining step picks
  a substat at random and rolls a value at random in its range. Speed rolls on level 85 items are
  taken as 2 to 4 (1 is rare). The weights of the real game are not published, so treat the
  percentages as estimates.

## Console version

```powershell
e7-gear-check                       # read the item shown in game (default)
e7-gear-check read --target 65      # same, with a target score
e7-gear-check read --image shot.png # read a saved screenshot instead
e7-gear-check watch                 # rate each item you open until Ctrl+C
e7-gear-check score --rank heroic --enhance 6 --main hp --sub spd=8 --sub cc=9 --sub cd=6 --sub atk%=5
```

Substat names for `score`: `atk%`, `def%`, `hp%`, `eff`, `res`, `cc`, `cd`, `spd`, `atk`, `def`, `hp`.
Other options: `--slot`, `--level` (85, 88 or 90), `--title`, `--surface-class`, `--capture`.
`target_score` and the other settings are kept in `config.toml` next to the exe.

## Credits

Gear Score weights, substat roll ranges and reforge gains come from
[Fribbels' Epic 7 Gear Optimizer](https://github.com/fribbels/Fribbels-Epic-7-Optimizer).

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
