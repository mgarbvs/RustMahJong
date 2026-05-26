//! Pure evaluation functions for the heuristic agent.

use riichi_core::{
    hand::Hand,
    shanten::{shanten, ukeire},
    state::RiverTile,
    tile::{TileKind, Wind, NUM_TILE_KINDS},
};

// ── Ukeire score ──────────────────────────────────────────────────────────────

/// Estimate the acceptance-tile weighted score for a hand.
///
/// We count distinct accepting tile kinds from `ukeire`, then weight each by
/// how many copies are likely still available (4 minus any known visible count).
/// `visible` maps TileKind index to visible count (discards + open melds seen).
pub fn ukeire_score(hand: &Hand, visible: &[u8; NUM_TILE_KINDS]) -> u32 {
    let accepts = ukeire(hand);
    let mut total = 0u32;
    for t in &accepts {
        let idx = t.index() as usize;
        let held = hand.closed[idx];
        let seen = visible[idx];
        // Available copies = 4 - held in hand - seen elsewhere.
        let avail = 4u32.saturating_sub(held as u32 + seen as u32);
        total += avail.max(1); // at least 1 so we count the tile kind
    }
    total
}

// ── Yaku potential ────────────────────────────────────────────────────────────

/// Rough score for how many yaku this hand can realistically achieve.
/// Higher = more yaku candidates.
pub fn yaku_potential(hand: &Hand, seat: Wind, round: Wind) -> u32 {
    let mut score = 0u32;

    // Tanyao: all tiles are simples (2-8).
    let all_simple = (0..NUM_TILE_KINDS as u8)
        .map(TileKind::from_index)
        .filter(|t| hand.closed[t.index() as usize] > 0)
        .all(|t| t.is_simple());
    let has_any_terminal_honor_open = hand
        .melds
        .iter()
        .flat_map(|m| m.tiles.iter())
        .any(|t| t.kind.is_terminal_or_honor());
    if all_simple && !has_any_terminal_honor_open {
        score += 3;
    }

    // Yakuhai: honor triplet candidate.
    let yakuhai_kinds = [
        TileKind::HAKU,
        TileKind::HATSU,
        TileKind::CHUN,
        seat.to_tile(),
        round.to_tile(),
    ];
    for &k in &yakuhai_kinds {
        let count = hand.closed[k.index() as usize]
            + hand
                .melds
                .iter()
                .filter(|m| m.is_triplet_like() && m.tiles.first().map(|t| t.kind) == Some(k))
                .count() as u8
                * 3;
        if count >= 3 {
            score += 4; // already have triplet
        } else if count >= 2 {
            score += 2; // pair, can pon
        } else if count == 1 {
            score += 1; // weak candidate
        }
    }

    // Honitsu / chinitsu: majority single suit.
    let suit_counts = suit_distribution(hand);
    let (max_suit_count, max_suit_idx) = suit_counts
        .iter()
        .enumerate()
        .max_by_key(|(_, &c)| c)
        .map(|(i, &c)| (c, i))
        .unwrap_or((0, 0));
    let honor_count = hand
        .closed
        .iter()
        .enumerate()
        .filter(|(i, _)| TileKind::from_index(*i as u8).is_honor())
        .map(|(_, &c)| c as u32)
        .sum::<u32>();
    let total_closed: u32 = hand.closed.iter().map(|&c| c as u32).sum();
    if total_closed > 0 {
        let suit_frac = (max_suit_count + honor_count) as f32 / total_closed as f32;
        if suit_frac >= 0.9 && max_suit_idx < 3 {
            score += 5; // strong chinitsu candidate
        } else if suit_frac >= 0.7 && max_suit_idx < 3 {
            score += 2; // honitsu candidate
        }
    }

    // Pinfu candidate: no triplets in closed, at least one pair candidate.
    let has_triplet_in_closed = (0..NUM_TILE_KINDS as u8)
        .any(|i| hand.closed[i as usize] >= 3);
    let has_open_triplet = hand.melds.iter().any(|m| m.is_triplet_like());
    if !has_triplet_in_closed && !has_open_triplet {
        score += 1;
    }

    score
}

/// Count tiles per suit (man=0, pin=1, sou=2).
fn suit_distribution(hand: &Hand) -> [u32; 3] {
    let mut counts = [0u32; 3];
    for i in 0..27usize {
        counts[i / 9] += hand.closed[i] as u32;
    }
    // Also count tiles in melds.
    for meld in &hand.melds {
        for tile in &meld.tiles {
            let idx = tile.kind.index() as usize;
            if idx < 27 {
                counts[idx / 9] += 1;
            }
        }
    }
    counts
}

// ── Discard efficiency ────────────────────────────────────────────────────────

/// Score for discarding `tile` from `hand`.
/// Higher = better (the resulting hand after discarding is closer to winning with good ukeire).
pub fn discard_efficiency_score(
    hand: &Hand,
    tile: TileKind,
    seat: Wind,
    round: Wind,
    visible: &[u8; NUM_TILE_KINDS],
) -> i32 {
    if hand.closed[tile.index() as usize] == 0 {
        return i32::MIN;
    }

    // Simulate removing the tile.
    let mut h = hand.clone();
    h.closed[tile.index() as usize] -= 1;
    h.last_drawn = None;

    let sh = shanten(&h);
    let uke = ukeire_score(&h, visible) as i32;
    let yaku = yaku_potential(&h, seat, round) as i32;

    // Base score: negative shanten is primary, then weighted ukeire + yaku.
    let mut score = -sh as i32 * 1000 + uke * 10 + yaku * 5;

    // Penalize discarding yakuhai tiles we have >= 2 of.
    let yakuhai_kinds = [
        TileKind::HAKU,
        TileKind::HATSU,
        TileKind::CHUN,
        seat.to_tile(),
        round.to_tile(),
    ];
    if yakuhai_kinds.contains(&tile) {
        // Count before removal (original hand).
        let original_count = hand.closed[tile.index() as usize];
        if original_count >= 2 {
            score -= 100 * original_count as i32;
        }
    }

    // Penalize discarding dora tiles (rough: tiles with index matching common dora positions).
    // We can't know actual dora here without indicators, so we skip this penalty.

    score
}

/// Pick the best tile to discard from `candidates` for efficiency.
pub fn best_efficiency_discard(
    hand: &Hand,
    candidates: &[TileKind],
    seat: Wind,
    round: Wind,
    visible: &[u8; NUM_TILE_KINDS],
) -> Option<TileKind> {
    candidates.iter().max_by_key(|&&tile| {
        discard_efficiency_score(hand, tile, seat, round, visible)
    }).copied()
}

// ── Tile danger ───────────────────────────────────────────────────────────────

/// Danger score for playing `tile` against a single opponent's river.
/// Returns 0 (safe/genbutsu) to ~100 (very dangerous).
pub fn tile_danger_vs_opponent(
    tile: TileKind,
    opponent_river: &[RiverTile],
    opponent_in_riichi: bool,
    riichi_tile_index: Option<usize>,
    dora_indicators: &[TileKind],
) -> u32 {
    // Genbutsu: tile appears in opponent's river (only valid before they made a call — but
    // we use the simple version: any appearance in river = genbutsu against this player).
    let in_river = opponent_river.iter().any(|rt| rt.tile.kind == tile);
    if in_river {
        return 0;
    }

    if !opponent_in_riichi {
        // Not in riichi — use a rough danger estimate.
        let danger = base_danger(tile, dora_indicators);
        return danger;
    }

    // Opponent is in riichi. Start with a baseline.
    let mut danger = base_danger(tile, dora_indicators);

    // Suji: if the riichi discard tile is known, tiles that are suji of it are safer.
    if let Some(riichi_idx) = riichi_tile_index {
        if let Some(riichi_rt) = opponent_river.get(riichi_idx) {
            let riichi_kind = riichi_rt.tile.kind;
            if is_suji(tile, riichi_kind) {
                danger = danger.saturating_sub(20);
            }
        }
    }

    // Kabe: if we can see 4 of a neighboring tile, the sequence is blocked.
    // Count visible copies of neighbors.
    let left_blocked = tile.index() > 0 && {
        let left = TileKind::from_index(tile.index() - 1);
        same_suit_adjacent(tile, left)
            && opponent_river.iter().filter(|rt| rt.tile.kind == left).count() >= 4
    };
    let right_blocked = tile.index() < 33 && {
        let right = TileKind::from_index(tile.index() + 1);
        same_suit_adjacent(tile, right)
            && opponent_river.iter().filter(|rt| rt.tile.kind == right).count() >= 4
    };
    if left_blocked || right_blocked {
        danger = danger.saturating_sub(15);
    }

    danger.min(100)
}

fn same_suit_adjacent(a: TileKind, b: TileKind) -> bool {
    !a.is_honor() && !b.is_honor() && a.suit() == b.suit()
}

/// Suji: tile `t` is suji of `riichi_tile` if they are 3 apart in the same suit.
fn is_suji(t: TileKind, riichi_tile: TileKind) -> bool {
    if t.is_honor() || riichi_tile.is_honor() {
        return false;
    }
    if t.suit() != riichi_tile.suit() {
        return false;
    }
    let diff = (t.number() as i8 - riichi_tile.number() as i8).abs();
    diff == 3
}

/// Base danger for a tile type (regardless of opponent state).
fn base_danger(tile: TileKind, dora_indicators: &[TileKind]) -> u32 {
    if tile.is_honor() {
        // Honors are relatively safe against sequence waits; danger from yakuhai.
        return 25;
    }
    let n = tile.number();
    // Middle tiles (4-6) are most dangerous for sequence completions.
    let positional = match n {
        4 | 5 | 6 => 50,
        3 | 7 => 40,
        2 | 8 => 30,
        _ => 20, // 1 or 9
    };

    // Dora tiles are more dangerous (people collect them).
    let is_dora = dora_indicators
        .iter()
        .any(|ind| ind.dora_from_indicator() == tile);
    let dora_bonus = if is_dora { 20 } else { 0 };

    (positional + dora_bonus).min(100)
}

/// Average danger of `tile` across all opponents.
pub fn tile_danger(
    tile: TileKind,
    view_seat: riichi_core::meld::Seat,
    rivers: &[Vec<RiverTile>; 4],
    riichi_flags: &[bool; 4],
    dora_indicators: &[TileKind],
) -> u32 {
    let mut total = 0u32;
    let mut count = 0u32;

    for &opp in &riichi_core::meld::Seat::ALL {
        if opp == view_seat {
            continue;
        }
        let opp_idx = opp.index() as usize;
        let opp_river = &rivers[opp_idx];
        let opp_riichi = riichi_flags[opp_idx];

        // Find the riichi tile index (the riichi_declared tile in river).
        let riichi_tile_index = opp_river
            .iter()
            .enumerate()
            .find(|(_, rt)| rt.riichi_declared)
            .map(|(i, _)| i);

        let d = tile_danger_vs_opponent(
            tile,
            opp_river,
            opp_riichi,
            riichi_tile_index,
            dora_indicators,
        );
        total += d;
        count += 1;
    }

    if count == 0 { 0 } else { total / count }
}

// ── Defensive discard ─────────────────────────────────────────────────────────

/// Pick the safest tile to discard from `legal_discards`.
pub fn defensive_discard(
    view: &riichi_core::engine::PlayerView,
    legal_discards: &[TileKind],
) -> Option<TileKind> {
    let dora_kinds: Vec<TileKind> = view
        .dora_indicators
        .iter()
        .map(|t| t.kind.dora_from_indicator())
        .collect();

    legal_discards.iter().min_by_key(|&&tile| {
        tile_danger(
            tile,
            view.seat,
            &view.rivers,
            &view.riichi_flags,
            &dora_kinds,
        )
    }).copied()
}

// ── Yaku candidate checks ─────────────────────────────────────────────────────

/// Returns true if the hand has at least one viable yaku candidate even after opening.
/// Used to filter calls: we won't call if it destroys all yaku paths.
pub fn has_viable_yaku_after_call(
    hand: &Hand,
    called_kind: TileKind,
    seat: Wind,
    round: Wind,
) -> bool {
    // Simulate having an open pon of called_kind.
    let mut h = hand.clone();
    // Remove 2 from closed (pon uses 2 from hand + 1 called).
    if h.closed[called_kind.index() as usize] < 2 {
        return false;
    }
    h.closed[called_kind.index() as usize] -= 2;

    // After the call the hand is open (no riichi/menzen tsumo).
    // Check viable yaku:

    // Yakuhai: called tile is a yakuhai.
    let yakuhai_kinds = [
        TileKind::HAKU,
        TileKind::HATSU,
        TileKind::CHUN,
        seat.to_tile(),
        round.to_tile(),
    ];
    if yakuhai_kinds.contains(&called_kind) {
        return true;
    }

    // Tanyao: all remaining tiles are simples.
    let all_simple_after = (0..NUM_TILE_KINDS as u8)
        .map(TileKind::from_index)
        .filter(|t| h.closed[t.index() as usize] > 0)
        .all(|t| t.is_simple())
        && h.melds.iter().flat_map(|m| m.tiles.iter()).all(|t| t.kind.is_simple())
        && called_kind.is_simple();
    if all_simple_after {
        return true;
    }

    // Honitsu: all tiles same suit + honors.
    if let Some(suit) = dominant_suit(&h) {
        let only_suit_and_honor = h
            .closed
            .iter()
            .enumerate()
            .filter(|(_, &c)| c > 0)
            .map(|(i, _)| TileKind::from_index(i as u8))
            .all(|t| t.is_honor() || t.suit() == suit)
            && h.melds.iter().flat_map(|m| m.tiles.iter()).all(|t| t.kind.is_honor() || t.kind.suit() == suit)
            && (called_kind.is_honor() || called_kind.suit() == suit);
        if only_suit_and_honor {
            return true;
        }
    }

    false
}

fn dominant_suit(hand: &Hand) -> Option<riichi_core::tile::Suit> {
    let mut counts = [0u32; 3];
    for i in 0..27usize {
        counts[i / 9] += hand.closed[i] as u32;
    }
    let (max_idx, &max_val) = counts.iter().enumerate().max_by_key(|(_, &c)| c)?;
    if max_val > 0 {
        Some(match max_idx {
            0 => riichi_core::tile::Suit::Man,
            1 => riichi_core::tile::Suit::Pin,
            2 => riichi_core::tile::Suit::Sou,
            _ => unreachable!(),
        })
    } else {
        None
    }
}

/// Build visible tile count array from a PlayerView (rivers of all players + open meld tiles).
pub fn build_visible_counts(view: &riichi_core::engine::PlayerView) -> [u8; NUM_TILE_KINDS] {
    let mut visible = [0u8; NUM_TILE_KINDS];

    // All rivers
    for river in &view.rivers {
        for rt in river {
            let idx = rt.tile.kind.index() as usize;
            if visible[idx] < 4 {
                visible[idx] += 1;
            }
        }
    }

    // Our own open melds
    for meld in &view.hand.melds {
        for tile in &meld.tiles {
            let idx = tile.kind.index() as usize;
            if visible[idx] < 4 {
                visible[idx] += 1;
            }
        }
    }

    visible
}
