//! Game / round / player state — Phase 4.

use crate::hand::Hand;
use crate::meld::Seat;
use crate::rules::RuleConfig;
use crate::rng::GameRng;
use crate::tile::{Tile, TileKind, Wind};
use crate::wall::Wall;

// ── PlayerState ───────────────────────────────────────────────────────────────

/// One entry in a player's discard river.
#[derive(Clone, Debug)]
pub struct RiverTile {
    pub tile: Tile,
    /// True if this was the tile the player discarded when declaring riichi.
    pub riichi_declared: bool,
    /// True if this tile was called by another player (visually rotated).
    pub was_called: bool,
}

/// Persistent state for one player seat within a hand.
#[derive(Clone, Debug)]
pub struct PlayerState {
    pub hand: Hand,
    /// Discards in order.
    pub river: Vec<RiverTile>,
    pub score: i32,
    pub seat_wind: Wind,
    pub is_riichi: bool,
    pub is_double_riichi: bool,
    /// Ippatsu window: true from riichi declaration until any call or own next draw.
    pub ippatsu_valid: bool,
    /// Turn number (0-indexed from deal) on which riichi was declared.
    pub riichi_turn: Option<u32>,
    /// Locked after missing a ron on a wait tile in own river. Clears on win or new hand.
    pub permanent_furiten: bool,
    /// Set when a player skips a ron opportunity. Clears on player's next draw.
    pub temporary_furiten: bool,
    /// Pao (sekinin barai) responsibility: which player fed the winning meld.
    pub pao_from: Option<Seat>,
}

impl PlayerState {
    pub fn new(seat_wind: Wind, score: i32) -> Self {
        PlayerState {
            hand: Hand::new(),
            river: Vec::new(),
            score,
            seat_wind,
            is_riichi: false,
            is_double_riichi: false,
            ippatsu_valid: false,
            riichi_turn: None,
            permanent_furiten: false,
            temporary_furiten: false,
            pao_from: None,
        }
    }

    pub fn is_in_riichi(&self) -> bool {
        self.is_riichi || self.is_double_riichi
    }

    /// Whether this player is furiten in any form.
    pub fn is_furiten(&self) -> bool {
        self.permanent_furiten || self.temporary_furiten
    }
}

// ── RoundState ────────────────────────────────────────────────────────────────

/// Which kind of decision is required right now.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DecisionKind {
    /// Active player must draw (start of turn).
    Draw,
    /// Active player must draw from the rinshan (after kan).
    DrawRinshan,
    /// Active player must discard a tile (has 14 tiles).
    Discard,
    /// Other players may chi/pon/kan/ron (or pass) on a discard.
    CallWindow,
    /// Game is over; no decision.
    GameOver,
}

#[derive(Clone, Debug)]
pub struct Decision {
    pub kind: DecisionKind,
    /// The seat that must act (or, for CallWindow, all other players).
    pub seat: Seat,
}

/// Live state for a single hand/round.
#[derive(Clone, Debug)]
pub struct RoundState {
    pub wall: Wall,
    pub round_wind: Wind,
    /// 0..=3 for the four hands in a round.
    pub hand_number: u8,
    /// Renchan counter (honba sticks).
    pub honba: u32,
    /// Riichi sticks on the table (kyoutaku).
    pub riichi_sticks: u32,
    /// Absolute seat index of the dealer for this hand.
    pub dealer_seat: Seat,
    /// Seat currently taking their turn (the active player).
    pub turn_seat: Seat,
    pub players: [PlayerState; 4],
    /// The most recently discarded tile and who discarded it.
    pub last_discard: Option<(Seat, Tile)>,
    /// Whether the last action was a kan (affects rinshan draw / ippatsu).
    pub last_action_was_kan: bool,
    /// Tracks if any call (chi/pon/kan) has been made this hand. Kills tenhou/chiihou/double-riichi.
    pub any_call_made: bool,
    /// True while the first uninterrupted go-around is in progress.
    pub first_go_round: bool,
    /// Number of complete turns taken (increments when active player discards).
    pub turn_count: u32,
    /// Tracks number of kans declared this hand (for suukaikan abort).
    pub kan_count: u32,
    /// Seat responsible for any suukaikan abort (single player = yakuman, multi = abort).
    pub kan_seats: Vec<Seat>,
    /// Number of 4-riichi declarations this hand.
    pub riichi_count: u32,
    /// Which players have declared riichi (for suuchariichi tracking).
    pub riichi_declared_seats: Vec<Seat>,
    /// Whether we are waiting for call decisions.
    pub waiting_for_calls: bool,
    /// Among those who can call, which have passed (or None if not in call window).
    pub call_passes: Vec<Seat>,
    /// Cached set of pending call options (call_type, seat) for the call window.
    pub pending_rons: Vec<Seat>,
    /// Track which player's discard started the call window.
    pub call_window_discard_seat: Option<Seat>,
    /// Tracks winds discarded first-go for suufon renda check.
    pub first_discards: Vec<Option<TileKind>>,
    pub current_decision: Decision,
}

impl RoundState {
    /// Index 0-3 for a seat.
    pub fn player(&self, seat: Seat) -> &PlayerState {
        &self.players[seat.index() as usize]
    }

    pub fn player_mut(&mut self, seat: Seat) -> &mut PlayerState {
        &mut self.players[seat.index() as usize]
    }

    pub fn is_dealer(&self, seat: Seat) -> bool {
        seat == self.dealer_seat
    }

    pub fn total_kan_count(&self) -> u32 {
        self.kan_count
    }
}

// ── GameState ─────────────────────────────────────────────────────────────────

/// Persistent state across hands within the full game.
#[derive(Clone, Debug)]
pub struct GameState {
    pub rules: RuleConfig,
    pub rng: GameRng,
    /// East=0, South=1 round wind progression.
    pub game_wind: Wind,
    /// How many times the round wind has advanced (0 = first East round, etc.).
    pub game_round: u8,
    /// Dealer rotates each hand (unless renchan).
    pub dealer_seat: Seat,
    /// Scores shared with round state; updated at hand end.
    pub scores: [i32; 4],
    /// Current live round (None if between hands or game over).
    pub round: Option<Box<RoundState>>,
    /// Honba count carried between hands.
    pub honba: u32,
    /// Riichi sticks on the table (kyoutaku) carried between hands.
    pub riichi_sticks: u32,
    /// Number of complete hands played.
    pub hands_played: u32,
    /// Seat winds in this game (seat 0 = East always, but players may rotate).
    pub seat_winds: [Wind; 4],
}

impl GameState {
    pub fn new(rules: RuleConfig, seed: u64) -> Self {
        let scores = [rules.starting_points; 4];
        GameState {
            rng: crate::rng::from_seed(seed),
            rules,
            game_wind: Wind::East,
            game_round: 0,
            dealer_seat: Seat::East,
            scores,
            round: None,
            honba: 0,
            riichi_sticks: 0,
            hands_played: 0,
            seat_winds: [Wind::East, Wind::South, Wind::West, Wind::North],
        }
    }

    pub fn wind_for_seat(&self, seat: Seat) -> Wind {
        self.seat_winds[seat.index() as usize]
    }

    /// Deal a fresh hand. Builds the wall, deals 13 tiles to each player, dealer draws +1.
    pub fn start_hand(&mut self) -> RoundState {
        let mut wall = Wall::new(&mut self.rng, &self.rules);

        let dealer = self.dealer_seat;
        let round_wind = self.game_wind;

        let mut players: [PlayerState; 4] = [
            PlayerState::new(self.seat_winds[0], self.scores[0]),
            PlayerState::new(self.seat_winds[1], self.scores[1]),
            PlayerState::new(self.seat_winds[2], self.scores[2]),
            PlayerState::new(self.seat_winds[3], self.scores[3]),
        ];

        // Deal 13 tiles to each player in seat order.
        for _ in 0..13 {
            for seat in Seat::ALL {
                let tile = wall.draw().expect("wall should have enough tiles for deal");
                players[seat.index() as usize].hand.add(tile);
            }
        }

        // Dealer draws 14th tile.
        let dealer_draw = wall.draw().expect("wall should have 14th tile for dealer");
        players[dealer.index() as usize].hand.add(dealer_draw);
        players[dealer.index() as usize].hand.last_drawn = Some(dealer_draw);

        let first_decision = Decision {
            kind: DecisionKind::Discard,
            seat: dealer,
        };

        RoundState {
            wall,
            round_wind,
            hand_number: self.hands_played as u8 % 4,
            honba: self.honba,
            riichi_sticks: self.riichi_sticks,
            dealer_seat: dealer,
            turn_seat: dealer,
            players,
            last_discard: None,
            last_action_was_kan: false,
            any_call_made: false,
            first_go_round: true,
            turn_count: 0,
            kan_count: 0,
            kan_seats: Vec::new(),
            riichi_count: 0,
            riichi_declared_seats: Vec::new(),
            waiting_for_calls: false,
            call_passes: Vec::new(),
            pending_rons: Vec::new(),
            call_window_discard_seat: None,
            first_discards: vec![None; 4],
            current_decision: first_decision,
        }
    }
}

// ── Nooten payment table ───────────────────────────────────────────────────────

/// Compute score changes at exhaustive draw.
/// Returns (delta per seat): positive = gain, negative = loss.
/// Standard splits (total 3000):
///   1 tenpai: +3000, 3 nooten: -1000 each
///   2 tenpai: +1500 each, 2 nooten: -1500 each
///   3 tenpai: +1000 each, 1 nooten: -3000
///   0 or 4 tenpai: no payment
pub fn nooten_payments(tenpai: &[bool; 4]) -> [i32; 4] {
    let count = tenpai.iter().filter(|&&t| t).count();
    let mut deltas = [0i32; 4];
    match count {
        0 | 4 => {}
        1 => {
            for (i, &t) in tenpai.iter().enumerate() {
                deltas[i] = if t { 3000 } else { -1000 };
            }
        }
        2 => {
            for (i, &t) in tenpai.iter().enumerate() {
                deltas[i] = if t { 1500 } else { -1500 };
            }
        }
        3 => {
            for (i, &t) in tenpai.iter().enumerate() {
                deltas[i] = if t { 1000 } else { -3000 };
            }
        }
        _ => unreachable!(),
    }
    deltas
}
