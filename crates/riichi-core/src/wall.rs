//! Wall + dead wall.
//!
//! Total 136 tiles. The wall is shuffled with a seeded RNG, then split:
//! - **Live wall:** 122 tiles drawn during normal play.
//! - **Dead wall:** 14 tiles serving as rinshan (4) and dora/uradora indicators (5+5).
//!
//! Hand ends in exhaustive draw when the live wall is empty (haitei tile is the
//! last live draw; houtei is the last discard).

use crate::rng::GameRng;
use crate::rules::RuleConfig;
use crate::tile::{Suit, Tile, TileKind, NUM_TILE_KINDS};
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};

pub const TOTAL_TILES: usize = 136;
pub const DEAD_WALL: usize = 14;
pub const LIVE_WALL: usize = TOTAL_TILES - DEAD_WALL; // 122

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Wall {
    /// Live wall, drawn from the *back* (Vec::pop) for O(1) draws.
    live: Vec<Tile>,
    /// Dead wall, 14 tiles:
    /// indices 0..4 = rinshan tiles (drawn 0,1,2,3 in order),
    /// indices 4..9 = dora indicators (revealed left-to-right),
    /// indices 9..14 = uradora indicators (revealed at win if winner was in riichi).
    dead: [Tile; DEAD_WALL],
    /// How many dora indicators are revealed (starts at 1 before play).
    dora_revealed: u8,
    /// How many rinshan tiles have been drawn (0..=4).
    rinshan_drawn: u8,
}

impl Wall {
    pub fn new(rng: &mut GameRng, rules: &RuleConfig) -> Self {
        let mut tiles = build_tile_set(rules.aka_per_suit);
        tiles.shuffle(rng);

        let dead_slice: Vec<Tile> = tiles.drain(0..DEAD_WALL).collect();
        let mut dead = [Tile::new(TileKind::from_index(0)); DEAD_WALL];
        for (i, t) in dead_slice.into_iter().enumerate() {
            dead[i] = t;
        }
        Wall {
            live: tiles,
            dead,
            dora_revealed: 1,
            rinshan_drawn: 0,
        }
    }

    pub fn live_remaining(&self) -> usize {
        self.live.len()
    }

    /// Draw from the live wall. Returns None if exhausted.
    pub fn draw(&mut self) -> Option<Tile> {
        self.live.pop()
    }

    /// Rinshan (replacement) draw after kan. Returns None if all 4 used.
    pub fn draw_rinshan(&mut self) -> Option<Tile> {
        if self.rinshan_drawn >= 4 {
            return None;
        }
        let t = self.dead[self.rinshan_drawn as usize];
        self.rinshan_drawn += 1;
        Some(t)
    }

    /// Reveal an additional dora indicator (called immediately after a kan declaration
    /// per most modern rules). Returns the new indicator, or None if all 5 revealed.
    pub fn reveal_kan_dora(&mut self) -> Option<Tile> {
        if self.dora_revealed >= 5 {
            return None;
        }
        self.dora_revealed += 1;
        Some(self.dora_indicators()[self.dora_revealed as usize - 1])
    }

    /// Slice of currently-revealed dora indicator tiles.
    pub fn dora_indicators(&self) -> &[Tile] {
        &self.dead[4..4 + self.dora_revealed as usize]
    }

    /// All uradora indicators (matching count to revealed dora). Only visible at agari
    /// for riichi winners.
    pub fn uradora_indicators(&self) -> &[Tile] {
        &self.dead[9..9 + self.dora_revealed as usize]
    }

    /// Are we at haitei (last live tile)?
    pub fn is_last_live_draw(&self) -> bool {
        self.live.len() == 1
    }

    pub fn is_exhausted(&self) -> bool {
        self.live.is_empty()
    }

    pub fn rinshan_drawn(&self) -> u8 {
        self.rinshan_drawn
    }
}

fn build_tile_set(aka_per_suit: u8) -> Vec<Tile> {
    let aka = aka_per_suit.min(4);
    let mut tiles = Vec::with_capacity(TOTAL_TILES);
    for idx in 0..NUM_TILE_KINDS as u8 {
        let kind = TileKind::from_index(idx);
        let is_five_suited = kind.is_suited() && kind.number() == 5;
        if is_five_suited {
            for j in 0..4u8 {
                tiles.push(Tile {
                    kind,
                    aka: j < aka,
                });
            }
        } else {
            for _ in 0..4 {
                tiles.push(Tile::new(kind));
            }
        }
    }
    debug_assert_eq!(tiles.len(), TOTAL_TILES);
    tiles
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng;

    #[test]
    fn wall_has_correct_composition() {
        let mut r = rng::from_seed(0xC0FFEE);
        let w = Wall::new(&mut r, &RuleConfig::default());
        assert_eq!(w.live_remaining(), LIVE_WALL);
        assert_eq!(w.dora_indicators().len(), 1);
        assert_eq!(w.uradora_indicators().len(), 1);
        // Count by kind across live + dead.
        let mut counts = [0u8; NUM_TILE_KINDS];
        for t in w.live.iter().chain(w.dead.iter()) {
            counts[t.kind.index() as usize] += 1;
        }
        for c in counts {
            assert_eq!(c, 4);
        }
    }

    #[test]
    fn aka_count_matches_rules() {
        let mut r = rng::from_seed(7);
        let rules = RuleConfig { aka_per_suit: 1, ..Default::default() };
        let w = Wall::new(&mut r, &rules);
        let aka: usize = w.live.iter().chain(w.dead.iter()).filter(|t| t.aka).count();
        assert_eq!(aka, 3);
    }

    #[test]
    fn rinshan_and_kan_dora() {
        let mut r = rng::from_seed(42);
        let mut w = Wall::new(&mut r, &RuleConfig::default());
        for _ in 0..4 {
            assert!(w.draw_rinshan().is_some());
        }
        assert!(w.draw_rinshan().is_none());
        for _ in 0..4 {
            assert!(w.reveal_kan_dora().is_some());
        }
        // 5 indicators total (1 initial + 4 revealed)
        assert_eq!(w.dora_indicators().len(), 5);
        assert!(w.reveal_kan_dora().is_none());
    }

    #[test]
    fn live_draw_exhausts() {
        let mut r = rng::from_seed(1);
        let mut w = Wall::new(&mut r, &RuleConfig::default());
        let mut drawn = 0;
        while w.draw().is_some() {
            drawn += 1;
        }
        assert_eq!(drawn, LIVE_WALL);
    }
}

// Silence the unused-imports warning during early phases while `Suit` is referenced only via tests elsewhere.
#[allow(dead_code)]
fn _ensure_suit_in_scope() -> Suit {
    Suit::Man
}
