//! Persistence: replay format, save/load, and settings.
//!
//! We avoid serializing `Hand` (which contains `[u8;34]`) by storing only
//! the minimal seed + rule config + action log needed to reproduce the game.

use std::path::Path;

use anyhow::{Context, Result};
use riichi_core::{
    action::Action,
    engine::Engine,
    meld::Seat,
    rules::RuleConfig,
    tile::{TileKind, Wind},
};
use serde::{Deserialize, Serialize};

// ── SerAction ─────────────────────────────────────────────────────────────────

/// Serde-friendly mirror of `Action`. Uses raw u8 for TileKind to stay simple.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum SerAction {
    Draw,
    Discard { kind: u8, aka: bool, riichi: bool },
    Chi { low: u8, called_kind: u8, called_aka: bool },
    Pon { kind: u8, called_kind: u8, called_aka: bool },
    OpenKan { kind: u8, called_kind: u8, called_aka: bool },
    ClosedKan { kind: u8 },
    AddedKan { kind: u8 },
    Tsumo,
    Ron,
    Pass,
}

impl From<&Action> for SerAction {
    fn from(a: &Action) -> Self {
        match a {
            Action::Draw => SerAction::Draw,
            Action::Discard { tile, riichi } => SerAction::Discard {
                kind: tile.kind.index(),
                aka: tile.aka,
                riichi: *riichi,
            },
            Action::Chi { low, called } => SerAction::Chi {
                low: low.index(),
                called_kind: called.kind.index(),
                called_aka: called.aka,
            },
            Action::Pon { kind, called } => SerAction::Pon {
                kind: kind.index(),
                called_kind: called.kind.index(),
                called_aka: called.aka,
            },
            Action::OpenKan { kind, called } => SerAction::OpenKan {
                kind: kind.index(),
                called_kind: called.kind.index(),
                called_aka: called.aka,
            },
            Action::ClosedKan { kind } => SerAction::ClosedKan { kind: kind.index() },
            Action::AddedKan { kind } => SerAction::AddedKan { kind: kind.index() },
            Action::Tsumo => SerAction::Tsumo,
            Action::Ron => SerAction::Ron,
            Action::Pass => SerAction::Pass,
        }
    }
}

impl From<&SerAction> for Action {
    fn from(s: &SerAction) -> Self {
        use riichi_core::tile::Tile;
        match s {
            SerAction::Draw => Action::Draw,
            SerAction::Discard { kind, aka, riichi } => {
                let tile_kind = TileKind::from_index(*kind);
                let tile = if *aka { Tile::aka(tile_kind) } else { Tile::new(tile_kind) };
                Action::Discard { tile, riichi: *riichi }
            }
            SerAction::Chi { low, called_kind, called_aka } => {
                let called_tile_kind = TileKind::from_index(*called_kind);
                let called = if *called_aka {
                    Tile::aka(called_tile_kind)
                } else {
                    Tile::new(called_tile_kind)
                };
                Action::Chi { low: TileKind::from_index(*low), called }
            }
            SerAction::Pon { kind, called_kind, called_aka } => {
                let called_tile_kind = TileKind::from_index(*called_kind);
                let called = if *called_aka {
                    Tile::aka(called_tile_kind)
                } else {
                    Tile::new(called_tile_kind)
                };
                Action::Pon { kind: TileKind::from_index(*kind), called }
            }
            SerAction::OpenKan { kind, called_kind, called_aka } => {
                let called_tile_kind = TileKind::from_index(*called_kind);
                let called = if *called_aka {
                    Tile::aka(called_tile_kind)
                } else {
                    Tile::new(called_tile_kind)
                };
                Action::OpenKan { kind: TileKind::from_index(*kind), called }
            }
            SerAction::ClosedKan { kind } => Action::ClosedKan { kind: TileKind::from_index(*kind) },
            SerAction::AddedKan { kind } => Action::AddedKan { kind: TileKind::from_index(*kind) },
            SerAction::Tsumo => Action::Tsumo,
            SerAction::Ron => Action::Ron,
            SerAction::Pass => Action::Pass,
        }
    }
}

// ── RecordedAction ────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecordedAction {
    pub seat: Seat,
    pub action: SerAction,
}

// ── HandRecord ────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HandRecord {
    pub round: Wind,
    pub hand_no: u8,
    pub honba: u32,
    pub riichi_sticks: u32,
    pub dealer: Seat,
    pub actions: Vec<RecordedAction>,
}

// ── Replay ────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Replay {
    pub seed: u64,
    pub rules: RuleConfig,
    pub hands: Vec<HandRecord>,
    /// Actions for the currently in-progress hand (if save mid-game).
    #[serde(default)]
    pub current_hand_actions: Vec<RecordedAction>,
}

impl Replay {
    pub fn new(seed: u64, rules: RuleConfig) -> Self {
        Replay {
            seed,
            rules,
            hands: Vec::new(),
            current_hand_actions: Vec::new(),
        }
    }
}

// ── I/O helpers ───────────────────────────────────────────────────────────────

pub fn save_replay(path: &Path, replay: &Replay) -> Result<()> {
    let json = serde_json::to_string_pretty(replay).context("serialise replay")?;
    std::fs::write(path, json).with_context(|| format!("write {}", path.display()))?;
    Ok(())
}

pub fn load_replay(path: &Path) -> Result<Replay> {
    let data = std::fs::read_to_string(path)
        .with_context(|| format!("read {}", path.display()))?;
    let replay: Replay = serde_json::from_str(&data).context("deserialise replay")?;
    Ok(replay)
}

/// Apply all completed hand records plus current_hand_actions to a fresh engine,
/// returning the engine at the end of its final applied action.
pub fn replay_to_engine(replay: &Replay) -> Result<Engine> {
    let mut engine = Engine::new(replay.rules.clone(), replay.seed);

    for hand_record in &replay.hands {
        engine.start_hand();
        for ra in &hand_record.actions {
            let action = Action::from(&ra.action);
            engine
                .apply(ra.seat, action)
                .map_err(|e| anyhow::anyhow!("replay error: {e:?}"))?;
        }
    }

    // Apply current (in-progress) hand actions.
    if !replay.current_hand_actions.is_empty() {
        engine.start_hand();
        for ra in &replay.current_hand_actions {
            let action = Action::from(&ra.action);
            engine
                .apply(ra.seat, action)
                .map_err(|e| anyhow::anyhow!("replay mid-hand error: {e:?}"))?;
        }
    }

    Ok(engine)
}

// ── Default save path ─────────────────────────────────────────────────────────

pub fn default_save_path() -> std::path::PathBuf {
    // Try $HOME first; fall back to current directory.
    if let Ok(home) = std::env::var("HOME") {
        std::path::PathBuf::from(home).join(".riichi-save.json")
    } else {
        std::path::PathBuf::from("./riichi-save.json")
    }
}

pub fn default_config_path() -> std::path::PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        std::path::PathBuf::from(home).join(".riichi-config.json")
    } else {
        std::path::PathBuf::from("./riichi-config.json")
    }
}

// ── Settings ─────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    pub ascii: bool,
    /// AI aggression: 0=low, 1=medium, 2=high.
    pub ai_aggression: u8,
    /// Color theme: 0=default, 1=high-contrast.
    pub color_theme: u8,
    pub rules: RuleConfig,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            ascii: false,
            ai_aggression: 1,
            color_theme: 0,
            rules: RuleConfig::default(),
        }
    }
}

pub fn save_settings(path: &Path, settings: &Settings) -> Result<()> {
    let json = serde_json::to_string_pretty(settings).context("serialise settings")?;
    std::fs::write(path, json).with_context(|| format!("write {}", path.display()))?;
    Ok(())
}

pub fn load_settings(path: &Path) -> Result<Settings> {
    let data = std::fs::read_to_string(path)
        .with_context(|| format!("read {}", path.display()))?;
    let settings: Settings = serde_json::from_str(&data).context("deserialise settings")?;
    Ok(settings)
}

// ── Session stats ─────────────────────────────────────────────────────────────

/// Yaku-bucket categories for win tracking.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WinBuckets {
    pub riichi: u32,
    pub tanyao: u32,
    pub yakuhai: u32,
    pub other: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SessionStats {
    pub hands_played: u32,
    pub wins: WinBuckets,
    pub deal_ins: u32,
    pub exhaustive_draws: u32,
    /// Sum of placements (1-4) at hand-end, for computing average.
    pub placement_sum: u32,
    /// How many placements have been recorded.
    pub placement_count: u32,
}

impl SessionStats {
    pub fn avg_placement(&self) -> f32 {
        if self.placement_count == 0 {
            return 0.0;
        }
        self.placement_sum as f32 / self.placement_count as f32
    }

    pub fn win_rate(&self) -> f32 {
        if self.hands_played == 0 {
            return 0.0;
        }
        let total_wins = self.wins.riichi + self.wins.tanyao + self.wins.yakuhai + self.wins.other;
        total_wins as f32 / self.hands_played as f32
    }

    pub fn deal_in_rate(&self) -> f32 {
        if self.hands_played == 0 {
            return 0.0;
        }
        self.deal_ins as f32 / self.hands_played as f32
    }

    /// Render a simple stats string.
    pub fn render_string(&self) -> String {
        let total_wins =
            self.wins.riichi + self.wins.tanyao + self.wins.yakuhai + self.wins.other;
        format!(
            "Hands: {}  Wins: {} ({:.0}%)  Deal-ins: {} ({:.0}%)  Draws: {}  Avg placement: {:.1}",
            self.hands_played,
            total_wins,
            self.win_rate() * 100.0,
            self.deal_ins,
            self.deal_in_rate() * 100.0,
            self.exhaustive_draws,
            self.avg_placement(),
        )
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use riichi_core::tile::{Suit, Tile};

    // Test 5: SerAction <-> Action round-trip for all variants.
    #[test]
    fn ser_action_roundtrip_draw() {
        let a = Action::Draw;
        let s = SerAction::from(&a);
        let back = Action::from(&s);
        assert!(matches!(back, Action::Draw));
    }

    #[test]
    fn ser_action_roundtrip_discard() {
        let kind = TileKind::from_suit_number(Suit::Man, 3);
        let tile = Tile::new(kind);
        let a = Action::Discard { tile, riichi: true };
        let s = SerAction::from(&a);
        let back = Action::from(&s);
        match back {
            Action::Discard { tile: t, riichi: r } => {
                assert_eq!(t.kind, kind);
                assert!(!t.aka);
                assert!(r);
            }
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn ser_action_roundtrip_chi() {
        let low = TileKind::from_suit_number(Suit::Pin, 3);
        let called = Tile::new(TileKind::from_suit_number(Suit::Pin, 5));
        let a = Action::Chi { low, called };
        let s = SerAction::from(&a);
        let back = Action::from(&s);
        match back {
            Action::Chi { low: l, called: c } => {
                assert_eq!(l, low);
                assert_eq!(c.kind, called.kind);
            }
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn ser_action_roundtrip_tsumo() {
        let a = Action::Tsumo;
        let s = SerAction::from(&a);
        let back = Action::from(&s);
        assert!(matches!(back, Action::Tsumo));
    }

    #[test]
    fn ser_action_roundtrip_pass() {
        let a = Action::Pass;
        let s = SerAction::from(&a);
        let back = Action::from(&s);
        assert!(matches!(back, Action::Pass));
    }

    #[test]
    fn ser_action_roundtrip_aka() {
        let kind = TileKind::from_suit_number(Suit::Man, 5);
        let tile = Tile::aka(kind);
        let a = Action::Discard { tile, riichi: false };
        let s = SerAction::from(&a);
        let back = Action::from(&s);
        match back {
            Action::Discard { tile: t, riichi: r } => {
                assert_eq!(t.kind, kind);
                assert!(t.aka);
                assert!(!r);
            }
            _ => panic!("wrong variant"),
        }
    }

    // Test 3: Settings serialize round-trip.
    #[test]
    fn settings_roundtrip() {
        let s = Settings {
            ascii: true,
            ai_aggression: 2,
            color_theme: 1,
            rules: RuleConfig {
                kuitan: false,
                tonpuusen: true,
                ..RuleConfig::default()
            },
        };
        let json = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.ascii, s.ascii);
        assert_eq!(back.ai_aggression, s.ai_aggression);
        assert_eq!(back.color_theme, s.color_theme);
        assert_eq!(back.rules.kuitan, s.rules.kuitan);
        assert_eq!(back.rules.tonpuusen, s.rules.tonpuusen);
    }

    // Test 4: Stats accumulator.
    #[test]
    fn stats_accumulator() {
        let mut stats = SessionStats::default();
        assert_eq!(stats.hands_played, 0);
        assert_eq!(stats.win_rate(), 0.0);

        // Simulate 5 hands.
        for i in 0..5u32 {
            stats.hands_played += 1;
            if i < 2 {
                stats.wins.riichi += 1;
            } else if i == 2 {
                stats.deal_ins += 1;
            } else {
                stats.exhaustive_draws += 1;
            }
            // Record placement (1-4).
            let placement = (i % 4) + 1;
            stats.placement_sum += placement;
            stats.placement_count += 1;
        }

        assert_eq!(stats.hands_played, 5);
        assert_eq!(stats.wins.riichi, 2);
        assert_eq!(stats.deal_ins, 1);
        assert_eq!(stats.exhaustive_draws, 2);
        let wr = stats.win_rate();
        assert!((wr - 0.4).abs() < 0.01, "win rate = {wr}");
        let dir = stats.deal_in_rate();
        assert!((dir - 0.2).abs() < 0.01, "deal-in rate = {dir}");
        // avg placement = (1+2+3+4+1)/5 = 11/5 = 2.2
        let ap = stats.avg_placement();
        assert!((ap - 2.2).abs() < 0.01, "avg placement = {ap}");
    }

    // Test 8: Stats modal renders a string.
    #[test]
    fn stats_render_string() {
        let mut stats = SessionStats::default();
        stats.hands_played = 10;
        stats.wins.riichi = 3;
        stats.wins.tanyao = 1;
        stats.deal_ins = 2;
        stats.exhaustive_draws = 4;
        stats.placement_sum = 20;
        stats.placement_count = 10;

        let s = stats.render_string();
        assert!(s.contains("Hands: 10"));
        assert!(s.contains("Wins: 4"));
        assert!(s.contains("40%") || s.contains("40"));
        assert!(s.contains("Avg placement: 2.0"));
    }

    // Test 1: Replay round-trip — build a tiny scripted replay, save, load, apply.
    #[test]
    fn replay_save_load_roundtrip() {
        let seed = 9876u64;
        let rules = RuleConfig::default();
        let replay = Replay {
            seed,
            rules,
            hands: vec![],
            current_hand_actions: vec![],
        };

        let dir = std::env::temp_dir();
        let path = dir.join("riichi_test_replay.json");
        save_replay(&path, &replay).unwrap();
        let loaded = load_replay(&path).unwrap();
        assert_eq!(loaded.seed, seed);
        assert_eq!(loaded.hands.len(), 0);
        let _ = std::fs::remove_file(&path);
    }

    // Test 2: Random-agent replay: run 1 hand recording actions, replay => final scores match.
    #[test]
    fn replay_roundtrip_with_actions() {
        let seed = 42u64;
        let rules = RuleConfig::default();
        let mut replay = Replay::new(seed, rules.clone());

        // Run one hand with simple draw-discard scripting.
        let mut engine = Engine::new(rules, seed);
        let start_events = engine.start_hand();
        let _ = start_events;

        // Drive a simple hand: always draw then discard first available tile.
        use riichi_core::{action::Action, state::DecisionKind, tile::Tile};
        let mut actions: Vec<RecordedAction> = Vec::new();

        for _ in 0..300 {
            if engine.is_hand_over() {
                break;
            }
            let dec = engine.current_decision();
            match dec.kind {
                DecisionKind::Draw | DecisionKind::DrawRinshan => {
                    let action = Action::Draw;
                    actions.push(RecordedAction { seat: dec.seat, action: SerAction::from(&action) });
                    let _ = engine.apply(dec.seat, action);
                }
                DecisionKind::Discard => {
                    let legal = engine.legal_actions();
                    if legal.can_tsumo {
                        let action = Action::Tsumo;
                        actions.push(RecordedAction { seat: dec.seat, action: SerAction::from(&action) });
                        let _ = engine.apply(dec.seat, action);
                    } else if !legal.can_discard.is_empty() {
                        let kind = legal.can_discard[0];
                        let tile = Tile::new(kind);
                        let action = Action::Discard { tile, riichi: false };
                        actions.push(RecordedAction { seat: dec.seat, action: SerAction::from(&action) });
                        let _ = engine.apply(dec.seat, action);
                    } else {
                        break;
                    }
                }
                DecisionKind::CallWindow => {
                    let discard_seat = dec.seat;
                    for &s in &riichi_core::meld::Seat::ALL {
                        if s == discard_seat { continue; }
                        if engine.is_hand_over() { break; }
                        let action = Action::Pass;
                        actions.push(RecordedAction { seat: s, action: SerAction::from(&action) });
                        let _ = engine.apply(s, action);
                    }
                }
                DecisionKind::GameOver => break,
            }
        }

        let final_scores = engine.game.scores;

        // Build replay with these actions.
        replay.current_hand_actions = actions;

        // Save and load.
        let dir = std::env::temp_dir();
        let path = dir.join("riichi_test_replay2.json");
        save_replay(&path, &replay).unwrap();
        let loaded = load_replay(&path).unwrap();
        let _ = std::fs::remove_file(&path);

        // Replay.
        let replayed = replay_to_engine(&loaded).unwrap();
        assert_eq!(replayed.game.scores, final_scores,
            "replayed scores {:?} != original {:?}", replayed.game.scores, final_scores);
    }
}
