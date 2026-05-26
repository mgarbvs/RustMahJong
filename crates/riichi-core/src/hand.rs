//! Player hand: closed tile counts + open melds.

use crate::meld::Meld;
use crate::tile::{Tile, TileKind, NUM_TILE_KINDS};

/// A player's hand. Closed portion tracked as a count per tile kind (the
/// canonical representation for shanten and yaku math); aka-5 holdings tracked
/// separately so dora math sees them but combinatorics don't.
#[derive(Clone, Debug)]
pub struct Hand {
    /// Counts of each kind in the closed (non-meld) portion of the hand.
    pub closed: [u8; NUM_TILE_KINDS],
    /// Aka-5 count held in the closed portion: [5m, 5p, 5s].
    pub aka_closed: [u8; 3],
    /// Open melds (calls + ankan/shouminkan declarations).
    pub melds: Vec<Meld>,
    /// Last drawn tile (the "tsumohai"). Always also counted in `closed`.
    pub last_drawn: Option<Tile>,
}

impl Default for Hand {
    fn default() -> Self {
        Hand {
            closed: [0; NUM_TILE_KINDS],
            aka_closed: [0; 3],
            melds: Vec::new(),
            last_drawn: None,
        }
    }
}

impl Hand {
    pub fn new() -> Self {
        Self::default()
    }

    /// Total tiles in closed portion.
    pub fn closed_total(&self) -> u32 {
        self.closed.iter().map(|&c| c as u32).sum()
    }

    /// Tiles consumed by open melds (3 for chi/pon, 3 for kan since the 4th doesn't count toward the 13/14 hand).
    pub fn meld_tile_count(&self) -> u32 {
        self.melds.len() as u32 * 3
    }

    /// Total "hand size" counted against the 13/14 limit. (Kans use 3.)
    pub fn hand_size(&self) -> u32 {
        self.closed_total() + self.meld_tile_count()
    }

    pub fn is_menzen(&self) -> bool {
        // Closed kans don't break menzen; any other meld does.
        self.melds.iter().all(|m| matches!(m.kind, crate::meld::MeldKind::ClosedKan))
    }

    pub fn kan_count(&self) -> usize {
        self.melds.iter().filter(|m| m.is_kan()).count()
    }

    pub fn add(&mut self, tile: Tile) {
        self.closed[tile.kind.index() as usize] += 1;
        if tile.aka {
            if let Some(i) = aka_slot(tile.kind) {
                self.aka_closed[i] += 1;
            }
        }
    }

    /// Remove one tile of `kind` from the closed portion. If `prefer_aka` is true and the
    /// kind is a 5 with an aka copy held, the aka is removed; otherwise a normal copy.
    /// Returns the removed Tile (with the correct aka flag), or None if absent.
    pub fn remove_kind(&mut self, kind: TileKind, prefer_aka: bool) -> Option<Tile> {
        let i = kind.index() as usize;
        if self.closed[i] == 0 {
            return None;
        }
        self.closed[i] -= 1;
        let aka = if let Some(slot) = aka_slot(kind) {
            let have_aka = self.aka_closed[slot] > 0;
            let regular = self.closed[i] + 1 - self.aka_closed[slot];
            if prefer_aka && have_aka {
                self.aka_closed[slot] -= 1;
                true
            } else if regular == 0 && have_aka {
                // Only aka copies remain; must remove an aka.
                self.aka_closed[slot] -= 1;
                true
            } else {
                false
            }
        } else {
            false
        };
        Some(Tile { kind, aka })
    }

    /// How many aka copies of `kind` are held closed (0..=4).
    pub fn aka_count_of(&self, kind: TileKind) -> u8 {
        aka_slot(kind).map(|i| self.aka_closed[i]).unwrap_or(0)
    }

    /// Count of aka tiles across closed + melds.
    pub fn aka_total(&self) -> u8 {
        let from_melds: u8 = self
            .melds
            .iter()
            .flat_map(|m| m.tiles.iter())
            .map(|t| t.aka as u8)
            .sum();
        let from_closed: u8 = self.aka_closed.iter().sum();
        from_closed + from_melds
    }
}

/// Index 0/1/2 if `kind` is 5m/5p/5s, else None.
pub fn aka_slot(kind: TileKind) -> Option<usize> {
    use crate::tile::Suit;
    if kind.is_suited() && kind.number() == 5 {
        Some(match kind.suit() {
            Suit::Man => 0,
            Suit::Pin => 1,
            Suit::Sou => 2,
            Suit::Honor => unreachable!(),
        })
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile::Suit;

    #[test]
    fn add_and_remove() {
        let mut h = Hand::new();
        let t5m = TileKind::from_suit_number(Suit::Man, 5);
        h.add(Tile::aka(t5m));
        h.add(Tile::new(t5m));
        assert_eq!(h.closed[t5m.index() as usize], 2);
        assert_eq!(h.aka_count_of(t5m), 1);

        let removed = h.remove_kind(t5m, true).unwrap();
        assert!(removed.aka);
        assert_eq!(h.aka_count_of(t5m), 0);
        assert_eq!(h.closed[t5m.index() as usize], 1);

        let removed2 = h.remove_kind(t5m, true).unwrap();
        assert!(!removed2.aka);
    }
}
