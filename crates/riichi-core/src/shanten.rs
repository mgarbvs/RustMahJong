//! Shanten number, ukeire (acceptance) calculation.
//!
//! Shanten = distance from tenpai.  -1 means the hand is already complete.
//!
//! Three forms are computed and the minimum is returned:
//!   • Standard  (4 sets + 1 pair)
//!   • Chiitoitsu (7 pairs)        – only when no open melds
//!   • Kokushi    (13 orphans)     – only when no open melds

use crate::hand::Hand;
use crate::tile::{TileKind, NUM_TILE_KINDS};

/// Distance from tenpai. -1 = winning, 0 = tenpai, >0 = shanten.
pub type Shanten = i8;

// ── public API ────────────────────────────────────────────────────────────────

pub fn shanten(hand: &Hand) -> Shanten {
    let s = shanten_standard(hand);
    if hand.melds.is_empty() {
        s.min(shanten_chiitoitsu(hand)).min(shanten_kokushi(hand))
    } else {
        s
    }
}

/// Standard-form shanten (4 sets + 1 pair).
///
/// Uses the classical algorithm:
///   shanten = 8 - 2*(completed_sets) - max(partials, 1 if has_pair + pair_and_partial_count)
/// capped at total slots used <= 5 (4 set slots + 1 pair slot).
pub fn shanten_standard(hand: &Hand) -> Shanten {
    let open_melds = hand.melds.len();
    // sets_needed from closed tiles = 4 - open_melds
    let sets_needed = 4usize.saturating_sub(open_melds);

    // Run the combinatorial search on closed tiles.
    // Returns the best (sets, partial, has_pair) achievable from closed tiles alone,
    // subject to the budget of sets_needed set slots + 1 pair slot.
    let (sets, partial, has_pair) = best_standard_closed(&hand.closed, sets_needed);

    // Classical formula: shanten = 8 - 2*total_sets - partial_count - pair_bonus
    // where total_sets = open_melds + sets from closed, and partial_count and pair_bonus
    // are capped so that (sets + partial + pair_slot) <= 5.
    let total_sets = (open_melds + sets) as i8;
    let partial = partial as i8;
    let pair_bonus: i8 = if has_pair { 1 } else { 0 };

    let sh = 8i8 - 2 * total_sets - partial - pair_bonus;
    sh.max(-1)
}

/// Chiitoitsu shanten (7 unique pairs). Not valid with open melds.
pub fn shanten_chiitoitsu(hand: &Hand) -> Shanten {
    let counts = &hand.closed;
    let pairs = counts.iter().filter(|&&c| c >= 2).count() as i8;
    let unique = counts.iter().filter(|&&c| c >= 1).count() as i8;
    // Need 7 pairs. Each pair we have reduces shanten by 1 from the worst of 6.
    // But we also need 7 distinct kinds; if unique < 7 we're limited.
    // Formula: 6 - pairs + max(0, 7 - unique)
    let sh = 6i8 - pairs + (7i8 - unique).max(0);
    sh.max(-1)
}

/// Kokushi musou shanten. Not valid with open melds.
pub fn shanten_kokushi(hand: &Hand) -> Shanten {
    let counts = &hand.closed;
    let unique_toh = kokushi_tiles()
        .filter(|t| counts[t.index() as usize] >= 1)
        .count() as i8;
    let has_pair = kokushi_tiles().any(|t| counts[t.index() as usize] >= 2);
    let pair_bonus: i8 = if has_pair { 1 } else { 0 };
    // Need 13 distinct terminals/honors + a pair of one of them.
    let sh = 13i8 - unique_toh - pair_bonus;
    sh.max(-1)
}

/// Iterator over the 13 kokushi tile kinds.
pub fn kokushi_tiles() -> impl Iterator<Item = TileKind> {
    (0..NUM_TILE_KINDS as u8)
        .map(TileKind::from_index)
        .filter(|t| t.is_terminal_or_honor())
}

// ── ukeire ────────────────────────────────────────────────────────────────────

/// Returns every tile kind that, if added to the hand, reduces shanten by 1.
/// The hand should be a 13-tile hand (pre-draw).
pub fn ukeire(hand: &Hand) -> Vec<TileKind> {
    let current = shanten(hand);
    let mut result = Vec::new();
    let mut h = hand.clone();
    for idx in 0..NUM_TILE_KINDS {
        // Can only draw if <4 copies already in hand
        if h.closed[idx] >= 4 {
            continue;
        }
        h.closed[idx] += 1;
        if shanten(&h) < current {
            result.push(TileKind::from_index(idx as u8));
        }
        h.closed[idx] -= 1;
    }
    result
}

// ── standard shanten core ─────────────────────────────────────────────────────

/// Returns the best (sets, partials, has_pair) extractable from the closed tile counts,
/// given that we need at most `sets_needed` sets (the rest come from open melds).
///
/// Strategy: process each suit and honors independently using backtracking,
/// then combine. For each suit we find all Pareto-optimal (sets, partials, has_pair)
/// outcomes, then merge across suits by summing sets/partials and OR-ing has_pair,
/// subject to the budget constraint.
fn best_standard_closed(counts: &[u8; NUM_TILE_KINDS], sets_needed: usize) -> (usize, usize, bool) {
    // Per-suit backtracking returns a list of (sets, partial, used_pair) outcomes.
    // We keep only Pareto-optimal ones (no other entry dominates on all three axes).

    // Process man, pin, sou
    let mut suit_outcomes: Vec<Vec<(usize, usize, bool)>> = Vec::new();
    for suit_base in [0usize, 9, 18] {
        let mut buf = [0u8; 9];
        buf.copy_from_slice(&counts[suit_base..suit_base + 9]);
        let mut outcomes: Vec<(usize, usize, bool)> = Vec::new();
        suit_backtrack(&mut buf, 0, 0, 0, false, &mut outcomes);
        prune_dominated(&mut outcomes);
        suit_outcomes.push(outcomes);
    }

    // Honor tiles (27..34): only triplets or pairs
    let mut honor_outcomes: Vec<(usize, usize, bool)> = vec![(0, 0, false)];
    for i in 27..NUM_TILE_KINDS {
        let c = counts[i];
        let mut next: Vec<(usize, usize, bool)> = Vec::new();
        for &(s, p, hp) in &honor_outcomes {
            if c >= 3 {
                next.push((s + 1, p, hp));
            }
            if c == 2 {
                if !hp {
                    next.push((s, p, true));
                } else {
                    next.push((s, p + 1, hp));
                }
            }
            // c == 1 or c == 0: no contribution
            next.push((s, p, hp));
        }
        prune_dominated(&mut next);
        honor_outcomes = next;
    }
    suit_outcomes.push(honor_outcomes);

    // Now combine all four outcome lists (3 suits + honors) by Cartesian product,
    // picking the combination that maximises the shanten formula value subject to budget.
    // Budget: total sets <= sets_needed, total (sets + partials + pair_slot) <= sets_needed + 1
    let combined = suit_outcomes
        .into_iter()
        .reduce(|acc, next| combine_outcome_lists(&acc, &next))
        .unwrap_or_default();

    // From all valid combinations, find the one with best shanten score.
    // Score = 2*sets + partials + pair_bonus, higher = better (lower shanten).
    let mut best_score = 0i32;
    let mut best = (0usize, 0usize, false);
    for (s, p, hp) in combined {
        // Cap sets to budget
        let s = s.min(sets_needed);
        // Remaining partial slots (pair takes 1 slot from "partials budget")
        let partial_budget = sets_needed.saturating_sub(s);
        let p = p.min(partial_budget);
        let pair_bonus: i32 = if hp { 1 } else { 0 };
        let score = 2 * s as i32 + p as i32 + pair_bonus;
        if score > best_score {
            best_score = score;
            best = (s, p, hp);
        }
    }
    if best_score == 0 {
        best = (0, 0, false);
    }
    best
}

/// Combine two lists of suit outcomes, summing sets/partials.
fn combine_outcome_lists(
    a: &[(usize, usize, bool)],
    b: &[(usize, usize, bool)],
) -> Vec<(usize, usize, bool)> {
    let mut result = Vec::with_capacity(a.len() * b.len());
    for &(sa, pa, ha) in a {
        for &(sb, pb, hb) in b {
            let s = sa + sb;
            let p = pa + pb;
            let h = ha || hb;
            // If both have a pair, demote the extra pair to a partial
            let (p_adj, h_adj) = if ha && hb { (p + 1, false) } else { (p, h) };
            result.push((s, p_adj, h_adj));
        }
    }
    prune_dominated(&mut result);
    result
}

/// Remove dominated outcomes: an outcome A dominates B if A.sets >= B.sets,
/// A.partials >= B.partials, and A.has_pair >= B.has_pair (at least as good on all axes).
fn prune_dominated(outcomes: &mut Vec<(usize, usize, bool)>) {
    // Sort by descending set count, then descending partial, then pair
    outcomes.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(b.1.cmp(&a.1))
            .then(b.2.cmp(&a.2))
    });
    outcomes.dedup();

    let mut i = 0;
    while i < outcomes.len() {
        let mut dominated = false;
        for j in 0..outcomes.len() {
            if i == j { continue; }
            let (sa, pa, ha) = outcomes[i];
            let (sb, pb, hb) = outcomes[j];
            // j dominates i if it's >= on all axes and strictly > on at least one
            if sb >= sa && pb >= pa && (hb as u8) >= (ha as u8) {
                if sb > sa || pb > pa || (hb && !ha) {
                    dominated = true;
                    break;
                }
            }
        }
        if dominated {
            outcomes.remove(i);
        } else {
            i += 1;
        }
    }
}

/// Backtracking search over one suit's 9 tiles.
/// Enumerates all valid (greedy-optimal) ways to extract sets, partials, and a pair.
/// Accumulates results into `outcomes`.
fn suit_backtrack(
    counts: &mut [u8; 9],
    pos: usize,
    sets: usize,
    partial: usize,
    has_pair: bool,
    outcomes: &mut Vec<(usize, usize, bool)>,
) {
    // Skip empty positions
    let mut pos = pos;
    while pos < 9 && counts[pos] == 0 {
        pos += 1;
    }

    if pos == 9 {
        outcomes.push((sets, partial, has_pair));
        return;
    }

    // Branch: complete triplet
    if counts[pos] >= 3 {
        counts[pos] -= 3;
        suit_backtrack(counts, pos, sets + 1, partial, has_pair, outcomes);
        counts[pos] += 3;
    }

    // Branch: complete sequence (pos, pos+1, pos+2)
    if pos + 2 < 9 && counts[pos] >= 1 && counts[pos + 1] >= 1 && counts[pos + 2] >= 1 {
        counts[pos] -= 1;
        counts[pos + 1] -= 1;
        counts[pos + 2] -= 1;
        suit_backtrack(counts, pos, sets + 1, partial, has_pair, outcomes);
        counts[pos] += 1;
        counts[pos + 1] += 1;
        counts[pos + 2] += 1;
    }

    // Branch: use as pair
    if counts[pos] >= 2 {
        counts[pos] -= 2;
        if !has_pair {
            suit_backtrack(counts, pos, sets, partial, true, outcomes);
        } else {
            // Extra pair: counts as a partial (it needs one more to become a triplet)
            suit_backtrack(counts, pos, sets, partial + 1, has_pair, outcomes);
        }
        counts[pos] += 2;
    }

    // Branch: kanchan partial (pos, pos+2)
    if pos + 2 < 9 && counts[pos] >= 1 && counts[pos + 2] >= 1 {
        counts[pos] -= 1;
        counts[pos + 2] -= 1;
        suit_backtrack(counts, pos, sets, partial + 1, has_pair, outcomes);
        counts[pos] += 1;
        counts[pos + 2] += 1;
    }

    // Branch: consecutive partial (pos, pos+1)
    if pos + 1 < 9 && counts[pos] >= 1 && counts[pos + 1] >= 1 {
        counts[pos] -= 1;
        counts[pos + 1] -= 1;
        suit_backtrack(counts, pos, sets, partial + 1, has_pair, outcomes);
        counts[pos] += 1;
        counts[pos + 1] += 1;
    }

    // Branch: discard/skip this tile (isolated)
    counts[pos] -= 1;
    suit_backtrack(counts, pos, sets, partial, has_pair, outcomes);
    counts[pos] += 1;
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

    /// 1112345678999m (13 tiles) is tenpai (shanten = 0).
    #[test]
    fn tenpai_1112345678999m() {
        // Counts: 1m×3, 2m×1, 3m×1, 4m×1, 5m×1, 6m×1, 7m×1, 9m×3
        let h = hand_from_indices(&[(0,3),(1,1),(2,1),(3,1),(4,1),(5,1),(6,1),(8,3)]);
        assert_eq!(shanten(&h), 0, "1112345678999m should be tenpai");
    }

    /// 1112345678999m (13 tiles) + 8m (14th tile) is complete.
    #[test]
    fn winning_1112345678999m_plus_8m() {
        // 1m×3, 2m×1, 3m×1, 4m×1, 5m×1, 6m×1, 7m×1, 8m×2, 9m×3 = 14 tiles
        // Decomposition: 111m + 234m + 567m + 999m (4 sets) + 88m (pair)
        let h = hand_from_indices(&[(0,3),(1,1),(2,1),(3,1),(4,1),(5,1),(6,1),(7,2),(8,3)]);
        assert_eq!(shanten(&h), -1, "complete hand should be -1");
    }

    /// Chiitoitsu tenpai: 6 pairs + 1 singleton.
    #[test]
    fn chiitoitsu_tenpai() {
        let mut h = Hand::new();
        h.closed[0] = 2;  // 1m
        h.closed[3] = 2;  // 4m
        h.closed[6] = 1;  // 7m (singleton)
        h.closed[10] = 2; // 2p
        h.closed[13] = 2; // 5p
        h.closed[20] = 2; // 3s
        h.closed[23] = 2; // 6s
        assert_eq!(shanten_chiitoitsu(&h), 0, "6 pairs + 1 unique = chiitoi tenpai");
    }

    /// Full chiitoitsu (7 pairs) = -1.
    #[test]
    fn chiitoitsu_complete() {
        let mut h = Hand::new();
        h.closed[0] = 2;
        h.closed[3] = 2;
        h.closed[6] = 2;
        h.closed[10] = 2;
        h.closed[13] = 2;
        h.closed[20] = 2;
        h.closed[23] = 2;
        assert_eq!(shanten_chiitoitsu(&h), -1, "7 pairs = chiitoi complete");
    }

    /// Kokushi tenpai: all 13 terminals/honors, no pair.
    #[test]
    fn kokushi_tenpai() {
        let mut h = Hand::new();
        for t in kokushi_tiles() {
            h.closed[t.index() as usize] = 1;
        }
        assert_eq!(shanten_kokushi(&h), 0, "all 13 orphans, no pair = kokushi tenpai");
    }

    /// Kokushi complete: 13 orphans + a pair of one.
    #[test]
    fn kokushi_complete() {
        let mut h = Hand::new();
        for t in kokushi_tiles() {
            h.closed[t.index() as usize] = 1;
        }
        h.closed[0] += 1; // extra 1m
        assert_eq!(shanten_kokushi(&h), -1, "13 orphans + pair = kokushi complete");
    }

    /// ukeire for chuuren tenpai (1112345678999m) should include all 9 man tiles.
    #[test]
    fn ukeire_chuuren() {
        // 13-tile chuuren tenpai: 1m×3, 2m-8m×1 each, 9m×3
        let h = hand_from_indices(&[(0,3),(1,1),(2,1),(3,1),(4,1),(5,1),(6,1),(7,1),(8,3)]);
        let uke = ukeire(&h);
        assert!(!uke.is_empty(), "tenpai hand must have ukeire tiles");
        // Should accept at minimum 9m (pair/tanki for 9m)
        let man9 = TileKind::from_suit_number(Suit::Man, 9);
        assert!(uke.contains(&man9), "chuuren should accept 9m");
    }

    /// A simple tenpai hand: 123m 456m 789m 12p, waiting on 3p (ryanmen or penchan).
    #[test]
    fn simple_tenpai_sequence() {
        // 1m×1,2m×1,3m×1, 4m×1,5m×1,6m×1, 7m×1,8m×1,9m×1, 1p×1,2p×1 = 11 tiles... need 13
        // Let's do: 123m 456m 789p 12s + pair 33p = 13 tiles
        // 1m=0,2m=1,3m=2, 4m=3,5m=4,6m=5, 7p=15,8p=16,9p=17, 1s=18,2s=19, 3p=11(×2)
        let h = hand_from_indices(&[
            (0,1),(1,1),(2,1),   // 123m
            (3,1),(4,1),(5,1),   // 456m
            (15,1),(16,1),(17,1),// 789p
            (18,1),(19,1),       // 12s (waiting for 3s=20)
            (11,2),              // 33p (pair)
        ]);
        assert_eq!(shanten(&h), 0, "should be tenpai");
        let uke = ukeire(&h);
        let three_sou = TileKind::from_index(20);
        assert!(uke.contains(&three_sou), "should accept 3s");
    }
}
