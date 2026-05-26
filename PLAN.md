# Riichi Mahjong TUI — Implementation Plan

**Stack:** Rust + `ratatui` + `crossterm`
**Scope:** Single-player vs 3 AI, full WRC/Japanese rules, functional TUI layout.

---

## 1. Goals & non-goals

**Goals**
- Complete, rules-correct Riichi (hanchan + tonpuusen), playable end-to-end in a terminal.
- Strong-enough heuristic AI for 3 opponents (not pro-level, but plausibly competitive).
- Clean separation: rules engine has zero TUI dependencies and is independently testable.

**Non-goals (v1)**
- Networked multiplayer, accounts, ranking.
- ML-based AI (Suphx-style). Reserve as a possible v2 swap behind the AI trait.
- Mouse support, sound, animations.

---

## 2. Crate layout

Single Cargo workspace, three crates — keeps the rules engine reusable and forces a clean boundary.

```
mahjong/
  Cargo.toml                    # workspace
  crates/
    riichi-core/                # pure rules engine, no I/O
      src/
        tile.rs                 # Tile, Suit, Honor, aka-dora flag
        hand.rs                 # Hand representation (34-array + meld list)
        wall.rs                 # Wall, dead wall, dora indicators, rinshan
        meld.rs                 # Chi/Pon/Kan (open/closed/added)
        shanten.rs              # shanten + ukeire calculator
        agari.rs                # win-decomposition into sets
        yaku.rs                 # all yaku + yakuman detection
        fu.rs                   # fu calculation
        score.rs                # han/fu -> points, payment splits, tenpai payments
        furiten.rs              # permanent + temporary furiten
        state.rs                # GameState, RoundState, PlayerState
        action.rs               # Action enum (Draw, Discard, Riichi, Chi, Pon, Kan, Ron, Tsumo, Pass)
        engine.rs               # state machine: validates + applies actions, emits Events
        rules.rs                # rule variants (kuitan, aka, red five count, oyaagari, etc.)
        rng.rs                  # seeded RNG for reproducible games/tests
    riichi-ai/                  # AI player(s) consuming riichi-core
      src/
        agent.rs                # trait Agent { fn act(&mut self, view: &PlayerView) -> Action }
        heuristic.rs            # efficiency + safety heuristic agent
        eval.rs                 # tile-efficiency, danger scoring, fold logic
    riichi-tui/                 # ratatui app, the binary
      src/
        main.rs
        app.rs                  # app state, event loop
        input.rs                # key handling, command parser
        view/                   # rendering (table, hand, discards, info panel, log)
          mod.rs
          table.rs
          hand.rs
          discards.rs
          info.rs
          modals.rs             # call prompts, riichi confirmation, end-of-hand scoring
        controller.rs           # bridges UI <-> engine, drives AI turns async
        persist.rs              # save/load + replay file format
```

---

## 3. Phased milestones

Each phase ends in a runnable, testable state. Don't move on until tests for the prior phase are green.

### Phase 1 — Core types & wall (week 1)
- `Tile`, `Suit`, `Honor`, aka-dora flag; index <-> tile bijection (0..=33 for kinds, with separate aka flags).
- `Wall`: 136 tiles, configurable aka count (default 3), dead wall layout, dora/uradora indicator stack, rinshan draws, live-wall exhaustion detection.
- Seeded RNG so any game is reproducible from `(seed, rule_config)`.
- **Done when:** can deal 4 hands of 13 + 14, draw to exhaustion, dora indicator advances correctly on kan.

### Phase 2 — Hand math (week 1–2)
- Shanten calculator for standard / chiitoitsu / kokushi forms — implement the classical recursive "remove sets then pairs" with memoization; verify against a known test corpus.
- Ukeire (acceptance tile) calculation built on shanten.
- Agari decomposition: every valid way a 14-tile hand can split into 4 sets + 1 pair (needed because yaku/fu depend on the chosen decomposition; pick the highest-scoring split per rules).
- **Done when:** shanten matches a reference corpus on 10k+ random hands; agari finds all decompositions for ambiguous hands (e.g. 2233445566778).

### Phase 3 — Yaku, fu, scoring (week 2–3)
This is the highest-risk phase. Build a large test table per yaku.

- All standard yaku: riichi, ippatsu, mentsumo, pinfu, tanyao, yakuhai (round/seat/dragons), iipeikou, sanshoku doujun/doukou, ittsuu, chanta, junchan, honitsu, chinitsu, toitoi, sanankou, sankantsu, shousangen, honroutou, chiitoitsu, ryanpeikou, double riichi, haitei/houtei/rinshan/chankan, nagashi mangan.
- All yakuman: kokushi (+13-way wait), suuankou (+tanki wait), daisangen, shousuushii, daisuushii, tsuuiisou, ryuuiisou, chinroutou, chuuren poutou (+pure 9-way), suukantsu, tenhou, chiihou.
- Fu calculation: base 20, pinfu/chiitoitsu fixed, set fu by type and open/closed, pair fu (yakuhai), wait fu (kanchan/penchan/tanki), tsumo/menzen-ron bonus, rounded up to 10.
- Score table: han/fu -> points, with mangan/haneman/baiman/sanbaiman/yakuman caps; payment splits (tsumo from dealer vs non-dealer, ron payer, oya bonus).
- Dora / aka-dora / uradora as han bonuses (no yaku on their own).
- **Done when:** ~200 hand-crafted test cases cover every yaku, every fu rule, every score boundary. CSV-driven test table is easiest to extend.

### Phase 4 — Engine state machine (week 3–4)
- `Action` enum + per-state legal-action computation.
- Turn flow: draw → (optional kan/riichi/tsumo) → discard → (others may chi/pon/kan/ron) → next.
- Riichi mechanics: 1000-point bet, ippatsu window, tile lock, uradora reveal on win.
- Furiten: permanent (any wait tile in own discards), temporary (skipped a ron), riichi-furiten (skipped + in riichi = ron-locked rest of hand).
- Calls: chi (left player only), pon, kan (open/closed/added/shouminkan), chankan ron on added kan, kan replacement draw + new dora indicator timing.
- Exhaustive draw: tenpai payments (nooten penalty 3000 split), renchan rules, dealer-tenpai dealer-keep.
- Abortive draws: 4-riichi, 4-kan (unless one player has all 4), 9-terminals/honors first-discard, 3-ron (rule variant — make configurable).
- Pao (sekinin barai) for daisangen / daisuushii / suukantsu when triggered by an obvious feeder.
- Chombo handling (mostly AI bug-prevention, but spec it).
- **Done when:** can simulate full 1000-game self-play with random agents and never panic / never produce illegal states.

### Phase 5 — AI agent (week 4–5)
Single heuristic agent good enough to feel like a real opponent.
- **Offense:** maximize ukeire-weighted shanten progression; prefer hands with realizable yaku (track yaku candidates as hand develops).
- **Defense:** when behind shanten or someone is in riichi, compute per-tile danger (genbutsu / suji / kabe / no-chance) and fold by discarding safest.
- **Calls:** call only when it strictly improves shanten *and* doesn't kill the only viable yaku (don't pon away menzen if your only yaku is riichi).
- **Riichi decision:** riichi if menzen tenpai, ≥1000 points, not dealer-last-round-leading edge case; configurable aggression knob.
- **Done when:** 4 AIs self-play 1000 hanchan without rule violations and final placement distribution is roughly uniform across seats.

### Phase 6 — TUI (week 5–6)
- Layout (ratatui constraints):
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
- Tile glyphs: Unicode mahjong block (U+1F000..) with ASCII fallback toggle (some terminals render width inconsistently — test on iTerm2, Terminal.app, Alacritty, Kitty).
- Input model: number keys 1–13 select a hand tile; `d` discard, `r` riichi, `t` tsumo, `c` chi, `p` pon, `k` kan, `o` ron, `space`/`x` pass on a call window. Vim-style hjkl optional.
- Modals: call prompt (timer-less; AI waits for you), riichi confirmation, end-of-hand scoring breakdown (han, fu, yaku list, payments).
- Color: hand sorted, dora highlighted, riichi declarations underlined, dangerous tiles dimmed when assisting (configurable).
- **Done when:** can play a full hanchan keyboard-only without ever needing to know what the engine is doing.

### Phase 7 — Persistence & polish (week 6+)
- Replay format: append-only event log per hand (seed + actions); replay viewer with step/back.
- Save/load mid-game (serialize `GameState`).
- Settings screen: rule variants, AI aggression, glyph mode, color theme.
- Stats: per-session win rate, deal-in rate, average placement.

---

## 4. Testing strategy

The rules engine must have aggressive test coverage — bugs here are silent and ruin trust.

- **Unit:** every yaku, every fu rule, every score cell.
- **Property tests** (`proptest`): for any random legal hand, shanten ≥ 0; for any tenpai hand, ukeire set is non-empty; for any winning hand, at least one yaku.
- **Reference corpus:** pull a published shanten/yaku test corpus (e.g. from open-source mahjong projects like `tenhou-log`, `mahjong-utils`) and assert byte-equal output.
- **Self-play smoke:** 10k random-agent games in CI must complete without panics or illegal-state assertions.
- **Replay round-trip:** every recorded game replays to the identical final state.

---

## 5. Risk areas (rank-ordered)

1. **Fu calculation** — many edge cases (which wait counts as which, open pinfu invalidation, tsumo pinfu special). Build the test table *first*, code second.
2. **Multi-decomposition agari** — a hand like 11223344556677 can be read as chiitoitsu or ryanpeikou; you must pick the higher-scoring split *per the rules*, not the first found.
3. **Chankan + shouminkan timing** — added-kan can be ronned (chankan) except on kokushi-tenpai depending on ruleset.
4. **Furiten interaction with riichi** — once in riichi, missing a ron locks you out for the hand.
5. **Pao** — only triggers on the specific feeder tile for the third dragon / fourth wind / fourth kan; payment splits change.
6. **Terminal rendering of mahjong glyphs** — Unicode tile widths are inconsistent; budget a half-day for an ASCII fallback path.

---

## 6. Suggested first PR

Phase 1 + skeleton of Phase 2: `Tile`, `Wall`, `Hand`, shanten with a small test set. That's enough surface to validate the architecture before committing to the larger engine.
