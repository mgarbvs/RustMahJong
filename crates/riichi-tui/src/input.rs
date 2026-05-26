use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use riichi_core::{
    action::Action,
    meld::Seat,
    state::DecisionKind,
    tile::Tile,
};

use crate::app::{App, InputMode};
use crate::persist::default_save_path;
use crate::view::hand::closed_tiles_sorted;

impl App {
    pub fn handle_key(&mut self, key: KeyEvent) -> anyhow::Result<()> {
        // Global keys always available.
        match key.code {
            KeyCode::Char('q') | KeyCode::Char('Q') => {
                if matches!(self.input_mode, InputMode::ConfirmQuit) {
                    // Confirmed quit — signal game over so the loop exits.
                    self.game_over = true;
                } else if matches!(self.input_mode, InputMode::ShowingGameEnd) {
                    self.game_over = true;
                } else {
                    self.input_mode = InputMode::ConfirmQuit;
                }
                return Ok(());
            }
            KeyCode::Esc => {
                match self.input_mode.clone() {
                    InputMode::ConfirmQuit
                    | InputMode::Help
                    | InputMode::Settings
                    | InputMode::ShowingStats
                    | InputMode::ChiPicker { .. } => {
                        // Restore previous game mode.
                        let was_settings = matches!(self.input_mode, InputMode::Settings);
                        if was_settings {
                            self.save_settings_to_disk();
                        }
                        self.input_mode = InputMode::AwaitingDraw;
                        self.sync_input_mode();
                    }
                    _ => {}
                }
                return Ok(());
            }
            KeyCode::Char('?') => {
                if matches!(self.input_mode, InputMode::Help) {
                    self.input_mode = InputMode::AwaitingDraw;
                    self.sync_input_mode();
                } else {
                    self.input_mode = InputMode::Help;
                }
                return Ok(());
            }
            // Save game.
            KeyCode::Char('S') => {
                if !matches!(self.input_mode, InputMode::ConfirmQuit | InputMode::ShowingGameEnd) {
                    let path = default_save_path();
                    if let Err(e) = self.save_game(&path) {
                        self.push_log(format!("Save failed: {e}"));
                    }
                }
                return Ok(());
            }
            // Load game.
            KeyCode::Char('L') => {
                if !matches!(self.input_mode, InputMode::ConfirmQuit | InputMode::ShowingGameEnd) {
                    let path = default_save_path();
                    if let Err(e) = self.load_game(&path) {
                        self.push_log(format!("Load failed: {e}"));
                    }
                }
                return Ok(());
            }
            // Settings screen.
            KeyCode::Char('g') | KeyCode::Char('G') => {
                if matches!(self.input_mode, InputMode::Settings) {
                    self.save_settings_to_disk();
                    self.input_mode = InputMode::AwaitingDraw;
                    self.sync_input_mode();
                } else if !matches!(self.input_mode, InputMode::ConfirmQuit | InputMode::ShowingGameEnd) {
                    self.input_mode = InputMode::Settings;
                }
                return Ok(());
            }
            // Stats modal.
            KeyCode::Char('T') => {
                if matches!(self.input_mode, InputMode::ShowingStats) {
                    self.input_mode = InputMode::AwaitingDraw;
                    self.sync_input_mode();
                } else if !matches!(self.input_mode, InputMode::ConfirmQuit | InputMode::ShowingGameEnd) {
                    self.input_mode = InputMode::ShowingStats;
                }
                return Ok(());
            }
            // Discard assistance toggle.
            KeyCode::Char('a') | KeyCode::Char('A') => {
                if !matches!(self.input_mode, InputMode::ConfirmQuit | InputMode::ShowingGameEnd) {
                    self.discard_assist = !self.discard_assist;
                    self.push_log(if self.discard_assist {
                        "Discard assistance ON".to_string()
                    } else {
                        "Discard assistance OFF".to_string()
                    });
                }
                return Ok(());
            }
            _ => {}
        }

        // Don't process game keys if overlaying a non-game modal.
        if matches!(self.input_mode, InputMode::ConfirmQuit | InputMode::Help | InputMode::Settings | InputMode::ShowingStats) {
            // Allow settings keys in settings mode.
            if matches!(self.input_mode, InputMode::Settings) {
                self.handle_settings_keys(key)?;
            }
            return Ok(());
        }

        // ShowingHandEnd / ShowingGameEnd: any key to advance.
        if matches!(self.input_mode, InputMode::ShowingHandEnd) {
            self.advance_hand();
            return Ok(());
        }
        if matches!(self.input_mode, InputMode::ShowingGameEnd) {
            // Only q (handled above) exits.
            return Ok(());
        }

        match self.input_mode.clone() {
            InputMode::SelectingDiscard => {
                self.handle_discard_keys(key)?;
            }
            InputMode::AwaitingCall { can_chi, can_pon, can_kan, can_ron } => {
                self.handle_call_keys(key, can_chi, can_pon, can_kan, can_ron)?;
            }
            InputMode::ChiPicker { options } => {
                self.handle_chi_picker_keys(key, &options.clone())?;
            }
            InputMode::AwaitingDraw => {
                // Nothing the human can do; tick() will advance automatically.
            }
            _ => {}
        }

        Ok(())
    }

    fn handle_settings_keys(&mut self, key: KeyEvent) -> anyhow::Result<()> {
        match key.code {
            KeyCode::Char('1') => {
                self.settings.ascii = !self.settings.ascii;
                self.ascii = self.settings.ascii;
                self.push_log(format!("ASCII glyphs: {}", self.settings.ascii));
            }
            KeyCode::Char('2') => {
                self.settings.ai_aggression = (self.settings.ai_aggression + 1) % 3;
                let label = match self.settings.ai_aggression { 0 => "Low", 2 => "High", _ => "Medium" };
                self.push_log(format!("AI aggression: {label}"));
            }
            KeyCode::Char('3') => {
                self.settings.color_theme = (self.settings.color_theme + 1) % 2;
                let label = if self.settings.color_theme == 0 { "Default" } else { "High-contrast" };
                self.push_log(format!("Color theme: {label}"));
            }
            KeyCode::Char('4') => {
                self.settings.rules.kuitan = !self.settings.rules.kuitan;
                self.push_log(format!("Kuitan (open tanyao): {}", self.settings.rules.kuitan));
            }
            KeyCode::Char('5') => {
                self.settings.rules.aka_per_suit = match self.settings.rules.aka_per_suit {
                    0 => 1, 1 => 2, _ => 0,
                };
                self.push_log(format!("Aka per suit: {}", self.settings.rules.aka_per_suit));
            }
            _ => {}
        }
        Ok(())
    }

    fn handle_chi_picker_keys(&mut self, key: KeyEvent, options: &[riichi_core::tile::TileKind]) -> anyhow::Result<()> {
        match key.code {
            KeyCode::Esc => {
                // Cancel chi — pass instead.
                let events = self.engine.apply(Seat::South, Action::Pass)?;
                self.process_events(&events);
                self.sync_input_mode();
            }
            KeyCode::Char(c) if c.is_ascii_digit() => {
                let idx = c.to_digit(10).unwrap() as usize;
                if idx >= 1 && idx <= options.len() {
                    let low = options[idx - 1];
                    let tile = {
                        let Some(round) = self.engine.game.round.as_ref() else { return Ok(()); };
                        let Some((_, tile)) = round.last_discard else { return Ok(()); };
                        tile
                    };
                    let action = Action::Chi { low, called: tile };
                    self.record_action(Seat::South, &action);
                    let events = self.engine.apply(Seat::South, action)?;
                    self.process_events(&events);
                    self.sync_input_mode();
                    self.drive_ai_turns_if_needed()?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn handle_discard_keys(&mut self, key: KeyEvent) -> anyhow::Result<()> {
        let tiles = self.south_hand_tiles();
        let len = tiles.len();
        if len == 0 {
            return Ok(());
        }

        match key.code {
            // Number-key tile selection: 1-9, 0=10, -=11, ==12, `=13
            KeyCode::Char(c) => {
                let idx_opt = key_to_index(c);
                if let Some(idx) = idx_opt {
                    if idx < len {
                        self.selected_hand_index = idx;
                    }
                    return Ok(());
                }
                match c {
                    // Move cursor
                    'h' | 'H' => {
                        self.selected_hand_index = self.selected_hand_index.saturating_sub(1);
                    }
                    'l' | 'L' => {
                        if self.selected_hand_index + 1 < len {
                            self.selected_hand_index += 1;
                        }
                    }
                    'd' => self.try_discard(false)?,
                    'r' => self.try_discard(true)?,
                    't' => self.try_tsumo()?,
                    'k' => self.try_closed_or_added_kan()?,
                    _ => {}
                }
            }
            KeyCode::Left => {
                self.selected_hand_index = self.selected_hand_index.saturating_sub(1);
            }
            KeyCode::Right => {
                if self.selected_hand_index + 1 < len {
                    self.selected_hand_index += 1;
                }
            }
            KeyCode::Enter => {
                self.try_discard(false)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn handle_call_keys(&mut self, key: KeyEvent, can_chi: bool, can_pon: bool, can_kan: bool, can_ron: bool) -> anyhow::Result<()> {
        let pass_fn = |app: &mut App| -> anyhow::Result<()> {
            let action = Action::Pass;
            app.record_action(Seat::South, &action);
            let events = app.engine.apply(Seat::South, action)?;
            app.process_events(&events);
            app.sync_input_mode();
            Ok(())
        };

        match key.code {
            KeyCode::Char('o') | KeyCode::Char('O') => {
                if can_ron {
                    let action = Action::Ron;
                    self.record_action(Seat::South, &action);
                    let events = self.engine.apply(Seat::South, action)?;
                    self.process_events(&events);
                    self.sync_input_mode();
                } else {
                    self.push_log("Cannot ron.".to_string());
                }
            }
            KeyCode::Char('p') | KeyCode::Char('P') => {
                if can_pon {
                    self.do_pon()?;
                } else {
                    self.push_log("Cannot pon.".to_string());
                }
            }
            KeyCode::Char('c') | KeyCode::Char('C') => {
                if can_chi {
                    self.do_chi()?;
                } else {
                    self.push_log("Cannot chi.".to_string());
                }
            }
            KeyCode::Char('k') | KeyCode::Char('K') => {
                if can_kan {
                    self.do_open_kan()?;
                } else {
                    self.push_log("Cannot kan.".to_string());
                }
            }
            KeyCode::Char(' ') | KeyCode::Char('x') | KeyCode::Char('X') => {
                pass_fn(self)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn south_hand_tiles(&self) -> Vec<Tile> {
        let Some(round) = self.engine.game.round.as_ref() else { return vec![] };
        let hand = &round.players[Seat::South.index() as usize].hand;
        closed_tiles_sorted(hand.closed, hand)
    }

    fn selected_tile(&self) -> Option<Tile> {
        let tiles = self.south_hand_tiles();
        let idx = self.selected_hand_index.min(tiles.len().saturating_sub(1));
        tiles.into_iter().nth(idx)
    }

    fn try_discard(&mut self, riichi: bool) -> anyhow::Result<()> {
        let Some(tile) = self.selected_tile() else {
            self.push_log("No tile selected.".to_string());
            return Ok(());
        };

        let legal = self.engine.legal_actions();
        if riichi {
            if !legal.can_riichi.contains(&tile.kind) {
                self.push_log(format!("Cannot riichi with {}.", tile.kind.ascii()));
                return Ok(());
            }
        } else {
            if !legal.can_discard.contains(&tile.kind) {
                self.push_log(format!("Cannot discard {}.", tile.kind.ascii()));
                return Ok(());
            }
        }

        let action = Action::Discard { tile, riichi };
        self.record_action(Seat::South, &action);
        let events = self.engine.apply(Seat::South, action)?;
        self.process_events(&events);
        self.selected_hand_index = 0;
        self.sync_input_mode();

        // Drive AI through call window if human can't act.
        self.drive_ai_turns_if_needed()?;
        Ok(())
    }

    fn try_tsumo(&mut self) -> anyhow::Result<()> {
        let legal = self.engine.legal_actions();
        if !legal.can_tsumo {
            self.push_log("Cannot tsumo.".to_string());
            return Ok(());
        }
        let action = Action::Tsumo;
        self.record_action(Seat::South, &action);
        let events = self.engine.apply(Seat::South, action)?;
        self.process_events(&events);
        self.sync_input_mode();
        Ok(())
    }

    fn try_closed_or_added_kan(&mut self) -> anyhow::Result<()> {
        let legal = self.engine.legal_actions();
        if !legal.can_closed_kan.is_empty() {
            let kind = legal.can_closed_kan[0];
            let action = Action::ClosedKan { kind };
            self.record_action(Seat::South, &action);
            let events = self.engine.apply(Seat::South, action)?;
            self.process_events(&events);
            self.sync_input_mode();
            return Ok(());
        }
        if !legal.can_added_kan.is_empty() {
            let kind = legal.can_added_kan[0];
            let action = Action::AddedKan { kind };
            self.record_action(Seat::South, &action);
            let events = self.engine.apply(Seat::South, action)?;
            self.process_events(&events);
            self.sync_input_mode();
            return Ok(());
        }
        self.push_log("No kan available.".to_string());
        Ok(())
    }

    fn do_pon(&mut self) -> anyhow::Result<()> {
        let (kind, tile) = {
            let Some(round) = self.engine.game.round.as_ref() else { return Ok(()) };
            let Some((_, tile)) = round.last_discard else { return Ok(()) };
            (tile.kind, tile)
        };
        let action = Action::Pon { kind, called: tile };
        self.record_action(Seat::South, &action);
        let events = self.engine.apply(Seat::South, action)?;
        self.process_events(&events);
        self.sync_input_mode();
        Ok(())
    }

    fn do_chi(&mut self) -> anyhow::Result<()> {
        let tile = {
            let Some(round) = self.engine.game.round.as_ref() else { return Ok(()) };
            let Some((_, tile)) = round.last_discard else { return Ok(()) };
            tile
        };
        let south_hand = {
            let r = self.engine.game.round.as_ref().unwrap();
            r.players[Seat::South.index() as usize].hand.clone()
        };
        let options = crate::app::chi_options_pub(&south_hand, tile.kind);
        if options.is_empty() {
            self.push_log("No valid chi sequence.".to_string());
            return Ok(());
        }
        if options.len() == 1 {
            // Only one option — no picker needed.
            let low = options[0];
            let action = Action::Chi { low, called: tile };
            self.record_action(Seat::South, &action);
            let events = self.engine.apply(Seat::South, action)?;
            self.process_events(&events);
            self.sync_input_mode();
            self.drive_ai_turns_if_needed()?;
        } else {
            // Multiple options — open chi picker.
            self.input_mode = InputMode::ChiPicker { options };
        }
        Ok(())
    }

    fn do_open_kan(&mut self) -> anyhow::Result<()> {
        let (kind, tile) = {
            let Some(round) = self.engine.game.round.as_ref() else { return Ok(()) };
            let Some((_, tile)) = round.last_discard else { return Ok(()) };
            (tile.kind, tile)
        };
        let action = Action::OpenKan { kind, called: tile };
        self.record_action(Seat::South, &action);
        let events = self.engine.apply(Seat::South, action)?;
        self.process_events(&events);
        self.sync_input_mode();
        Ok(())
    }

    /// After South acts, drive any AI pass/call cycles that don't need human input.
    fn drive_ai_turns_if_needed(&mut self) -> anyhow::Result<()> {
        for _ in 0..100 {
            if self.engine.is_hand_over() || self.game_over { break; }
            let dec = self.engine.current_decision();
            if dec.seat == Seat::South { break; }
            if dec.kind == DecisionKind::CallWindow {
                // Check if South can act in this call window.
                let south_legal = crate::app::compute_south_legal(&self.engine);
                if south_legal.can_ron || !south_legal.can_chi.is_empty() || south_legal.can_pon || south_legal.can_open_kan {
                    self.sync_input_mode();
                    break;
                }
                // Otherwise drive AI pass.
                let pass = Action::Pass;
                self.record_action(dec.seat, &pass);
                let events = self.engine.apply(dec.seat, pass)?;
                self.process_events(&events);
                self.sync_input_mode();
            } else if dec.kind == DecisionKind::Draw || dec.kind == DecisionKind::DrawRinshan {
                if dec.seat == Seat::South { break; }
                let action = Action::Draw;
                self.record_action(dec.seat, &action);
                let events = self.engine.apply(dec.seat, action)?;
                self.process_events(&events);
                self.sync_input_mode();
            } else if dec.kind == DecisionKind::Discard {
                if dec.seat == Seat::South { break; }
                let agent_idx = match dec.seat {
                    Seat::East  => 0,
                    Seat::West  => 1,
                    Seat::North => 2,
                    Seat::South => break,
                };
                let view = self.engine.view(dec.seat);
                let legal = self.engine.legal_actions();
                let action = self.agents[agent_idx].act(&view, &legal);
                self.record_action(dec.seat, &action);
                let events = self.engine.apply(dec.seat, action)?;
                self.process_events(&events);
                self.sync_input_mode();
            } else {
                break;
            }
        }
        Ok(())
    }
}

/// Map a character key to a 0-based hand tile index.
fn key_to_index(c: char) -> Option<usize> {
    match c {
        '1' => Some(0),
        '2' => Some(1),
        '3' => Some(2),
        '4' => Some(3),
        '5' => Some(4),
        '6' => Some(5),
        '7' => Some(6),
        '8' => Some(7),
        '9' => Some(8),
        '0' => Some(9),
        '-' => Some(10),
        '=' => Some(11),
        '`' => Some(12),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_to_index_mapping() {
        assert_eq!(key_to_index('1'), Some(0));
        assert_eq!(key_to_index('9'), Some(8));
        assert_eq!(key_to_index('0'), Some(9));
        assert_eq!(key_to_index('-'), Some(10));
        assert_eq!(key_to_index('='), Some(11));
        assert_eq!(key_to_index('`'), Some(12));
        assert_eq!(key_to_index('d'), None);
    }

    #[test]
    fn quit_key_enters_confirm() {
        let mut app = crate::app::App::new(42, true, 0);
        // Drive to South's turn
        for _ in 0..100 {
            if matches!(app.input_mode, crate::app::InputMode::SelectingDiscard) { break; }
            let _ = app.tick();
        }
        app.handle_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::empty())).unwrap();
        assert!(matches!(app.input_mode, crate::app::InputMode::ConfirmQuit));
    }

    #[test]
    fn esc_cancels_quit() {
        let mut app = crate::app::App::new(42, true, 0);
        app.input_mode = crate::app::InputMode::ConfirmQuit;
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::empty())).unwrap();
        assert!(!matches!(app.input_mode, crate::app::InputMode::ConfirmQuit));
    }

    #[test]
    fn help_key_toggles() {
        let mut app = crate::app::App::new(42, true, 0);
        app.handle_key(KeyEvent::new(KeyCode::Char('?'), KeyModifiers::empty())).unwrap();
        assert!(matches!(app.input_mode, crate::app::InputMode::Help));
        app.handle_key(KeyEvent::new(KeyCode::Char('?'), KeyModifiers::empty())).unwrap();
        assert!(!matches!(app.input_mode, crate::app::InputMode::Help));
    }
}
