# E7 Draft Helper

Follows a **World Arena (RTA)** draft in the Epic Seven window and suggests what to pre-ban, pick
and ban, with a win chance for each choice. It only takes pictures of the game window: it never
clicks and never reads the game's memory or network traffic.

## Quick start

1. Download the latest `e7-draft-helper-v*-win64.zip` from the [Releases](../../../releases?q=draft-helper) page and unzip it.
2. Run `e7-draft-helper-gui.exe` and press **Update data** once. It downloads:
   * the hero list from the official game record site,
   * the hero pictures (about 8 MB), which are turned into small templates (7 MB) and 40 px icons
     (2 MB) in `data\` and not kept,
   * the last 100 World Arena matches of the top ranked players and the players they meet
     (1000 players by default, about 15 to 40 minutes). Press **Update data** again now and then:
     it only adds new matches, and players fetched in the last 20 hours are skipped.
3. Start the game windowed (16:9 or wider, English client), open World Arena and press
   **Follow draft**. The window shrinks to a small panel that stays on top of the game and sticks
   to its right side (or its left side when there is no room), following it when it moves. Turn
   off **Stick to the side of the game window** to place it yourself.
4. Press **Stop** to get the full window back.

## What it suggests

| Draft step | Advice |
|---|---|
| Before any pick | Heroes most often picked and pre-banned by top players, with their win rate |
| Your turn | The heroes that give your team the best win chance against what the opponent has shown |
| Opponent's turn | What they may pick, and your win chance if they do |
| Final ban | Which of their heroes to ban (the Ban Protection card is left out), and which of yours they will most likely ban |
| After the bans | The win chance of the two teams that play |

Each suggestion shows the hero's icon and why it scores well: "counters X" (it wins more often
against a hero they have), "weak to X" and "good with X" (it wins more often next to a hero you
have). These come from the hero-against-hero and same-team pair values of the model below.

Who picks first is read from the order of the picks and the turn label. A screen is used only
when two reads in a row agree, so opening the hero filter or a popup over the draft does not
change the advice.

Set **Only suggest heroes I own** to a comma separated list of hero names to keep your pick
advice to heroes you have. Pre-ban and opponent advice always use every hero.

## How it works

* **Screen reading**: the turn label ("Your Turn", "Opponent's Turn", "BAN", "Ready") is found
  with template matching; each pick card and pre-ban icon is compared with every hero picture
  using masked normalized correlation. A card counts only once it is locked in; dark cards in the
  ban stage are the banned heroes.
* **Match data**: matches come from the official World Arena history API
  (`e7api.onstove.com`), the same data as the in-game battle records. Only player numbers are
  kept, never names. Matches older than the **Keep matches of the last** setting (60 days) are dropped.
  The data is stored in `data\matches.tsv.gz` (about 3 MB per 100,000 matches).
* **Win chance**: a logistic model learned on that data, with a value for each hero, for each pair
  of heroes on the same team and for each hero against each enemy hero, plus the first-pick edge.
  One model uses the five picks (for the pick advice), one the four heroes that play (for the ban
  advice). The win chances are scaled so that they match the results of held-out matches;
  `e7-draft-helper stats` shows how often the model is right on matches it has not seen.

The suggestions are statistics from top players' matches, not a promise: gear and play matter more.

## Console version

```
e7-draft-helper update-data                 # download data (Esc stops; progress is kept)
e7-draft-helper update-data --players 300   # fewer players, faster
e7-draft-helper watch                       # follow the draft and print advice (default)
e7-draft-helper read --image shot.png       # read a saved screenshot
e7-draft-helper suggest --me "Frieren" --opp "Rinak, Amiki" --first
e7-draft-helper suggest --me "a,b,c,d,e" --opp "f,g,h,i,j" --ban
e7-draft-helper stats                       # matches, model accuracy, most picked heroes
```

## Credits

The screen reading is a port of the Draft Helper in
[Arkysuite](https://github.com/maiduchung2004/arkysuite) by maiduchung2004 (GPL-3.0): card and
pre-ban positions, match thresholds, the turn label pictures in `assets/labels` and the test
screenshots in `tests/fixtures` come from there. Hero pictures come from
[CeciliaBot/E7Assets-Temp](https://github.com/CeciliaBot/E7Assets-Temp); they are downloaded on
your computer and are not part of this repository. Epic Seven names and pictures belong to their owners.
