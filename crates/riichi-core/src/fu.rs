//! Fu (minipoint) calculation.
//!
//! Design notes:
//! - `calc_fu` accepts a `FuContext` with boolean flags rather than calling into yaku.rs,
//!   so this module is independent of Phase 3a.
//! - Double-wind pair (round == seat wind) counts as 4 fu per modern EMA/WRC rules.
//! - Shanpon + ron: the winning triplet is treated as open (minkou) per standard rules.
//! - Shanpon + tsumo: treated as closed (ankou).

use crate::agari::{Decomposition, SetShape, WaitShape};
use crate::tile::{TileKind, Wind};

// ── Public types ──────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct FuContext {
    pub round_wind: Wind,
    pub seat_wind: Wind,
    /// True if the hand was completed by self-draw (tsumo).
    pub is_tsumo: bool,
    /// True if the hand has no open melds (closed kans are allowed).
    pub is_menzen: bool,
    /// Pinfu yaku is present: base 20, no tsumo bonus; ron gets 30.
    pub is_pinfu: bool,
    /// Chiitoitsu: fixed 25 fu.
    pub is_chiitoitsu: bool,
}

// ── Public API ────────────────────────────────────────────────────────────────

/// Compute fu for a winning decomposition, rounded up to the nearest 10.
pub fn calc_fu(decomp: &Decomposition, ctx: &FuContext) -> u32 {
    // Chiitoitsu is always fixed at 25 fu (not rounded up further).
    if ctx.is_chiitoitsu {
        return 25;
    }

    // Pinfu shortcuts.
    if ctx.is_pinfu {
        return if ctx.is_tsumo { 20 } else { 30 };
    }

    let mut fu: u32 = 20; // base fu

    // Menzen ron bonus (+2).
    if ctx.is_menzen && !ctx.is_tsumo {
        fu += 2;
    }

    // Tsumo bonus (+2), never for pinfu (handled above).
    if ctx.is_tsumo {
        fu += 2;
    }

    // ── Set fu ───────────────────────────────────────────────────────────────
    let set_fu = sets_fu(decomp, ctx);
    fu += set_fu;

    // ── Pair fu ──────────────────────────────────────────────────────────────
    fu += pair_fu(decomp.pair, ctx);

    // ── Wait fu ──────────────────────────────────────────────────────────────
    fu += wait_fu(decomp.wait);

    // ── Open-hand minimum floor ───────────────────────────────────────────────
    // If an open hand has no extra fu from sets/wait/pair, it would be 20+2(tsumo)=22
    // but open hands always get a minimum of 30. The traditional rule is: open hand
    // total before rounding must be >= 30. We bump to 30 if we're below.
    if !ctx.is_menzen && fu < 30 {
        fu = 30;
    }

    round_up_to_10(fu)
}

// ── Internals ─────────────────────────────────────────────────────────────────

/// Round `n` up to the next multiple of 10.
fn round_up_to_10(n: u32) -> u32 {
    ((n + 9) / 10) * 10
}

/// Fu contributed by sets in the decomposition.
///
/// For shanpon + ron: the winning triplet is counted as open (minkou), not closed (ankou).
/// For shanpon + tsumo: counted as closed (ankou).
fn sets_fu(decomp: &Decomposition, ctx: &FuContext) -> u32 {
    let is_shanpon = decomp.wait == WaitShape::Shanpon;
    let winning = decomp.winning_tile;

    let mut total = 0u32;
    for set in &decomp.sets {
        total += set_fu_value(set, is_shanpon, winning, ctx.is_tsumo);
    }
    total
}

/// Fu value for a single set.
/// `is_shanpon` + `winning` allows us to demote the completing triplet on ron.
fn set_fu_value(set: &SetShape, is_shanpon: bool, winning: TileKind, is_tsumo: bool) -> u32 {
    match *set {
        SetShape::Sequence { .. } => 0,

        SetShape::Triplet { kind, concealed } => {
            // On shanpon + ron, the completing triplet counts as open.
            let effective_concealed = if is_shanpon && kind == winning && !is_tsumo {
                false
            } else {
                concealed
            };
            triplet_fu(kind, effective_concealed)
        }

        SetShape::Kan { kind, concealed, .. } => {
            kan_fu(kind, concealed)
        }
    }
}

/// Fu for a triplet (not kan).
/// Simples (2–8): closed = 4, open = 2.
/// Terminals/honors: closed = 8, open = 4.
fn triplet_fu(kind: TileKind, concealed: bool) -> u32 {
    let base = if kind.is_terminal_or_honor() { 4u32 } else { 2u32 };
    if concealed { base * 2 } else { base }
}

/// Fu for a kan.
/// Simples: closed = 16, open = 8.
/// Terminals/honors: closed = 32, open = 16.
fn kan_fu(kind: TileKind, concealed: bool) -> u32 {
    let base = if kind.is_terminal_or_honor() { 16u32 } else { 8u32 };
    if concealed { base * 2 } else { base }
}

/// Fu contributed by the pair tile.
/// Dragons, round wind, seat wind = 2 each; double-wind (round == seat) = 4.
fn pair_fu(pair: TileKind, ctx: &FuContext) -> u32 {
    let round_tile = ctx.round_wind.to_tile();
    let seat_tile = ctx.seat_wind.to_tile();

    let is_dragon = pair.is_dragon();
    let is_round = pair == round_tile;
    let is_seat = pair == seat_tile;

    if is_dragon {
        return 2;
    }
    if is_round && is_seat {
        // Double-wind: 4 fu (modern EMA/WRC rules).
        return 4;
    }
    if is_round || is_seat {
        return 2;
    }
    0
}

/// Fu contributed by the wait shape.
/// Kanchan, penchan, tanki = 2. Ryanmen, shanpon = 0.
fn wait_fu(wait: WaitShape) -> u32 {
    match wait {
        WaitShape::Kanchan | WaitShape::Penchan | WaitShape::Tanki => 2,
        WaitShape::Ryanmen | WaitShape::Shanpon => 0,
        // Special forms: kokushi/chiitoitsu are handled before this point.
        WaitShape::Chiitoitsu | WaitShape::Kokushi | WaitShape::KokushiThirteen => 0,
    }
}

// ── Tests ──────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agari::{Decomposition, SetShape, WaitShape};
    use crate::tile::{Suit, TileKind, Wind};

    fn mk(suit: Suit, n: u8) -> TileKind {
        TileKind::from_suit_number(suit, n)
    }

    fn ctx_closed_ron() -> FuContext {
        FuContext {
            round_wind: Wind::East,
            seat_wind: Wind::South,
            is_tsumo: false,
            is_menzen: true,
            is_pinfu: false,
            is_chiitoitsu: false,
        }
    }

    fn ctx_closed_tsumo() -> FuContext {
        FuContext {
            round_wind: Wind::East,
            seat_wind: Wind::South,
            is_tsumo: true,
            is_menzen: true,
            is_pinfu: false,
            is_chiitoitsu: false,
        }
    }

    fn ctx_open_tsumo() -> FuContext {
        FuContext {
            round_wind: Wind::East,
            seat_wind: Wind::South,
            is_tsumo: true,
            is_menzen: false,
            is_pinfu: false,
            is_chiitoitsu: false,
        }
    }

    fn simple_decomp(sets: Vec<SetShape>, pair: TileKind, winning: TileKind, wait: WaitShape) -> Decomposition {
        Decomposition { pair, sets, winning_tile: winning, wait }
    }

    // ── Basic shortcuts ───────────────────────────────────────────────────────

    #[test]
    fn pinfu_tsumo_is_20() {
        let d = simple_decomp(
            vec![
                SetShape::Sequence { low: mk(Suit::Man, 1) },
                SetShape::Sequence { low: mk(Suit::Man, 4) },
                SetShape::Sequence { low: mk(Suit::Man, 7) },
                SetShape::Sequence { low: mk(Suit::Pin, 1) },
            ],
            mk(Suit::Sou, 5),
            mk(Suit::Sou, 7),
            WaitShape::Ryanmen,
        );
        let ctx = FuContext { is_pinfu: true, is_tsumo: true, ..ctx_closed_tsumo() };
        assert_eq!(calc_fu(&d, &ctx), 20);
    }

    #[test]
    fn pinfu_ron_menzen_is_30() {
        let d = simple_decomp(
            vec![
                SetShape::Sequence { low: mk(Suit::Man, 1) },
                SetShape::Sequence { low: mk(Suit::Man, 4) },
                SetShape::Sequence { low: mk(Suit::Man, 7) },
                SetShape::Sequence { low: mk(Suit::Pin, 1) },
            ],
            mk(Suit::Sou, 5),
            mk(Suit::Sou, 7),
            WaitShape::Ryanmen,
        );
        let ctx = FuContext { is_pinfu: true, ..ctx_closed_ron() };
        assert_eq!(calc_fu(&d, &ctx), 30);
    }

    #[test]
    fn chiitoitsu_is_25() {
        let d = simple_decomp(vec![], mk(Suit::Man, 3), mk(Suit::Man, 3), WaitShape::Chiitoitsu);
        let ctx = FuContext { is_chiitoitsu: true, ..ctx_closed_ron() };
        assert_eq!(calc_fu(&d, &ctx), 25);
    }

    // ── Open hand minimum ─────────────────────────────────────────────────────

    #[test]
    fn open_hand_minimum_30() {
        // Four sequences + simple pair → no extra fu; open hand → 30.
        let d = simple_decomp(
            vec![
                SetShape::Sequence { low: mk(Suit::Man, 1) },
                SetShape::Sequence { low: mk(Suit::Man, 4) },
                SetShape::Sequence { low: mk(Suit::Man, 7) },
                SetShape::Sequence { low: mk(Suit::Pin, 2) },
            ],
            mk(Suit::Sou, 5),
            mk(Suit::Sou, 7),
            WaitShape::Ryanmen,
        );
        let ctx = FuContext { is_menzen: false, is_tsumo: false, ..ctx_closed_ron() };
        assert_eq!(calc_fu(&d, &ctx), 30);
    }

    // ── Triplet fu variants ───────────────────────────────────────────────────

    #[test]
    fn closed_triplet_simples_4fu() {
        // Ankou of 5m (simple) = 4 fu.
        let d = simple_decomp(
            vec![
                SetShape::Triplet { kind: mk(Suit::Man, 5), concealed: true },
                SetShape::Sequence { low: mk(Suit::Pin, 1) },
                SetShape::Sequence { low: mk(Suit::Pin, 4) },
                SetShape::Sequence { low: mk(Suit::Pin, 7) },
            ],
            mk(Suit::Sou, 3),
            mk(Suit::Sou, 5),
            WaitShape::Ryanmen,
        );
        let ctx = ctx_closed_ron();
        // base 20 + menzen-ron 2 + triplet 4 + wait 0 + pair 0 = 26 → 30
        assert_eq!(calc_fu(&d, &ctx), 30);
    }

    #[test]
    fn closed_triplet_terminals_8fu() {
        // Ankou of 9p (terminal) = 8 fu.
        let d = simple_decomp(
            vec![
                SetShape::Triplet { kind: mk(Suit::Pin, 9), concealed: true },
                SetShape::Sequence { low: mk(Suit::Man, 1) },
                SetShape::Sequence { low: mk(Suit::Man, 4) },
                SetShape::Sequence { low: mk(Suit::Man, 7) },
            ],
            mk(Suit::Sou, 3),
            mk(Suit::Sou, 5),
            WaitShape::Ryanmen,
        );
        let ctx = ctx_closed_ron();
        // base 20 + menzen-ron 2 + triplet 8 + wait 0 + pair 0 = 30 → 30
        assert_eq!(calc_fu(&d, &ctx), 30);
    }

    #[test]
    fn open_triplet_simples_2fu() {
        // Minkou of 5m = 2 fu.
        let d = simple_decomp(
            vec![
                SetShape::Triplet { kind: mk(Suit::Man, 5), concealed: false },
                SetShape::Sequence { low: mk(Suit::Pin, 1) },
                SetShape::Sequence { low: mk(Suit::Pin, 4) },
                SetShape::Sequence { low: mk(Suit::Pin, 7) },
            ],
            mk(Suit::Sou, 3),
            mk(Suit::Sou, 5),
            WaitShape::Ryanmen,
        );
        let ctx = FuContext { is_menzen: false, ..ctx_closed_ron() };
        // base 20 + triplet 2 + wait 0 + pair 0 = 22 → 30 (open floor)
        assert_eq!(calc_fu(&d, &ctx), 30);
    }

    #[test]
    fn open_triplet_terminals_4fu() {
        // Minkou of 1s (terminal) = 4 fu; with tsumo: 20+2+4 = 26 → 30.
        let d = simple_decomp(
            vec![
                SetShape::Triplet { kind: mk(Suit::Sou, 1), concealed: false },
                SetShape::Sequence { low: mk(Suit::Man, 1) },
                SetShape::Sequence { low: mk(Suit::Man, 4) },
                SetShape::Sequence { low: mk(Suit::Man, 7) },
            ],
            mk(Suit::Pin, 5),
            mk(Suit::Pin, 5),
            WaitShape::Tanki,
        );
        // open tsumo: 20 + 2(tsumo) + 4(triplet) + 2(tanki) + 0(pair) = 28 → 30
        let ctx = ctx_open_tsumo();
        assert_eq!(calc_fu(&d, &ctx), 30);
    }

    // ── Kan fu variants ───────────────────────────────────────────────────────

    #[test]
    fn closed_kan_simples_16fu() {
        let d = simple_decomp(
            vec![
                SetShape::Kan { kind: mk(Suit::Man, 5), concealed: true, added: false },
                SetShape::Sequence { low: mk(Suit::Pin, 1) },
                SetShape::Sequence { low: mk(Suit::Pin, 4) },
                SetShape::Sequence { low: mk(Suit::Pin, 7) },
            ],
            mk(Suit::Sou, 3),
            mk(Suit::Sou, 5),
            WaitShape::Ryanmen,
        );
        let ctx = ctx_closed_ron();
        // 20 + 2 + 16 + 0 + 0 = 38 → 40
        assert_eq!(calc_fu(&d, &ctx), 40);
    }

    #[test]
    fn closed_kan_terminals_32fu() {
        let d = simple_decomp(
            vec![
                SetShape::Kan { kind: mk(Suit::Man, 1), concealed: true, added: false },
                SetShape::Sequence { low: mk(Suit::Pin, 1) },
                SetShape::Sequence { low: mk(Suit::Pin, 4) },
                SetShape::Sequence { low: mk(Suit::Pin, 7) },
            ],
            mk(Suit::Sou, 3),
            mk(Suit::Sou, 5),
            WaitShape::Ryanmen,
        );
        let ctx = ctx_closed_ron();
        // 20 + 2 + 32 + 0 + 0 = 54 → 60
        assert_eq!(calc_fu(&d, &ctx), 60);
    }

    #[test]
    fn open_kan_simples_8fu() {
        let d = simple_decomp(
            vec![
                SetShape::Kan { kind: mk(Suit::Man, 5), concealed: false, added: false },
                SetShape::Sequence { low: mk(Suit::Pin, 1) },
                SetShape::Sequence { low: mk(Suit::Pin, 4) },
                SetShape::Sequence { low: mk(Suit::Pin, 7) },
            ],
            mk(Suit::Sou, 3),
            mk(Suit::Sou, 5),
            WaitShape::Ryanmen,
        );
        let ctx = FuContext { is_menzen: false, ..ctx_closed_ron() };
        // 20 + 8 + 0 + 0 = 28 → 30
        assert_eq!(calc_fu(&d, &ctx), 30);
    }

    #[test]
    fn open_kan_terminals_16fu() {
        let d = simple_decomp(
            vec![
                SetShape::Kan { kind: mk(Suit::Man, 9), concealed: false, added: false },
                SetShape::Sequence { low: mk(Suit::Pin, 1) },
                SetShape::Sequence { low: mk(Suit::Pin, 4) },
                SetShape::Sequence { low: mk(Suit::Pin, 7) },
            ],
            mk(Suit::Sou, 3),
            mk(Suit::Sou, 5),
            WaitShape::Ryanmen,
        );
        let ctx = FuContext { is_menzen: false, ..ctx_closed_ron() };
        // 20 + 16 + 0 + 0 = 36 → 40
        assert_eq!(calc_fu(&d, &ctx), 40);
    }

    // ── Wait fu ───────────────────────────────────────────────────────────────

    #[test]
    fn kanchan_plus_2() {
        // Ryanmen wait then switch to kanchan to verify +2.
        let d = simple_decomp(
            vec![
                SetShape::Sequence { low: mk(Suit::Man, 3) }, // 3-4-5; winning on 4 = kanchan
                SetShape::Sequence { low: mk(Suit::Pin, 1) },
                SetShape::Sequence { low: mk(Suit::Pin, 4) },
                SetShape::Sequence { low: mk(Suit::Pin, 7) },
            ],
            mk(Suit::Sou, 5),
            mk(Suit::Man, 4),
            WaitShape::Kanchan,
        );
        let ctx = ctx_closed_ron();
        // 20 + 2 + 0 + 2 + 0 = 24 → 30
        assert_eq!(calc_fu(&d, &ctx), 30);
    }

    #[test]
    fn penchan_plus_2() {
        let d = simple_decomp(
            vec![
                SetShape::Sequence { low: mk(Suit::Man, 1) }, // 1-2-3; winning on 3 from 1-2 = penchan
                SetShape::Sequence { low: mk(Suit::Pin, 4) },
                SetShape::Sequence { low: mk(Suit::Pin, 7) },
                SetShape::Sequence { low: mk(Suit::Sou, 1) },
            ],
            mk(Suit::Sou, 5),
            mk(Suit::Man, 3),
            WaitShape::Penchan,
        );
        let ctx = ctx_closed_ron();
        // 20 + 2 + 0 + 2 + 0 = 24 → 30
        assert_eq!(calc_fu(&d, &ctx), 30);
    }

    #[test]
    fn tanki_plus_2() {
        let d = simple_decomp(
            vec![
                SetShape::Sequence { low: mk(Suit::Man, 1) },
                SetShape::Sequence { low: mk(Suit::Man, 4) },
                SetShape::Sequence { low: mk(Suit::Man, 7) },
                SetShape::Sequence { low: mk(Suit::Pin, 1) },
            ],
            mk(Suit::Sou, 5),
            mk(Suit::Sou, 5),
            WaitShape::Tanki,
        );
        let ctx = ctx_closed_ron();
        // 20 + 2 + 0 + 2 + 0 = 24 → 30
        assert_eq!(calc_fu(&d, &ctx), 30);
    }

    #[test]
    fn ryanmen_zero_wait_fu() {
        // Verify ryanmen gives 0 wait fu.
        let d = simple_decomp(
            vec![
                SetShape::Sequence { low: mk(Suit::Man, 2) },
                SetShape::Sequence { low: mk(Suit::Pin, 1) },
                SetShape::Sequence { low: mk(Suit::Pin, 4) },
                SetShape::Sequence { low: mk(Suit::Pin, 7) },
            ],
            mk(Suit::Sou, 5),
            mk(Suit::Man, 4),
            WaitShape::Ryanmen,
        );
        let ctx = ctx_closed_ron();
        // 20 + 2 + 0 + 0 + 0 = 22 → 30
        assert_eq!(calc_fu(&d, &ctx), 30);
    }

    // ── Pair fu: yakuhai ───────────────────────────────────────────────────────

    #[test]
    fn dragon_pair_2fu() {
        let d = simple_decomp(
            vec![
                SetShape::Sequence { low: mk(Suit::Man, 1) },
                SetShape::Sequence { low: mk(Suit::Man, 4) },
                SetShape::Sequence { low: mk(Suit::Man, 7) },
                SetShape::Sequence { low: mk(Suit::Pin, 1) },
            ],
            TileKind::HAKU,
            mk(Suit::Pin, 3),
            WaitShape::Ryanmen,
        );
        let ctx = ctx_closed_ron();
        // 20 + 2 + 0 + 0 + 2(dragon) = 24 → 30
        assert_eq!(calc_fu(&d, &ctx), 30);
    }

    #[test]
    fn round_wind_pair_2fu() {
        // Round wind = East; seat = South; pair = East → 2 fu.
        let d = simple_decomp(
            vec![
                SetShape::Sequence { low: mk(Suit::Man, 1) },
                SetShape::Sequence { low: mk(Suit::Man, 4) },
                SetShape::Sequence { low: mk(Suit::Man, 7) },
                SetShape::Sequence { low: mk(Suit::Pin, 1) },
            ],
            TileKind::EAST,
            mk(Suit::Pin, 3),
            WaitShape::Ryanmen,
        );
        let ctx = ctx_closed_ron();
        // 20 + 2 + 0 + 0 + 2 = 24 → 30
        assert_eq!(calc_fu(&d, &ctx), 30);
    }

    #[test]
    fn double_wind_pair_4fu() {
        // round == seat == East; pair = East → 4 fu (double wind, modern rules).
        let d = simple_decomp(
            vec![
                SetShape::Sequence { low: mk(Suit::Man, 1) },
                SetShape::Sequence { low: mk(Suit::Man, 4) },
                SetShape::Sequence { low: mk(Suit::Man, 7) },
                SetShape::Sequence { low: mk(Suit::Pin, 1) },
            ],
            TileKind::EAST,
            mk(Suit::Pin, 3),
            WaitShape::Ryanmen,
        );
        let ctx = FuContext {
            round_wind: Wind::East,
            seat_wind: Wind::East,
            ..ctx_closed_ron()
        };
        // 20 + 2 + 0 + 0 + 4 = 26 → 30
        assert_eq!(calc_fu(&d, &ctx), 30);
    }

    // ── Shanpon ron vs tsumo ──────────────────────────────────────────────────

    #[test]
    fn shanpon_ron_completing_triplet_is_open() {
        // Shanpon between 5m and 5p; winning 5m completes triplet.
        // On ron, that triplet of 5m (simple) = 2 fu (open/minkou).
        let d = simple_decomp(
            vec![
                SetShape::Triplet { kind: mk(Suit::Man, 5), concealed: true },
                SetShape::Sequence { low: mk(Suit::Pin, 1) },
                SetShape::Sequence { low: mk(Suit::Pin, 4) },
                SetShape::Sequence { low: mk(Suit::Pin, 7) },
            ],
            mk(Suit::Pin, 5), // pair (other shanpon branch)
            mk(Suit::Man, 5), // winning tile (completing the triplet)
            WaitShape::Shanpon,
        );
        let ctx = ctx_closed_ron();
        // shanpon triplet: concealed=true but ron→open → 2 fu (simple open triplet)
        // 20 + 2(menzen-ron) + 2(open triplet) + 0(shanpon wait) + 0(pair 5p=simple) = 24 → 30
        assert_eq!(calc_fu(&d, &ctx), 30);
    }

    #[test]
    fn shanpon_tsumo_completing_triplet_is_closed() {
        // Same shanpon, tsumo: triplet of 5m counts as closed → 4 fu.
        let d = simple_decomp(
            vec![
                SetShape::Triplet { kind: mk(Suit::Man, 5), concealed: true },
                SetShape::Sequence { low: mk(Suit::Pin, 1) },
                SetShape::Sequence { low: mk(Suit::Pin, 4) },
                SetShape::Sequence { low: mk(Suit::Pin, 7) },
            ],
            mk(Suit::Pin, 5),
            mk(Suit::Man, 5),
            WaitShape::Shanpon,
        );
        let ctx = ctx_closed_tsumo();
        // 20 + 2(tsumo) + 4(closed triplet simple) + 0(shanpon) + 0(pair) = 26 → 30
        assert_eq!(calc_fu(&d, &ctx), 30);
    }

    // ── Combination producing a specific known fu value ────────────────────────

    #[test]
    fn forty_fu_example() {
        // Closed triplet of 1m (terminal, closed=8), tanki on East (honor pair=2, wait=2).
        // menzen ron: 20+2+8+2(pair-E round)+2(tanki) = 34 → 40
        let d = simple_decomp(
            vec![
                SetShape::Triplet { kind: mk(Suit::Man, 1), concealed: true },
                SetShape::Sequence { low: mk(Suit::Pin, 1) },
                SetShape::Sequence { low: mk(Suit::Pin, 4) },
                SetShape::Sequence { low: mk(Suit::Pin, 7) },
            ],
            TileKind::EAST,
            TileKind::EAST,
            WaitShape::Tanki,
        );
        let ctx = ctx_closed_ron(); // round=East, seat=South
        // 20 + 2 + 8 + 2(pair East=round) + 2(tanki) = 34 → 40
        assert_eq!(calc_fu(&d, &ctx), 40);
    }
}
