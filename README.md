# Riichi

A terminal Riichi (Japanese) mahjong game. You sit South against three AI opponents and play a full hanchan with rules-correct yaku, fu, and scoring.

## Build & run

```sh
cargo run --release -p riichi-tui
```

Or use the built binary directly:

```sh
./target/release/riichi
```

### CLI flags

| Flag             | Effect                                                     |
| ---------------- | ---------------------------------------------------------- |
| `--seed <N>`     | Seed the RNG for a reproducible game.                      |
| `--ascii`        | Use ASCII tile labels (e.g. `5m`, `Ew`) instead of Unicode mahjong glyphs. Use this if your terminal renders the U+1F000 block at the wrong width. |
| `--no-ai-pause`  | Make AI turns instantaneous instead of pausing between actions. |

## The screen

```
┌─ North (AI) ──────────────────────────┐
│  hand (hidden) | discards | score    │
├─ West ─┬───── Table center ────┬ East ┤
│  hand  │  round/wind/dora/wall │ hand │
│  disc  │  current turn marker  │ disc │
│  score │                       │ score│
├────────┴───── South (you) ─────┴──────┤
│  hand (open) | discards | score      │
├─ Log / prompt ────────────────────────┤
│ > waiting for discard...              │
└───────────────────────────────────────┘
```

The center panel shows round wind, prevailing/seat winds, honba sticks, riichi sticks, the dora indicator, and the live-wall tile count. The bottom log narrates what each player just did — draws, discards, calls, riichi declarations, wins.

## Controls

### Your turn (after you draw)

| Key            | Action                                                  |
| -------------- | ------------------------------------------------------- |
| `1`–`9`, `0`, `-`, `=`, `` ` `` | Select the Nth tile in your hand (1‑indexed). |
| `←` / `→`, `h` / `l` | Move the selection cursor one tile.               |
| `d` / `Enter`  | Discard the selected tile.                              |
| `r`            | Riichi-discard the selected tile (legal only if you're menzen tenpai with ≥1000 points and ≥4 wall draws left). |
| `t`            | Declare tsumo on a self-drawn winning tile.             |
| `k`            | Closed kan or added kan on whatever's available.        |

### Call window (someone else discarded)

| Key                | Action                              |
| ------------------ | ----------------------------------- |
| `o`                | Ron.                                |
| `p`                | Pon.                                |
| `c`                | Chi (only from the player to your left). If there's more than one valid sequence, a picker opens — press `1`/`2`/`3` to choose. |
| `k`                | Open kan.                           |
| `space` / `x`      | Pass.                               |

If the call window doesn't offer something, the corresponding key is rejected and the log explains why.

### Anywhere

| Key            | Action                                                  |
| -------------- | ------------------------------------------------------- |
| `?`            | Toggle the help overlay.                                |
| `g`            | Open / close the settings screen.                       |
| `T`            | Toggle the per-session stats panel.                     |
| `a`            | Toggle the discard-assist overlay (shanten-delta + danger hint under each of your tiles). |
| `S`            | Save the current game to `./riichi-save.json`.          |
| `L`            | Load `./riichi-save.json` and resume.                   |
| `Esc`          | Close any modal (quit-confirm, help, settings, stats, chi picker). |
| `q`            | Quit (press once to confirm, again to exit).            |

### Between hands

After a win or exhaustive draw, the end-of-hand modal shows the yaku list, han/fu, and payments. **Any key advances** to the next hand. After the last hand, a game-end summary appears; press `q` to exit.

## Settings (`g`)

Toggles persist to `./riichi-config.json`:

1. **ASCII glyphs** — same as `--ascii`.
2. **AI aggression** — Low / Medium / High. Raises riichi rate and call frequency.
3. **Color theme** — Default / High-contrast.
4. **Kuitan** — allow open tanyao as a yaku.
5. **Aka per suit** — 0, 1, or 2 red fives per suit.

Rule changes take effect at the next hand.

## Saves & replays

- `S` writes a save file with the original seed plus every action so far. `L` re-runs the action log on a fresh engine to restore exactly the same state.
- Stats (`T`) are per-session and cover hands played, wins by yaku bucket, deal-ins, exhaustive draws, and average placement.

## Implemented rules

- Standard hands + chiitoitsu + kokushi.
- All standard yaku and yakuman (incl. pure 9‑wait chuuren, tanki suuankou, 13‑wait kokushi).
- Fu: base 20, pinfu/chiitoitsu fixed forms, set fu by type and open/closed, wait fu (kanchan/penchan/tanki), pair fu (yakuhai), tsumo/menzen-ron bonus, rounded up to 10.
- Han/fu → points with mangan / haneman / baiman / sanbaiman / yakuman caps, dealer multipliers, oya bonus.
- Dora, aka-dora, uradora (on riichi wins) as han bonuses only.
- Riichi: 1000-point bet, ippatsu window, tile lock, uradora reveal, double riichi.
- Furiten: permanent (own discards), temporary (skipped a ron), riichi-locked.
- Calls: chi/pon/kan (open / closed / added / shouminkan), chankan, kan replacement draw and dora-indicator timing.
- Exhaustive draw with tenpai payments and renchan, abortive draws (4-riichi, 4-kan, 9-terminals first-discard).
- Pao (sekinin barai) for daisangen / daisuushii / suukantsu.

## Crate layout

- `crates/riichi-core/` — pure rules engine, no I/O.
- `crates/riichi-ai/` — heuristic agent (ukeire + danger scoring).
- `crates/riichi-tui/` — the `riichi` binary (ratatui + crossterm).

## Tests

```sh
cargo test --workspace
```

181 tests across the three crates, plus a 100-hand random-agent self-play smoke test.
