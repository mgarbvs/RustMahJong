# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Commands

```sh
# Build and run
cargo run --release -p riichi-tui
cargo run --release -p riichi-tui -- --seed 42 --ascii --no-ai-pause

# Run all tests
cargo test --workspace

# Run tests for a single crate
cargo test -p riichi-core
cargo test -p riichi-ai
cargo test -p riichi-tui

# Run a specific test
cargo test -p riichi-core shanten
```

## Architecture

Three-crate workspace with a strict dependency hierarchy:

```
riichi-tui  →  riichi-ai  →  riichi-core
```

`riichi-core` has **zero I/O** and no TUI dependencies — it is the single source of truth for all rules, state, and scoring. All game logic belongs here.

### riichi-core

The engine is a state machine. The caller loop is:

1. `Engine::start_hand()` → emits `Event::Deal` + initial `Event::Draw`
2. `Engine::legal_actions()` → returns `LegalActions` for the current decision seat
3. `Engine::apply(seat, action)` → validates, mutates state, returns `Vec<Event>`
4. Repeat until `engine.is_hand_over()`, then `engine.start_hand()` again until `engine.is_game_over()`

**Decision cycle** (`DecisionKind` enum in `state.rs`):
- `Draw` / `DrawRinshan` → engine drives the draw automatically inside `apply`; the caller just sends `Action::Draw` to confirm
- `Discard` → active seat sends `Action::Discard { tile, riichi }`, `Action::Tsumo`, `Action::ClosedKan`, or `Action::AddedKan`
- `CallWindow` → any seat *other than* the discarding seat sends `Action::Ron`, `Action::Chi`, `Action::Pon`, `Action::OpenKan`, or `Action::Pass`; when all non-discarding seats have acted, the window closes automatically

**Key types:**
- `Tile` — kind (0–33 index) + aka (red-five) flag
- `Hand` — `closed: [u8; 34]` count array + `Vec<Meld>` + `last_drawn: Option<Tile>`
- `PlayerView` — what an AI or the TUI gets: own hand, all rivers, scores, dora indicators, `LegalActions`
- `LegalActions` — pre-computed per decision; never reconstruct manually
- `Event` — everything the engine produces: `Draw`, `Discard`, `Riichi`, `Chi`, `Pon`, `Kan`, `Ron`, `Tsumo`, `ScoreChange`, `ExhaustiveDraw`, `AbortiveDraw`, `HandEnd`, `GameEnd`

**Module map** (all in `crates/riichi-core/src/`):
- `tile.rs` — `Tile`, `TileKind`, `Suit`, `Wind`; index↔tile bijection
- `hand.rs` — `Hand`; meld list, closed-tile counts
- `wall.rs` — live wall, dead wall, dora/uradora stacks, rinshan draws
- `meld.rs` — `Meld`, `MeldKind`, `Seat`
- `shanten.rs` — shanten number + ukeire (acceptance set); memoized recursive algorithm
- `agari.rs` — winning decomposition into sets; handles multi-decomp (e.g. chiitoi vs ryanpeikou)
- `yaku.rs` — all standard yaku + all yakuman; consumes `Decomposition` + `WinContext`
- `fu.rs` — fu calculation from `Decomposition` + `FuContext`
- `score.rs` — han/fu → points; tsumo/ron payment splits; mangan/baiman/yakuman caps
- `furiten.rs` — permanent, temporary, and riichi-furiten tracking
- `state.rs` — `GameState`, `RoundState`, `PlayerState`, `Decision`, `DecisionKind`
- `engine.rs` — public API + entire state-machine dispatch
- `rules.rs` — `RuleConfig` (kuitan, aka count, tonpuusen, etc.)
- `action.rs` — `Action` enum

### riichi-ai

- `Agent` trait: `fn act(&mut self, view: &PlayerView, legal: &LegalActions) -> Action`
- `RandomAgent` — passes in call windows, discards the last drawn tile
- `HeuristicAgent` — offense: ukeire-weighted shanten progression; defense: per-tile danger scoring (genbutsu / suji / kabe); configurable aggression

### riichi-tui

- `app.rs` — `App` struct drives the main event loop; owns the `Engine` and 3 `HeuristicAgent`s; processes `Event`s into UI state
- `input.rs` — maps raw key events to `Action`s; handles tile-selection cursor
- `view/` — ratatui widgets split by panel: `table.rs` (center info), `hand.rs`, `discards.rs`, `info.rs`, `modals.rs` (call prompt, chi picker, end-of-hand scoring, help, settings, stats)
- `persist.rs` — save/load (`riichi-save.json`), settings (`riichi-config.json`), replay format (seed + action log), session stats

## Key constraints

- The engine never blocks or sleeps; AI turns are driven synchronously by the TUI's event loop with an optional pause for UX.
- `best_win_decomp` in `engine.rs` picks the highest-scoring decomposition when multiple exist (yakuman > regular, higher han wins). This is the critical multi-decomp selection path.
- Closed-kan in riichi is only legal when the kan does not change the tenpai wait set (`closed_kan_options_riichi` in `engine.rs`).
- Pao (sekinin barai) is tracked per player in `PlayerState::pao_from`; it changes payment routing in both ron and tsumo paths.
- Tile glyphs use Unicode U+1F000 block by default; `--ascii` / the settings toggle switches to e.g. `5m`, `Ew` labels. Width rendering is terminal-dependent — always test with the ASCII fallback.
