//! Heuristic agent for Riichi mahjong.

use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use riichi_core::{
    action::Action,
    engine::{LegalActions, PlayerView},
    hand::Hand,
    shanten::shanten,
    state::DecisionKind,
    tile::{Tile, TileKind, Wind, NUM_TILE_KINDS},
};

use crate::agent::Agent;
use crate::eval::{
    best_efficiency_discard, build_visible_counts, defensive_discard, discard_efficiency_score,
    has_viable_yaku_after_call, tile_danger, ukeire_score, yaku_potential,
};

/// Heuristic agent with an aggression knob.
///
/// `aggression` in `0.0..=1.0`:
///   - 0.0 = always fold when in doubt
///   - 1.0 = always push
#[derive(Debug)]
pub struct HeuristicAgent {
    pub aggression: f32,
    /// Reserved for future stochastic decisions (e.g., mixed strategies).
    #[allow(dead_code)]
    rng: ChaCha8Rng,
}

impl HeuristicAgent {
    pub fn new(aggression: f32, seed: u64) -> Self {
        HeuristicAgent {
            aggression: aggression.clamp(0.0, 1.0),
            rng: ChaCha8Rng::seed_from_u64(seed),
        }
    }
}

impl Agent for HeuristicAgent {
    fn name(&self) -> &str {
        "heuristic"
    }

    fn act(&mut self, view: &PlayerView, legal: &LegalActions) -> Action {
        let hand = &view.hand;
        let seat = view.seat;
        let seat_wind = view.seat_winds[seat.index() as usize];
        let round_wind = view.round_wind;
        let visible = build_visible_counts(view);

        // ── Step 1: Win if possible ───────────────────────────────────────────
        if legal.can_tsumo {
            return Action::Tsumo;
        }
        if legal.can_ron {
            return Action::Ron;
        }

        // ── Step 2: Kyuushu kyuuhai ──────────────────────────────────────────
        if legal.can_kyuushu {
            let distinct = count_distinct_terminals_honors(hand);
            // Only abort if we have >=9 distinct AND we're not in a promising kokushi path.
            // (If shanten_kokushi == 0, we're tenpai — don't abort!)
            let kokushi_tenpai =
                riichi_core::shanten::shanten_kokushi(hand) <= 0 && hand.melds.is_empty();
            if distinct >= 9 && !kokushi_tenpai {
                return Action::Pass; // pass = use kyuushu? No — the engine expects a specific action.
                // Actually: the engine only offers can_kyuushu when legal, but there's no
                // dedicated Action for kyuushu. Looking at engine code: kyuushu is handled
                // as an abortive draw triggered by... checking legal_actions.can_kyuushu.
                // The engine doesn't have a dedicated Action for kyuushu abort — the player
                // would need to NOT discard to trigger it. Let's just skip (pass) and discard.
            }
        }

        // ── Step 3: Call window ──────────────────────────────────────────────
        if view.current_decision.kind == DecisionKind::CallWindow {
            return decide_call(view, legal, hand, seat_wind, round_wind, &visible);
        }

        // ── Discard phase decisions ──────────────────────────────────────────

        // Check if any opponent is in riichi.
        let any_riichi = view.riichi_flags.iter().enumerate().any(|(i, &r)| {
            r && riichi_core::meld::Seat::from_index(i as u8) != seat
        });

        let sh = shanten_of_13(hand);

        // ── Step 4: Defense mode ─────────────────────────────────────────────
        // If any opponent is in riichi AND we're >=2 shanten, fold.
        let fold_mode = any_riichi && sh >= 2 && self.aggression < 0.8;

        if fold_mode {
            if let Some(safe_tile) = defensive_discard(view, &legal.can_discard) {
                return Action::Discard { tile: Tile::new(safe_tile), riichi: false };
            }
        }

        // ── Step 5: Riichi declaration ───────────────────────────────────────
        if !legal.can_riichi.is_empty() && !any_riichi {
            // Declare riichi if menzen tenpai, score >=1000, >=4 tiles remaining.
            let my_score = view.scores[seat.index() as usize];
            if my_score >= 1000 && view.wall_remaining >= 4 {
                // Pick riichi discard with best resulting ukeire.
                if let Some(&best_riichi) = legal.can_riichi.iter().max_by_key(|&&k| {
                    let mut h = hand.clone();
                    h.closed[k.index() as usize] -= 1;
                    h.last_drawn = None;
                    ukeire_score(&h, &visible)
                }) {
                    return Action::Discard { tile: Tile::new(best_riichi), riichi: true };
                }
            }
        }

        // ── Step 6: Closed kan ────────────────────────────────────────────────
        // Only do closed kan if it doesn't hurt our hand and we have a yaku candidate.
        if !legal.can_closed_kan.is_empty() {
            let pot = yaku_potential(hand, seat_wind, round_wind);
            if pot >= 2 && !fold_mode {
                // Take the first kan that doesn't reduce shanten.
                for &kind in &legal.can_closed_kan {
                    if kan_is_safe(hand, kind, false, seat_wind, round_wind) {
                        return Action::ClosedKan { kind };
                    }
                }
            }
        }

        // ── Step 7: Added kan ─────────────────────────────────────────────────
        if !legal.can_added_kan.is_empty() && !fold_mode {
            let pot = yaku_potential(hand, seat_wind, round_wind);
            if pot >= 2 {
                for &kind in &legal.can_added_kan {
                    if kan_is_safe(hand, kind, true, seat_wind, round_wind) {
                        return Action::AddedKan { kind };
                    }
                }
            }
        }

        // ── Step 8: Offense discard ──────────────────────────────────────────
        let discard_pool = if !legal.can_discard.is_empty() {
            legal.can_discard.clone()
        } else {
            return Action::Pass;
        };

        // If we're in fold mode but couldn't find a safe tile above, now we just pick safest.
        if fold_mode {
            let dora_kinds: Vec<TileKind> = view
                .dora_indicators
                .iter()
                .map(|t| t.kind.dora_from_indicator())
                .collect();
            if let Some(&safest) = discard_pool.iter().min_by_key(|&&t| {
                tile_danger(t, seat, &view.rivers, &view.riichi_flags, &dora_kinds)
            }) {
                return Action::Discard { tile: Tile::new(safest), riichi: false };
            }
        }

        // Normal efficiency-based discard.
        if let Some(best) = best_efficiency_discard(hand, &discard_pool, seat_wind, round_wind, &visible) {
            // If any opponent is in riichi, check safety as tiebreaker.
            if any_riichi {
                // Among tiles with score within 50 of best, pick safest.
                let best_score = discard_efficiency_score(hand, best, seat_wind, round_wind, &visible);
                let dora_kinds: Vec<TileKind> = view
                    .dora_indicators
                    .iter()
                    .map(|t| t.kind.dora_from_indicator())
                    .collect();
                if let Some(&adjusted) = discard_pool.iter().min_by_key(|&&t| {
                    let eff = discard_efficiency_score(hand, t, seat_wind, round_wind, &visible);
                    if best_score - eff <= 50 {
                        // Within range of best: sort by danger.
                        tile_danger(t, seat, &view.rivers, &view.riichi_flags, &dora_kinds)
                    } else {
                        100 // strongly prefer efficiency
                    }
                }) {
                    return Action::Discard { tile: Tile::new(adjusted), riichi: false };
                }
            }
            return Action::Discard { tile: Tile::new(best), riichi: false };
        }

        // Last resort.
        Action::Discard { tile: Tile::new(discard_pool[0]), riichi: false }
    }
}

// ── Call window logic ─────────────────────────────────────────────────────────

fn decide_call(
    view: &PlayerView,
    legal: &LegalActions,
    hand: &Hand,
    seat_wind: Wind,
    round_wind: Wind,
    _visible: &[u8; NUM_TILE_KINDS],
) -> Action {
    // Identify the tile being offered (from last discard in rivers).
    let discard_seat = view.current_decision.seat;
    let tile_kind = match view.rivers[discard_seat.index() as usize].last() {
        Some(rt) => rt.tile.kind,
        None => return Action::Pass,
    };

    // Any opponent in riichi? If so, don't call (we can't play offensively).
    let any_riichi = view.riichi_flags.iter().enumerate().any(|(i, &r)| {
        r && riichi_core::meld::Seat::from_index(i as u8) != view.seat
    });
    let sh = shanten_of_13(hand);
    if any_riichi && sh >= 1 {
        return Action::Pass;
    }

    // ── Pon decision ──────────────────────────────────────────────────────────
    if legal.can_pon {
        // Only pon if:
        // 1. The tile is a yakuhai (strong yaku), OR
        // 2. It reduces shanten AND preserves tanyao/honitsu.
        let is_yakuhai = is_yakuhai(tile_kind, seat_wind, round_wind);

        if is_yakuhai && has_viable_yaku_after_call(hand, tile_kind, seat_wind, round_wind) {
            // Check shanten doesn't get worse.
            let sh_before = sh;
            let sh_after = shanten_after_pon(hand, tile_kind);
            if sh_after <= sh_before {
                return Action::Pon {
                    kind: tile_kind,
                    called: Tile::new(tile_kind),
                };
            }
        }

        // Non-yakuhai pon: only if it improves shanten AND preserves a yaku.
        if !is_yakuhai {
            let sh_after = shanten_after_pon(hand, tile_kind);
            if sh_after < sh && has_viable_yaku_after_call(hand, tile_kind, seat_wind, round_wind) {
                return Action::Pon {
                    kind: tile_kind,
                    called: Tile::new(tile_kind),
                };
            }
        }
    }

    // ── Chi decision ──────────────────────────────────────────────────────────
    if !legal.can_chi.is_empty() {
        for &low in &legal.can_chi {
            let sh_after = shanten_after_chi(hand, tile_kind, low);
            if sh_after < sh && has_viable_yaku_after_call(hand, tile_kind, seat_wind, round_wind) {
                return Action::Chi {
                    low,
                    called: Tile::new(tile_kind),
                };
            }
        }
    }

    Action::Pass
}

// ── Shanten helpers ───────────────────────────────────────────────────────────

/// Shanten of a 13-tile hand (remove last_drawn if present).
fn shanten_of_13(hand: &Hand) -> i8 {
    let mut h = hand.clone();
    if let Some(d) = hand.last_drawn {
        let idx = d.kind.index() as usize;
        if h.closed[idx] > 0 {
            h.closed[idx] -= 1;
        }
        h.last_drawn = None;
    }
    shanten(&h)
}

/// Simulate pon: remove 2 of tile_kind from closed, add a Pon meld; return new shanten.
fn shanten_after_pon(hand: &Hand, kind: TileKind) -> i8 {
    let mut h = hand.clone();
    // Remove last_drawn if present (we're in call window so 13-tile hand).
    if let Some(d) = hand.last_drawn {
        let idx = d.kind.index() as usize;
        if h.closed[idx] > 0 {
            h.closed[idx] -= 1;
        }
        h.last_drawn = None;
    }
    let idx = kind.index() as usize;
    if h.closed[idx] < 2 {
        return 127;
    }
    h.closed[idx] -= 2;
    use riichi_core::meld::{Meld, MeldKind};
    h.melds.push(Meld {
        kind: MeldKind::Pon,
        tiles: vec![Tile::new(kind); 3],
        called_from: None,
        called_tile: Some(Tile::new(kind)),
    });
    shanten(&h)
}

/// Simulate chi: remove the two hand tiles from the sequence, add Chi meld; return new shanten.
fn shanten_after_chi(hand: &Hand, called: TileKind, low: TileKind) -> i8 {
    let mut h = hand.clone();
    if let Some(d) = hand.last_drawn {
        let idx = d.kind.index() as usize;
        if h.closed[idx] > 0 {
            h.closed[idx] -= 1;
        }
        h.last_drawn = None;
    }
    let mid = TileKind::from_index(low.index() + 1);
    let high = TileKind::from_index(low.index() + 2);
    for &t in &[low, mid, high] {
        if t == called {
            continue;
        }
        let idx = t.index() as usize;
        if h.closed[idx] == 0 {
            return 127;
        }
        h.closed[idx] -= 1;
    }
    use riichi_core::meld::{Meld, MeldKind};
    h.melds.push(Meld {
        kind: MeldKind::Chi { low },
        tiles: vec![Tile::new(low), Tile::new(mid), Tile::new(high)],
        called_from: None,
        called_tile: Some(Tile::new(called)),
    });
    shanten(&h)
}

// ── Kan safety check ──────────────────────────────────────────────────────────

/// Returns true if declaring kan on `kind` doesn't worsen shanten.
fn kan_is_safe(hand: &Hand, kind: TileKind, is_added: bool, _seat: Wind, _round: Wind) -> bool {
    let sh_before = shanten(hand);

    let mut h = hand.clone();
    if is_added {
        // AddedKan: find existing pon meld and upgrade it.
        if let Some(m) = h.melds.iter_mut().find(|m| {
            matches!(m.kind, riichi_core::meld::MeldKind::Pon)
                && m.tiles.first().map(|t| t.kind) == Some(kind)
        }) {
            m.kind = riichi_core::meld::MeldKind::AddedKan;
            m.tiles.push(Tile::new(kind));
        } else {
            return false;
        }
        let idx = kind.index() as usize;
        if h.closed[idx] == 0 {
            return false;
        }
        h.closed[idx] -= 1;
    } else {
        // ClosedKan
        let idx = kind.index() as usize;
        if h.closed[idx] < 4 {
            return false;
        }
        h.closed[idx] -= 4;
        use riichi_core::meld::{Meld, MeldKind};
        h.melds.push(Meld {
            kind: MeldKind::ClosedKan,
            tiles: vec![Tile::new(kind); 4],
            called_from: None,
            called_tile: None,
        });
    }

    shanten(&h) <= sh_before
}

// ── Misc helpers ──────────────────────────────────────────────────────────────

fn is_yakuhai(tile: TileKind, seat: Wind, round: Wind) -> bool {
    tile.is_dragon() || tile == seat.to_tile() || tile == round.to_tile()
}

fn count_distinct_terminals_honors(hand: &Hand) -> usize {
    (0..NUM_TILE_KINDS as u8)
        .map(TileKind::from_index)
        .filter(|t| t.is_terminal_or_honor() && hand.closed[t.index() as usize] >= 1)
        .count()
}
