//! Winning-hand decomposition into 4 sets + pair.

use crate::meld::{Meld, MeldKind};
use crate::shanten::{kokushi_tiles, shanten, shanten_chiitoitsu, shanten_kokushi};
use crate::tile::{TileKind, NUM_TILE_KINDS};
use crate::hand::Hand;

// ── public types ──────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub enum SetShape {
    Sequence { low: TileKind },
    Triplet { kind: TileKind, concealed: bool },
    Kan { kind: TileKind, concealed: bool, added: bool },
}

#[derive(Clone, Debug)]
pub struct Decomposition {
    pub pair: TileKind,
    pub sets: Vec<SetShape>,
    /// The 14th tile that completed the hand.
    pub winning_tile: TileKind,
    pub wait: WaitShape,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum WaitShape {
    Ryanmen,          // two-sided sequence wait
    Kanchan,          // middle-of-sequence wait
    Penchan,          // edge wait (1-2 on 3, or 8-9 on 7)
    Shanpon,          // two-pair wait — winning tile completes one triplet
    Tanki,            // pair wait
    /// Special-form waits.
    Chiitoitsu,
    Kokushi,          // one-sided kokushi (13th orphan)
    KokushiThirteen,  // 13-way kokushi (all 13 already present)
}

// ── public API ─────────────────────────────────────────────────────────────────

/// True if adding `winning_tile` to `hand` produces a complete hand (-1 shanten).
pub fn is_winning(hand: &Hand, winning_tile: TileKind) -> bool {
    let mut h = hand.clone();
    h.closed[winning_tile.index() as usize] += 1;
    shanten(&h) == -1
}

/// Returns every valid decomposition of `hand` + `winning_tile`.
/// The `winning_tile` is the 14th tile and is NOT already in `hand.closed`.
pub fn decompose(hand: &Hand, winning_tile: TileKind) -> Vec<Decomposition> {
    let mut h = hand.clone();
    h.closed[winning_tile.index() as usize] += 1;

    let mut results: Vec<Decomposition> = Vec::new();

    // ── Standard form ─────────────────────────────────────────────────────────
    {
        // Convert open melds to SetShapes; they are already "placed".
        let meld_sets: Vec<SetShape> = hand.melds.iter().map(meld_to_set).collect();

        // Closed tile counts to work with.
        let mut closed = h.closed;

        // Find all ways to pick a pair then cover remaining tiles with sets.
        for pair_idx in 0..NUM_TILE_KINDS {
            if closed[pair_idx] < 2 {
                continue;
            }
            let pair_tile = TileKind::from_index(pair_idx as u8);
            closed[pair_idx] -= 2;

            // Try to cover the remaining closed tiles with (4 - melds.len()) sets.
            let sets_needed = 4usize.saturating_sub(hand.melds.len());
            let mut set_buf: Vec<SetShape> = meld_sets.clone();
            let mut working = closed;
            collect_sets(&mut working, sets_needed, &mut set_buf, &meld_sets, pair_tile, winning_tile, &mut results);

            closed[pair_idx] += 2;
        }
    }

    // ── Chiitoitsu ────────────────────────────────────────────────────────────
    if hand.melds.is_empty() {
        // h already has winning_tile added
        if shanten_chiitoitsu(&h) == -1 && h.closed[winning_tile.index() as usize] >= 2 {
            results.push(Decomposition {
                pair: winning_tile,
                sets: Vec::new(),
                winning_tile,
                wait: WaitShape::Chiitoitsu,
            });
        }
    }

    // ── Kokushi ───────────────────────────────────────────────────────────────
    if hand.melds.is_empty() && winning_tile.is_terminal_or_honor() {
        if shanten_kokushi(&h) == -1 {
            // Determine if this is 13-way or 1-way kokushi.
            // 13-way: before receiving winning_tile, all 13 orphans were already present.
            let pre_hand = hand; // original hand without winning_tile
            let all_13_present = kokushi_tiles()
                .all(|t| pre_hand.closed[t.index() as usize] >= 1);
            let wait = if all_13_present {
                WaitShape::KokushiThirteen
            } else {
                WaitShape::Kokushi
            };
            // Use winning_tile as pair (it's the doubled tile) and a dummy pair tile.
            // For kokushi: pair = the orphan we have 2 of (or winning tile for 13-way).
            let pair_tile = if all_13_present {
                winning_tile // any orphan can be the "pair" conceptually
            } else {
                // The pair is the orphan we already had 2 of, or winning_tile if it's new.
                kokushi_tiles()
                    .find(|&t| h.closed[t.index() as usize] >= 2)
                    .unwrap_or(winning_tile)
            };
            results.push(Decomposition {
                pair: pair_tile,
                sets: Vec::new(),
                winning_tile,
                wait,
            });
        }
    }

    results
}

// ── internals ─────────────────────────────────────────────────────────────────

fn meld_to_set(meld: &Meld) -> SetShape {
    match meld.kind {
        MeldKind::Chi { low } => SetShape::Sequence { low },
        MeldKind::Pon => {
            let kind = meld.tiles[0].kind;
            SetShape::Triplet { kind, concealed: false }
        }
        MeldKind::OpenKan => {
            let kind = meld.tiles[0].kind;
            SetShape::Kan { kind, concealed: false, added: false }
        }
        MeldKind::ClosedKan => {
            let kind = meld.tiles[0].kind;
            SetShape::Kan { kind, concealed: true, added: false }
        }
        MeldKind::AddedKan => {
            let kind = meld.tiles[0].kind;
            SetShape::Kan { kind, concealed: false, added: true }
        }
    }
}

/// Recursively cover `counts` with exactly `needed` sets, accumulating into `sets`.
/// When done (needed == 0 and counts all zero), classify the wait and push a Decomposition.
fn collect_sets(
    counts: &mut [u8; NUM_TILE_KINDS],
    needed: usize,
    sets: &mut Vec<SetShape>,
    meld_sets: &[SetShape],
    pair: TileKind,
    winning_tile: TileKind,
    results: &mut Vec<Decomposition>,
) {
    // Find first non-zero position
    let pos = match counts.iter().position(|&c| c > 0) {
        Some(p) => p,
        None => {
            // All tiles consumed.
            if needed == 0 {
                // Valid decomposition — classify the wait.
                if let Some(wait) = classify_wait(sets, meld_sets, pair, winning_tile) {
                    results.push(Decomposition {
                        pair,
                        sets: sets.clone(),
                        winning_tile,
                        wait,
                    });
                }
            }
            return;
        }
    };

    if needed == 0 {
        // Tiles remaining but no set slots — invalid path.
        return;
    }

    let tile = TileKind::from_index(pos as u8);

    // Branch 1: triplet
    if counts[pos] >= 3 {
        counts[pos] -= 3;
        sets.push(SetShape::Triplet { kind: tile, concealed: true });
        collect_sets(counts, needed - 1, sets, meld_sets, pair, winning_tile, results);
        sets.pop();
        counts[pos] += 3;
    }

    // Branch 2: sequence (only for suited tiles, pos+1 and pos+2 must be same suit)
    if tile.is_suited() {
        let pos1 = pos + 1;
        let pos2 = pos + 2;
        // Check they exist and are in the same suit (no cross-suit)
        let same_suit = pos2 < NUM_TILE_KINDS
            && TileKind::from_index(pos1 as u8).suit() == tile.suit()
            && TileKind::from_index(pos2 as u8).suit() == tile.suit();
        if same_suit && counts[pos1] >= 1 && counts[pos2] >= 1 {
            counts[pos] -= 1;
            counts[pos1] -= 1;
            counts[pos2] -= 1;
            sets.push(SetShape::Sequence { low: tile });
            collect_sets(counts, needed - 1, sets, meld_sets, pair, winning_tile, results);
            sets.pop();
            counts[pos] += 1;
            counts[pos1] += 1;
            counts[pos2] += 1;
        }
    }

    // No valid set starts at `pos` — this path is invalid (tile can't be consumed).
    // (We don't skip tiles; every tile must be in exactly one set or the pair.)
}

/// Classify the wait shape for a completed standard decomposition.
/// `sets` includes both meld-derived and closed sets.
/// Returns None if the wait cannot be classified (shouldn't happen for valid hands).
fn classify_wait(
    sets: &[SetShape],
    meld_sets: &[SetShape],
    pair: TileKind,
    winning_tile: TileKind,
) -> Option<WaitShape> {
    // Tanki: winning tile is the pair tile.
    if winning_tile == pair {
        return Some(WaitShape::Tanki);
    }

    // For sequence/triplet waits we look at each closed set and check if
    // the winning tile is the "completing" tile of that set.
    // A set "uses" the winning tile if removing the winning tile leaves a partial.
    //
    // We check each set that contains winning_tile:
    //   Triplet { kind } where kind == winning_tile → Shanpon (the pair is also waiting)
    //   Sequence { low } containing winning_tile:
    //     low == winning_tile → could be Penchan (if low+2 is 9) or Ryanmen
    //     low+1 == winning_tile → Kanchan
    //     low+2 == winning_tile → could be Penchan (if low+2 == 9, i.e. low==7) or Ryanmen

    // Determine which closed sets contain the winning tile.
    let meld_count = meld_sets.len();
    let closed_sets = &sets[meld_count..]; // sets built from closed tiles

    for set in closed_sets {
        match *set {
            SetShape::Triplet { kind, .. } | SetShape::Kan { kind, .. } => {
                if kind == winning_tile {
                    // Shanpon: the pair is waiting too (both complete triplets/pairs)
                    return Some(WaitShape::Shanpon);
                }
            }
            SetShape::Sequence { low } => {
                let low_num = low.number();
                let win_num = winning_tile.number();
                if low.suit() != winning_tile.suit() {
                    continue;
                }
                if win_num == low_num {
                    // Winning tile is the low end: low, low+1, low+2
                    // Penchan if low+2 == 9 (edge wait, i.e., 7-8-9 waiting for 7 from 8-9)
                    // Wait: 1-2 waiting 3 → Penchan; 8-9 waiting 7 → Penchan
                    // Here winning is low (left side): was 2-3 waiting for 1 — Penchan if low==1
                    if low_num == 1 {
                        return Some(WaitShape::Penchan);
                    } else {
                        return Some(WaitShape::Ryanmen);
                    }
                } else if win_num == low_num + 1 {
                    // Middle tile → Kanchan
                    return Some(WaitShape::Kanchan);
                } else if win_num == low_num + 2 {
                    // Right side of sequence: low, low+1, winning
                    // Penchan if low == 7 (7-8-9 side, waiting on 9)
                    if low_num == 7 {
                        return Some(WaitShape::Penchan);
                    } else {
                        return Some(WaitShape::Ryanmen);
                    }
                }
            }
        }
    }

    // Shanpon: winning tile completes a triplet that was a "pair" — but we matched pairs
    // as pair tile. If we reach here and winning != pair, it might be Shanpon where pair
    // tile was chosen as the actual pair and winning formed the triplet (already handled above).
    None
}

// ── tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile::Suit;

    fn hand_from_indices(spec: &[(usize, u8)]) -> Hand {
        let mut h = Hand::new();
        for &(idx, count) in spec {
            h.closed[idx] = count;
        }
        h
    }

    /// Chuuren poutou: 1112345678999m (13-tile tenpai hand) waiting on 9m (or any man tile).
    /// is_winning: pass 12-tile hand + 9m as winning tile (adds to form 13-tile complete).
    /// Actually chuuren tenpai = 13 tiles, winning tile is 14th.
    /// Hand: 1m×3,2m,3m,4m,5m,6m,7m,8m,9m×3 (13 tiles), waits on any man tile.
    /// For the decompose test, winning on 9m (the pair): 14 tiles total.
    #[test]
    fn is_winning_chuuren() {
        // 13-tile chuuren tenpai: 1m×3, 2m-8m×1, 9m×3
        let h = hand_from_indices(&[(0,3),(1,1),(2,1),(3,1),(4,1),(5,1),(6,1),(7,1),(8,3)]);
        // Winning on 9m (tanki for extra 9m pair)
        let man9 = TileKind::from_suit_number(Suit::Man, 9);
        assert!(is_winning(&h, man9), "chuuren + 9m should be winning");
    }

    /// Chuuren decomposition: 13-tile hand + 9m
    #[test]
    fn decompose_chuuren() {
        let h = hand_from_indices(&[(0,3),(1,1),(2,1),(3,1),(4,1),(5,1),(6,1),(7,1),(8,3)]);
        let man9 = TileKind::from_suit_number(Suit::Man, 9);
        let ds = decompose(&h, man9);
        assert!(!ds.is_empty(), "chuuren should decompose");
    }

    /// Chiitoitsu decomposition
    #[test]
    fn decompose_chiitoitsu() {
        // 7 pairs: 1m×2, 4m×2, 7m×2, 2p×2, 5p×2, 3s×2, 6s×2 = 14 tiles
        let mut h = Hand::new();
        h.closed[0] = 2;  // 1m
        h.closed[3] = 2;  // 4m
        h.closed[6] = 2;  // 7m
        h.closed[10] = 2; // 2p
        h.closed[13] = 2; // 5p
        h.closed[20] = 2; // 3s
        // last pair: 6s×1 in hand, winning tile is 6s
        h.closed[23] = 1; // 6s (1 in hand)
        let six_sou = TileKind::from_index(23);
        let ds = decompose(&h, six_sou);
        let chiitoi = ds.iter().find(|d| d.wait == WaitShape::Chiitoitsu);
        assert!(chiitoi.is_some(), "should have a chiitoitsu decomposition");
    }

    /// Kokushi decomposition
    #[test]
    fn decompose_kokushi() {
        // 13-tile kokushi tenpai: all 13 orphans×1.
        // Winning tile = 1m (gives pair of 1m).
        let mut h = Hand::new();
        for t in kokushi_tiles() {
            h.closed[t.index() as usize] = 1;
        }
        // Hand has 13 tiles (all orphans×1). Winning on 1m adds a 14th tile (1m×2).
        let man1 = TileKind::from_suit_number(Suit::Man, 1);
        let ds = decompose(&h, man1);
        let kok = ds.iter().find(|d| d.wait == WaitShape::Kokushi || d.wait == WaitShape::KokushiThirteen);
        assert!(kok.is_some(), "should have kokushi decomposition");
    }

    /// Multi-decomposition: 2233445566778s (13 tiles, multiple readings exist when completed)
    /// Winning on 8s: can be decomposed as 234s+234s+567s+pair or similar.
    #[test]
    fn multi_decomp_ambiguous() {
        // 2s×2,3s×2,4s×2,5s×2,6s×2,7s×2,8s×1 = 13 tiles
        // idx: 2s=19,3s=20,4s=21,5s=22,6s=23,7s=24,8s=25
        let h = hand_from_indices(&[(19,2),(20,2),(21,2),(22,2),(23,2),(24,2),(25,1)]);
        let eight_sou = TileKind::from_index(25);
        let ds = decompose(&h, eight_sou);
        assert!(ds.len() >= 2, "2233445566778s + 8s should have multiple decompositions, got {}", ds.len());
    }

    /// Shanpon wait
    #[test]
    fn shanpon_wait() {
        // Hand: 123m + 456m + 789m + 11p + 22p (13 tiles, shanpon on 1p or 2p)
        // idx: 1m=0,2m=1,3m=2, 4m=3,5m=4,6m=5, 7m=6,8m=7,9m=8, 1p=9, 2p=10
        let h = hand_from_indices(&[(0,1),(1,1),(2,1),(3,1),(4,1),(5,1),(6,1),(7,1),(8,1),(9,2),(10,2)]);
        let two_pin = TileKind::from_suit_number(Suit::Pin, 2);
        assert!(is_winning(&h, two_pin));
        let ds = decompose(&h, two_pin);
        let shanpon = ds.iter().find(|d| d.wait == WaitShape::Shanpon);
        assert!(shanpon.is_some(), "should detect shanpon wait, decomps: {:?}", ds);
    }

    /// Tanki wait
    #[test]
    fn tanki_wait() {
        // 123m + 456m + 789m + 123p + 5s (13 tiles), winning on 5s (tanki)
        // idx: 1m=0..3m=2, 4m=3..6m=5, 7m=6..9m=8, 1p=9..3p=11, 5s=22
        let h = hand_from_indices(&[(0,1),(1,1),(2,1),(3,1),(4,1),(5,1),(6,1),(7,1),(8,1),(9,1),(10,1),(11,1),(22,1)]);
        let five_sou = TileKind::from_suit_number(Suit::Sou, 5);
        assert!(is_winning(&h, five_sou));
        let ds = decompose(&h, five_sou);
        let tanki = ds.iter().find(|d| d.wait == WaitShape::Tanki);
        assert!(tanki.is_some(), "should detect tanki wait");
    }

    /// Kanchan wait
    #[test]
    fn kanchan_wait() {
        // 123m + 456m + 789m + 11p (pair) + 46s (kanchan) = 13 tiles, winning on 5s
        // idx: 1p=9, 4s=21, 6s=23
        let h = hand_from_indices(&[(0,1),(1,1),(2,1),(3,1),(4,1),(5,1),(6,1),(7,1),(8,1),(9,2),(21,1),(23,1)]);
        let five_sou = TileKind::from_suit_number(Suit::Sou, 5);
        assert!(is_winning(&h, five_sou), "kanchan hand + 5s should be winning");
        let ds = decompose(&h, five_sou);
        let kan = ds.iter().find(|d| d.wait == WaitShape::Kanchan);
        assert!(kan.is_some(), "should detect kanchan wait");
    }
}
