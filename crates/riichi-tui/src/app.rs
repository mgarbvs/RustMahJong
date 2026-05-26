use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use riichi_ai::{Agent, HeuristicAgent};
use riichi_core::{
    action::Action,
    engine::{Engine, Event},
    meld::Seat,
    rules::RuleConfig,
    state::DecisionKind,
    tile::TileKind,
    yaku::Yaku,
};

use crate::persist::{
    HandRecord, RecordedAction, Replay, SerAction, SessionStats, Settings,
    WinBuckets, default_config_path, default_save_path, load_replay, load_settings,
    save_replay, save_settings,
};

// ── Hand-end summary ──────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub enum HandOutcome {
    Win {
        winner: Seat,
        by_tsumo: bool,
        loser: Option<Seat>,
    },
    ExhaustiveDraw,
    AbortiveDraw { reason: String },
}

#[derive(Clone, Debug)]
pub struct ScoreSummary {
    pub outcome: HandOutcome,
    pub yaku: Vec<(Yaku, u8)>,
    pub dora: u8,
    pub uradora: u8,
    pub aka: u8,
    pub han: u32,
    pub fu: u32,
    pub deltas: [i32; 4],
}

// ── Input mode ────────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub enum InputMode {
    /// Human player must discard (or tsumo / kan).
    SelectingDiscard,
    /// A discard happened and human may call.
    AwaitingCall {
        can_chi: bool,
        can_pon: bool,
        can_kan: bool,
        can_ron: bool,
    },
    /// Multiple chi options available; pick with number key.
    ChiPicker { options: Vec<TileKind> },
    /// Engine is handling a draw for an AI player; human waits.
    AwaitingDraw,
    /// Hand just finished; showing result modal.
    ShowingHandEnd,
    /// Game finished.
    ShowingGameEnd,
    /// Confirmation prompt.
    ConfirmQuit,
    /// Help modal.
    Help,
    /// Settings screen.
    Settings,
    /// Per-session stats modal.
    ShowingStats,
}

// ── App ────────────────────────────────────────────────────────────────────────

pub struct App {
    pub engine: Engine,
    pub agents: [Box<dyn Agent>; 3], // East=0, West=1, North=2
    pub log: VecDeque<String>,
    pub input_mode: InputMode,
    pub selected_hand_index: usize,
    pub ascii: bool,
    pub ai_pause_ms: u64,
    pub last_score_summary: Option<ScoreSummary>,
    pub game_over: bool,
    /// Session statistics.
    pub stats: SessionStats,
    /// Current settings (applied on next new game).
    pub settings: Settings,
    /// Replay record being built (seed + all completed hands + current hand actions).
    pub replay: Replay,
    /// Seed used for this game.
    pub seed: u64,
    /// Whether discard assistance overlay is active.
    pub discard_assist: bool,
}

const LOG_CAP: usize = 30;

impl App {
    pub fn new(seed: u64, ascii: bool, ai_pause_ms: u64) -> Self {
        // Load settings from disk if available.
        let settings = load_settings(&default_config_path()).unwrap_or_default();

        let rules = settings.rules.clone();
        let mut engine = Engine::new(rules.clone(), seed);
        let events = engine.start_hand();

        let aggr = match settings.ai_aggression {
            0 => 0.3,
            2 => 0.9,
            _ => 0.6,
        };
        let agents: [Box<dyn Agent>; 3] = [
            Box::new(HeuristicAgent::new(aggr, seed.wrapping_add(1))),
            Box::new(HeuristicAgent::new(aggr, seed.wrapping_add(2))),
            Box::new(HeuristicAgent::new(aggr, seed.wrapping_add(3))),
        ];

        let replay = Replay::new(seed, rules);

        let mut app = App {
            engine,
            agents,
            log: VecDeque::with_capacity(LOG_CAP),
            input_mode: InputMode::AwaitingDraw,
            selected_hand_index: 0,
            ascii: ascii || settings.ascii,
            ai_pause_ms,
            last_score_summary: None,
            game_over: false,
            stats: SessionStats::default(),
            settings,
            replay,
            seed,
            discard_assist: false,
        };

        app.process_events(&events);
        app.sync_input_mode();
        app
    }

    pub fn is_game_over(&self) -> bool {
        self.game_over
    }

    pub(crate) fn push_log(&mut self, msg: impl Into<String>) {
        if self.log.len() >= LOG_CAP {
            self.log.pop_front();
        }
        self.log.push_back(msg.into());
    }

    /// Drive a single AI turn if it's an AI's turn. Returns true if an action was taken.
    pub fn tick(&mut self) -> anyhow::Result<bool> {
        if self.game_over {
            return Ok(false);
        }
        if self.engine.is_hand_over() {
            return Ok(false);
        }
        // Modal overlays freeze background AI so we don't stomp the user's modal.
        if matches!(
            self.input_mode,
            InputMode::ConfirmQuit
                | InputMode::Help
                | InputMode::Settings
                | InputMode::ShowingStats
                | InputMode::ChiPicker { .. }
        ) {
            return Ok(false);
        }

        let decision = self.engine.current_decision();

        // Hand-end modes: human must press key to advance.
        if matches!(self.input_mode, InputMode::ShowingHandEnd | InputMode::ShowingGameEnd) {
            return Ok(false);
        }

        // If it's a call window and it involves South, block for human.
        if decision.kind == DecisionKind::CallWindow {
            // Check if South can act.
            let legal = self.engine.legal_actions();
            if legal.seat != Seat::South {
                // It's South's turn in the call window.
                // Actually legal_actions returns the actions for the decision seat,
                // but in a call window any non-discarding seat acts.
                // We need the South legal actions specifically.
            }
            // Check if South has any option in this call window.
            let south_legal = compute_south_legal(&self.engine);
            if south_legal.can_ron || !south_legal.can_chi.is_empty() || south_legal.can_pon || south_legal.can_open_kan {
                // South may act — await human input.
                self.input_mode = InputMode::AwaitingCall {
                    can_chi: !south_legal.can_chi.is_empty(),
                    can_pon: south_legal.can_pon,
                    can_kan: south_legal.can_open_kan,
                    can_ron: south_legal.can_ron,
                };
                // Drive other seats to pass automatically
                self.drive_ai_passes()?;
                return Ok(false);
            }
            // South can only pass — drive all AI passes and let engine resolve.
            self.drive_ai_passes()?;
            return Ok(true);
        }

        // If it's South's draw or discard turn, block for human.
        if decision.seat == Seat::South {
            self.sync_input_mode();
            return Ok(false);
        }

        // AI turn — determine which agent to use.
        let agent_idx = match decision.seat {
            Seat::East  => 0,
            Seat::West  => 1,
            Seat::North => 2,
            Seat::South => return Ok(false),
        };

        // Handle Draw automatically (the engine requires Draw action to perform the draw).
        if decision.kind == DecisionKind::Draw || decision.kind == DecisionKind::DrawRinshan {
            let action = Action::Draw;
            self.record_action(decision.seat, &action);
            let events = self.engine.apply(decision.seat, action)?;
            self.process_events(&events);
            self.sync_input_mode();
            return Ok(true);
        }

        let view = self.engine.view(decision.seat);
        let legal = self.engine.legal_actions();
        let action = self.agents[agent_idx].act(&view, &legal);
        let action_label = action_label(&action);
        self.record_action(decision.seat, &action);
        let events = self.engine.apply(decision.seat, action)?;
        self.push_log(format!("{}: {action_label}", seat_name(decision.seat)));
        self.process_events(&events);
        self.sync_input_mode();
        Ok(true)
    }

    /// Have all AI seats pass in a call window (used when South can't or won't call).
    fn drive_ai_passes(&mut self) -> anyhow::Result<()> {
        // Each non-South seat that hasn't passed yet must pass.
        // We do this up to 3 times (for E, W, N).
        for _ in 0..4 {
            if self.engine.is_hand_over() {
                break;
            }
            let dec = self.engine.current_decision();
            if dec.kind != DecisionKind::CallWindow {
                break;
            }
            if dec.seat == Seat::South {
                break;
            }
            let legal = self.engine.legal_actions();
            if legal.can_ron {
                let view = self.engine.view(dec.seat);
                let agent_idx = match dec.seat {
                    Seat::East  => 0,
                    Seat::West  => 1,
                    Seat::North => 2,
                    Seat::South => break,
                };
                let action = self.agents[agent_idx].act(&view, &legal);
                self.record_action(dec.seat, &action);
                let events = self.engine.apply(dec.seat, action)?;
                self.process_events(&events);
            } else {
                let action = Action::Pass;
                self.record_action(dec.seat, &action);
                let events = self.engine.apply(dec.seat, action)?;
                self.process_events(&events);
            }
        }
        Ok(())
    }

    pub(crate) fn sync_input_mode(&mut self) {
        // Don't stomp over modal modes — including ConfirmQuit, otherwise the
        // AI tick can flip the mode away between your two `q` presses and you
        // can never actually confirm the quit.
        if matches!(
            self.input_mode,
            InputMode::Help
                | InputMode::Settings
                | InputMode::ShowingStats
                | InputMode::ConfirmQuit
                | InputMode::ChiPicker { .. }
        ) {
            return;
        }
        if self.engine.is_game_over() {
            self.game_over = true;
            self.input_mode = InputMode::ShowingGameEnd;
            return;
        }
        if self.engine.is_hand_over() {
            if !matches!(self.input_mode, InputMode::ShowingHandEnd) {
                self.input_mode = InputMode::ShowingHandEnd;
            }
            return;
        }

        let dec = self.engine.current_decision();
        match dec.kind {
            DecisionKind::Discard if dec.seat == Seat::South => {
                self.input_mode = InputMode::SelectingDiscard;
            }
            DecisionKind::Draw | DecisionKind::DrawRinshan if dec.seat == Seat::South => {
                self.input_mode = InputMode::AwaitingDraw;
            }
            DecisionKind::CallWindow => {
                let south_legal = compute_south_legal(&self.engine);
                if south_legal.can_ron || !south_legal.can_chi.is_empty() || south_legal.can_pon || south_legal.can_open_kan {
                    self.input_mode = InputMode::AwaitingCall {
                        can_chi: !south_legal.can_chi.is_empty(),
                        can_pon: south_legal.can_pon,
                        can_kan: south_legal.can_open_kan,
                        can_ron: south_legal.can_ron,
                    };
                } else {
                    self.input_mode = InputMode::AwaitingDraw;
                }
            }
            DecisionKind::GameOver => {
                self.game_over = true;
                self.input_mode = InputMode::ShowingGameEnd;
            }
            _ => {
                self.input_mode = InputMode::AwaitingDraw;
            }
        }
    }

    /// Advance past a finished hand into the next one.
    pub fn advance_hand(&mut self) {
        if self.engine.is_game_over() {
            self.input_mode = InputMode::ShowingGameEnd;
            return;
        }
        // Archive current hand actions.
        self.archive_current_hand();
        let events = self.engine.start_hand();
        self.last_score_summary = None;
        self.selected_hand_index = 0;
        self.process_events(&events);
        self.sync_input_mode();
    }

    /// Move current_hand_actions into hands list in the replay.
    fn archive_current_hand(&mut self) {
        let actions = std::mem::take(&mut self.replay.current_hand_actions);
        if actions.is_empty() {
            return;
        }
        // Record the round info from the engine state.
        if let Some(round) = self.engine.game.round.as_ref() {
            let record = HandRecord {
                round: round.round_wind,
                hand_no: round.hand_number,
                honba: round.honba,
                riichi_sticks: round.riichi_sticks,
                dealer: round.dealer_seat,
                actions,
            };
            self.replay.hands.push(record);
        }
    }

    /// Record an action into the current hand's replay log.
    pub fn record_action(&mut self, seat: Seat, action: &Action) {
        let ser = SerAction::from(action);
        self.replay.current_hand_actions.push(RecordedAction { seat, action: ser });
    }

    /// Save game to a file.
    pub fn save_game(&mut self, path: &Path) -> anyhow::Result<()> {
        save_replay(path, &self.replay)?;
        self.push_log(format!("Game saved to {}", path.display()));
        Ok(())
    }

    /// Load game from a file.
    pub fn load_game(&mut self, path: &Path) -> anyhow::Result<()> {
        let replay = load_replay(path)?;
        let engine = crate::persist::replay_to_engine(&replay)?;
        self.engine = engine;
        self.replay = replay;
        self.last_score_summary = None;
        self.selected_hand_index = 0;
        self.sync_input_mode();
        self.push_log(format!("Game loaded from {}", path.display()));
        Ok(())
    }

    /// Save settings to disk.
    pub fn save_settings_to_disk(&mut self) {
        let path = default_config_path();
        match save_settings(&path, &self.settings) {
            Ok(()) => self.push_log(format!("Settings saved to {}", path.display())),
            Err(e) => self.push_log(format!("Settings save failed: {e}")),
        }
    }

    /// Update stat buckets from a hand outcome.
    pub fn record_hand_outcome(&mut self, summary: &ScoreSummary) {
        self.stats.hands_played += 1;

        match &summary.outcome {
            HandOutcome::Win { winner, by_tsumo: _, loser } => {
                if *winner == Seat::South {
                    // South won — categorize.
                    let has_riichi = summary.yaku.iter().any(|(y, _)| {
                        matches!(y, Yaku::Riichi | Yaku::DoubleRiichi)
                    });
                    let has_tanyao = summary.yaku.iter().any(|(y, _)| matches!(y, Yaku::Tanyao));
                    let has_yakuhai = summary.yaku.iter().any(|(y, _)| matches!(y, Yaku::Yakuhai(_)));
                    if has_riichi {
                        self.stats.wins.riichi += 1;
                    } else if has_tanyao {
                        self.stats.wins.tanyao += 1;
                    } else if has_yakuhai {
                        self.stats.wins.yakuhai += 1;
                    } else {
                        self.stats.wins.other += 1;
                    }
                } else if let Some(loser_seat) = loser {
                    if *loser_seat == Seat::South {
                        self.stats.deal_ins += 1;
                    }
                }
            }
            HandOutcome::ExhaustiveDraw => {
                self.stats.exhaustive_draws += 1;
            }
            HandOutcome::AbortiveDraw { .. } => {}
        }

        // Record placement by score.
        let scores = self.engine.game.scores;
        let south_score = scores[Seat::South.index() as usize];
        let placement = scores.iter().filter(|&&s| s > south_score).count() as u32 + 1;
        self.stats.placement_sum += placement;
        self.stats.placement_count += 1;
    }

    pub(crate) fn process_events(&mut self, events: &[Event]) {
        for ev in events {
            match ev {
                Event::Deal { wall_remaining } => {
                    self.push_log(format!("New hand dealt. Wall: {wall_remaining}"));
                }
                Event::Draw { seat, tile, .. } => {
                    if *seat == Seat::South {
                        let g = if self.ascii { tile.ascii() } else { tile.kind.unicode().to_string() };
                        self.push_log(format!("You drew: {g}"));
                    }
                }
                Event::Discard { seat, tile, riichi } => {
                    let g = if self.ascii { tile.ascii() } else { tile.kind.unicode().to_string() };
                    let r = if *riichi { " [RIICHI]" } else { "" };
                    self.push_log(format!("{} discards {g}{r}", seat_name(*seat)));
                }
                Event::Riichi { seat } => {
                    self.push_log(format!("{} declares Riichi!", seat_name(*seat)));
                }
                Event::Ron { winner, loser, tile, yaku } => {
                    let g = if self.ascii { tile.ascii() } else { tile.kind.unicode().to_string() };
                    self.push_log(format!(
                        "{} wins by Ron on {g} from {}! {}han",
                        seat_name(*winner), seat_name(*loser), yaku.total_han()
                    ));
                    self.last_score_summary = Some(ScoreSummary {
                        outcome: HandOutcome::Win {
                            winner: *winner,
                            by_tsumo: false,
                            loser: Some(*loser),
                        },
                        yaku: yaku.yaku.clone(),
                        dora: yaku.dora,
                        uradora: yaku.uradora,
                        aka: yaku.aka,
                        han: yaku.total_han(),
                        fu: 0,
                        deltas: [0; 4],
                    });
                }
                Event::Tsumo { winner, tile, yaku } => {
                    let g = if self.ascii { tile.ascii() } else { tile.kind.unicode().to_string() };
                    self.push_log(format!(
                        "{} wins by Tsumo on {g}! {}han",
                        seat_name(*winner), yaku.total_han()
                    ));
                    self.last_score_summary = Some(ScoreSummary {
                        outcome: HandOutcome::Win {
                            winner: *winner,
                            by_tsumo: true,
                            loser: None,
                        },
                        yaku: yaku.yaku.clone(),
                        dora: yaku.dora,
                        uradora: yaku.uradora,
                        aka: yaku.aka,
                        han: yaku.total_han(),
                        fu: 0,
                        deltas: [0; 4],
                    });
                }
                Event::ScoreChange { deltas } => {
                    if let Some(ref mut summary) = self.last_score_summary {
                        summary.deltas = *deltas;
                    }
                }
                Event::ExhaustiveDraw { tenpai } => {
                    let who: Vec<&str> = Seat::ALL.iter()
                        .filter(|&&s| tenpai[s.index() as usize])
                        .map(|s| seat_name(*s))
                        .collect();
                    self.push_log(format!("Exhaustive draw. Tenpai: {}", if who.is_empty() { "none".to_string() } else { who.join(", ") }));
                    self.last_score_summary = Some(ScoreSummary {
                        outcome: HandOutcome::ExhaustiveDraw,
                        yaku: Vec::new(),
                        dora: 0, uradora: 0, aka: 0, han: 0, fu: 0,
                        deltas: [0; 4],
                    });
                }
                Event::AbortiveDraw { reason } => {
                    let label = format!("{reason:?}");
                    self.push_log(format!("Abortive draw: {label}"));
                    self.last_score_summary = Some(ScoreSummary {
                        outcome: HandOutcome::AbortiveDraw { reason: label },
                        yaku: Vec::new(),
                        dora: 0, uradora: 0, aka: 0, han: 0, fu: 0,
                        deltas: [0; 4],
                    });
                }
                Event::HandEnd { .. } => {
                    self.input_mode = InputMode::ShowingHandEnd;
                    // Record stats from the last summary.
                    if let Some(summary) = self.last_score_summary.clone() {
                        self.record_hand_outcome(&summary);
                    }
                }
                Event::GameEnd { scores } => {
                    self.push_log(format!(
                        "Game over! Scores: E={} S={} W={} N={}",
                        scores[0], scores[1], scores[2], scores[3]
                    ));
                    self.game_over = true;
                    self.input_mode = InputMode::ShowingGameEnd;
                }
                Event::Chi { caller, from, tile, .. } => {
                    let g = if self.ascii { tile.ascii() } else { tile.kind.unicode().to_string() };
                    self.push_log(format!("{} chi from {} ({g})", seat_name(*caller), seat_name(*from)));
                }
                Event::Pon { caller, from, tile, .. } => {
                    let g = if self.ascii { tile.ascii() } else { tile.kind.unicode().to_string() };
                    self.push_log(format!("{} pon from {} ({g})", seat_name(*caller), seat_name(*from)));
                }
                Event::Kan { seat, kind, tile } => {
                    let g = if self.ascii { tile.ascii().to_string() } else { tile.unicode().to_string() };
                    self.push_log(format!("{} kan {g} ({kind:?})", seat_name(*seat)));
                }
                Event::NewDora { indicator } => {
                    let g = if self.ascii { indicator.kind.ascii().to_string() } else { indicator.kind.unicode().to_string() };
                    self.push_log(format!("New dora indicator: {g}"));
                }
            }
        }
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

pub fn seat_name(seat: Seat) -> &'static str {
    match seat {
        Seat::East  => "East",
        Seat::South => "South",
        Seat::West  => "West",
        Seat::North => "North",
    }
}

fn action_label(action: &Action) -> String {
    match action {
        Action::Draw => "draws".into(),
        Action::Discard { tile, riichi } => {
            let r = if *riichi { " [riichi]" } else { "" };
            format!("discards {}{r}", tile.kind.ascii())
        }
        Action::Chi { low, .. } => format!("chi ({})", low.ascii()),
        Action::Pon { kind, .. } => format!("pon ({})", kind.ascii()),
        Action::OpenKan { kind, .. } => format!("open-kan ({})", kind.ascii()),
        Action::ClosedKan { kind } => format!("closed-kan ({})", kind.ascii()),
        Action::AddedKan { kind } => format!("added-kan ({})", kind.ascii()),
        Action::Tsumo => "tsumo!".into(),
        Action::Ron => "ron!".into(),
        Action::Pass => "passes".into(),
    }
}

/// Compute legal actions for South specifically (used when we're in a call window).
pub fn compute_south_legal(engine: &Engine) -> riichi_core::engine::LegalActions {
    // We use the engine's legal_actions which returns actions for the decision seat.
    // In a call window the decision seat is the discarding player.
    // We need to compute what South can do by checking legal_actions from South's perspective.
    // The engine's legal_actions() only returns the decision seat's actions.
    // We need to call it in a way that gives us South's options.
    // Since the engine doesn't expose per-seat call window actions directly,
    // we check the round state manually.
    let Some(round) = engine.game.round.as_ref() else {
        return empty_legal();
    };

    if round.current_decision.kind != DecisionKind::CallWindow {
        return empty_legal();
    }

    let discard_seat = round.current_decision.seat;
    if discard_seat == Seat::South {
        return empty_legal();
    }

    let Some((_, tile)) = round.last_discard else {
        return empty_legal();
    };

    let south = &round.players[Seat::South.index() as usize];
    let tile_kind = tile.kind;

    // Ron check
    let can_ron = riichi_core::furiten::can_win_on(south, tile_kind)
        && !riichi_core::furiten::is_furiten(south);

    // Pon check
    let can_pon = south.hand.closed[tile_kind.index() as usize] >= 2
        && !south.is_in_riichi();

    // Open kan check
    let can_open_kan = south.hand.closed[tile_kind.index() as usize] >= 3
        && !south.is_in_riichi();

    // Chi check (only if South is left of discarding seat)
    let can_chi = discard_seat.shimocha() == Seat::South
        && !south.is_in_riichi()
        && can_chi_with(&south.hand, tile_kind);

    riichi_core::engine::LegalActions {
        seat: Seat::South,
        can_tsumo: false,
        can_discard: vec![],
        can_riichi: vec![],
        can_closed_kan: vec![],
        can_added_kan: vec![],
        can_ron,
        can_chi: if can_chi { chi_options(&south.hand, tile_kind) } else { vec![] },
        can_pon,
        can_open_kan,
        can_pass: true,
        can_kyuushu: false,
    }
}

fn empty_legal() -> riichi_core::engine::LegalActions {
    riichi_core::engine::LegalActions {
        seat: Seat::South,
        can_tsumo: false,
        can_discard: vec![],
        can_riichi: vec![],
        can_closed_kan: vec![],
        can_added_kan: vec![],
        can_ron: false,
        can_chi: vec![],
        can_pon: false,
        can_open_kan: false,
        can_pass: false,
        can_kyuushu: false,
    }
}

fn can_chi_with(hand: &riichi_core::hand::Hand, tile: riichi_core::tile::TileKind) -> bool {
    !chi_options(hand, tile).is_empty()
}

pub fn chi_options_pub(hand: &riichi_core::hand::Hand, tile: riichi_core::tile::TileKind) -> Vec<riichi_core::tile::TileKind> {
    chi_options(hand, tile)
}

fn chi_options(hand: &riichi_core::hand::Hand, tile: riichi_core::tile::TileKind) -> Vec<riichi_core::tile::TileKind> {
    use riichi_core::tile::TileKind;
    if tile.is_honor() {
        return vec![];
    }
    let n = tile.number();
    let suit = tile.suit();
    let mut lows = vec![];
    // Sequence: [tile-2, tile-1, tile], [tile-1, tile, tile+1], [tile, tile+1, tile+2]
    for &low_n in &[n.wrapping_sub(2), n.wrapping_sub(1), n] {
        if low_n < 1 || low_n > 7 { continue; }
        let low = TileKind::from_suit_number(suit, low_n);
        let mid = TileKind::from_suit_number(suit, low_n + 1);
        let high = TileKind::from_suit_number(suit, low_n + 2);
        // Tile is one of these; we need the other two in hand.
        let need: Vec<TileKind> = [low, mid, high].iter()
            .copied()
            .filter(|&k| k != tile)
            .collect();
        if need.iter().all(|&k| hand.closed[k.index() as usize] > 0) {
            lows.push(low);
        }
    }
    lows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_new_no_panic() {
        let app = App::new(42, true, 0);
        // Should not be game-over immediately
        assert!(!app.game_over);
    }

    #[test]
    fn app_tick_advances() {
        let mut app = App::new(42, true, 0);
        // Tick several times — should not panic and eventually some log appears.
        for _ in 0..50 {
            if app.game_over { break; }
            let _ = app.tick();
        }
        // Log should have at least one entry.
        assert!(!app.log.is_empty());
    }

    #[test]
    fn app_tick_hand_finishes() {
        let mut app = App::new(12345, true, 0);
        // Drive ticks until a hand ends. This test acts as a headless driver:
        // AI seats are driven by tick(), South auto-acts.
        for _ in 0..2000 {
            if app.engine.is_hand_over() || app.game_over {
                break;
            }
            let dec = app.engine.current_decision();
            match dec.kind {
                riichi_core::state::DecisionKind::GameOver => break,
                riichi_core::state::DecisionKind::Draw | riichi_core::state::DecisionKind::DrawRinshan => {
                    let evs = app.engine.apply(dec.seat, Action::Draw).unwrap_or_default();
                    app.process_events(&evs);
                    app.sync_input_mode();
                }
                riichi_core::state::DecisionKind::Discard => {
                    let legal = app.engine.legal_actions();
                    let tile_kind = if legal.can_tsumo {
                        // take the tsumo win
                        let evs = app.engine.apply(dec.seat, Action::Tsumo).unwrap_or_default();
                        app.process_events(&evs);
                        app.sync_input_mode();
                        continue;
                    } else if !legal.can_discard.is_empty() {
                        legal.can_discard[0]
                    } else {
                        break;
                    };
                    let tile = riichi_core::tile::Tile::new(tile_kind);
                    let evs = app.engine.apply(dec.seat, Action::Discard { tile, riichi: false }).unwrap_or_default();
                    app.process_events(&evs);
                    app.sync_input_mode();
                }
                riichi_core::state::DecisionKind::CallWindow => {
                    // Pass from every non-discarding seat.
                    let discard_seat = dec.seat;
                    for &s in &riichi_core::meld::Seat::ALL {
                        if s == discard_seat { continue; }
                        if app.engine.is_hand_over() { break; }
                        // Ignore errors (seat may have already passed).
                        let evs = app.engine.apply(s, Action::Pass).unwrap_or_default();
                        app.process_events(&evs);
                    }
                    app.sync_input_mode();
                }
            }
        }
        assert!(
            app.engine.is_hand_over() || app.game_over
            || matches!(app.input_mode, InputMode::ShowingHandEnd | InputMode::ShowingGameEnd),
            "expected hand to end, got {:?}", app.input_mode
        );
    }
}
