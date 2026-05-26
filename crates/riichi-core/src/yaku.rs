//! Yaku detection — Phase 3a.
//!
//! Primary entrypoint: `detect_yaku(hand, decomp, ctx) -> YakuResult`.
//!
//! Design notes:
//! - `detect_yaku` tries every decomposition and picks the highest total han.
//!   Callers should pass the result of `agari::decompose` and the chosen decomposition.
//! - Yakuman: when any yakuman is present, regular yaku and dora are suppressed.
//!   Multiple yakuman are returned as separate entries; `yakuman_multiplier` sums them.
//! - Chuuren: detected on the closed tile counts directly; does not rely on the decomposition.
//! - Nagashi mangan is not detected here (engine-level, special-cased separately).

use crate::agari::{Decomposition, SetShape, WaitShape};
use crate::hand::Hand;
use crate::meld::MeldKind;
use crate::tile::{Suit, TileKind, Wind};

// ── Public types ──────────────────────────────────────────────────────────────

#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash)]
pub enum Yaku {
    // Standard
    Riichi,
    DoubleRiichi,
    Ippatsu,
    MenzenTsumo,
    Pinfu,
    Tanyao,
    Iipeikou,
    Yakuhai(YakuhaiKind),
    Haitei,
    Houtei,
    Rinshan,
    Chankan,
    NagashiMangan,
    SanshokuDoujun,
    SanshokuDoukou,
    Ittsuu,
    Chanta,
    Junchan,
    Toitoi,
    Sanankou,
    Sankantsu,
    Honroutou,
    Shousangen,
    Honitsu,
    Chinitsu,
    Chiitoitsu,
    Ryanpeikou,

    // Yakuman
    Kokushi,
    KokushiThirteen,
    Suuankou,
    SuuankouTanki,
    Daisangen,
    Shousuushii,
    Daisuushii,
    Tsuuiisou,
    Ryuuiisou,
    Chinroutou,
    ChuurenPoutou,
    ChuurenPoutouPure,
    Suukantsu,
    Tenhou,
    Chiihou,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash)]
pub enum YakuhaiKind {
    RoundWind,
    SeatWind,
    DragonHaku,
    DragonHatsu,
    DragonChun,
}

impl Yaku {
    /// Han value. Yakuman return 13 (single) or 26 (double).
    /// Open-hand penalties are handled by `detect_yaku`, not here.
    pub fn base_han(self) -> u8 {
        use Yaku::*;
        match self {
            Riichi | Ippatsu | MenzenTsumo | Pinfu | Tanyao | Iipeikou | Yakuhai(_)
            | Haitei | Houtei | Rinshan | Chankan => 1,
            DoubleRiichi | SanshokuDoujun | SanshokuDoukou | Ittsuu | Chanta | Toitoi
            | Sanankou | Sankantsu | Honroutou | Shousangen | Chiitoitsu => 2,
            Junchan | Honitsu | Ryanpeikou => 3,
            Chinitsu => 6,
            NagashiMangan => 5,
            Kokushi | Suuankou | Daisangen | Shousuushii | Tsuuiisou | Ryuuiisou
            | Chinroutou | ChuurenPoutou | Suukantsu | Tenhou | Chiihou => 13,
            KokushiThirteen | SuuankouTanki | Daisuushii | ChuurenPoutouPure => 26,
        }
    }

    pub fn is_yakuman(self) -> bool {
        self.base_han() >= 13
    }
}

// ── Context ───────────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct WinContext {
    pub round_wind: Wind,
    pub seat_wind: Wind,
    pub is_tsumo: bool,
    pub is_riichi: bool,
    pub is_double_riichi: bool,
    pub is_ippatsu: bool,
    /// Tsumo on the last live-wall tile.
    pub is_haitei: bool,
    /// Ron on the very last discard.
    pub is_houtei: bool,
    /// Tsumo on a kan-replacement draw.
    pub is_rinshan: bool,
    /// Ron on a shouminkan upgrade.
    pub is_chankan: bool,
    /// Dealer's first-draw tsumo before any call.
    pub is_tenhou: bool,
    /// Non-dealer's first-draw tsumo before any call.
    pub is_chiihou: bool,
    /// Revealed dora indicators (as tile kinds — the indicator, not the dora itself).
    pub dora_indicators: Vec<TileKind>,
    /// Uradora indicators; pass empty Vec when winner was not in riichi.
    pub uradora_indicators: Vec<TileKind>,
}

// ── Result ────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct YakuResult {
    /// Each yaku with its effective han (after open-hand penalty).
    pub yaku: Vec<(Yaku, u8)>,
    /// Count of dora matches across the full hand.
    pub dora: u8,
    pub uradora: u8,
    pub aka: u8,
    /// True if any yakuman is present.
    pub is_yakuman: bool,
    /// 1 = single, 2 = double, etc; 0 if no yakuman.
    pub yakuman_multiplier: u8,
}

impl YakuResult {
    pub fn total_han(&self) -> u32 {
        if self.is_yakuman {
            // Yakuman points are handled by the score table, not han arithmetic.
            // Return the multiplier × 13 as a sentinel for scoring code.
            self.yakuman_multiplier as u32 * 13
        } else {
            let yaku_han: u32 = self.yaku.iter().map(|(_, h)| *h as u32).sum();
            yaku_han + self.dora as u32 + self.uradora as u32 + self.aka as u32
        }
    }
}

// ── Main entrypoint ───────────────────────────────────────────────────────────

/// Detect all applicable yaku for a winning hand.
///
/// `decomp` should be the chosen decomposition from `agari::decompose`.
/// When the hand has multiple valid decompositions you should call this for
/// each and pick the highest `total_han()` result.
pub fn detect_yaku(hand: &Hand, decomp: &Decomposition, ctx: &WinContext) -> YakuResult {
    let menzen = hand.is_menzen();

    // ── Collect raw yaku ───────────────────────────────────────────────────────
    let mut raw: Vec<(Yaku, u8)> = Vec::new();

    // Helper: push with open-hand penalty
    let push = |raw: &mut Vec<(Yaku, u8)>, yaku: Yaku, base: u8, loses_one_when_open: bool| {
        let han = if !menzen && loses_one_when_open {
            if base > 1 { base - 1 } else { return } // 1-han yaku disappears when open
        } else {
            base
        };
        raw.push((yaku, han));
    };

    // ── Situational (closed-only) ──────────────────────────────────────────────
    if menzen {
        // Riichi / double-riichi are mutually exclusive; double takes precedence.
        if ctx.is_double_riichi {
            raw.push((Yaku::DoubleRiichi, 2));
        } else if ctx.is_riichi {
            raw.push((Yaku::Riichi, 1));
        }

        if ctx.is_ippatsu && (ctx.is_riichi || ctx.is_double_riichi) {
            raw.push((Yaku::Ippatsu, 1));
        }
    }

    if ctx.is_tsumo && menzen {
        raw.push((Yaku::MenzenTsumo, 1));
    }

    if ctx.is_haitei && ctx.is_tsumo {
        raw.push((Yaku::Haitei, 1));
    }
    if ctx.is_houtei && !ctx.is_tsumo {
        raw.push((Yaku::Houtei, 1));
    }
    if ctx.is_rinshan {
        raw.push((Yaku::Rinshan, 1));
    }
    if ctx.is_chankan {
        raw.push((Yaku::Chankan, 1));
    }

    // Tenhou / Chiihou (yakuman — handled below in yakuman section but also store here for
    // detection; they are declared as normal situational yakuman).
    // We collect them in the yakuman pass below.

    // ── Standard yaku ─────────────────────────────────────────────────────────

    // Tanyao: all tiles simple (2-8, no terminals/honors).
    if is_tanyao(hand, decomp) {
        raw.push((Yaku::Tanyao, 1));
    }

    // Yakuhai: triplets/kans of value tiles.
    detect_yakuhai(hand, decomp, ctx, &mut raw);

    // Pinfu: menzen, all sequences, ryanmen wait, non-yakuhai pair.
    if menzen {
        if is_pinfu(decomp, ctx) {
            raw.push((Yaku::Pinfu, 1));
        }
    }

    // Iipeikou / Ryanpeikou: closed-only.
    if menzen {
        let peikou = count_peikou(&decomp.sets);
        if peikou == 2 {
            raw.push((Yaku::Ryanpeikou, 3));
        } else if peikou == 1 {
            raw.push((Yaku::Iipeikou, 1));
        }
    }

    // Chiitoitsu: special form, closed-only.
    if decomp.wait == WaitShape::Chiitoitsu {
        raw.push((Yaku::Chiitoitsu, 2));
    }

    // Sanshoku doujun: same sequence in all three suits.
    if let Some(han) = sanshoku_doujun(decomp) {
        push(&mut raw, Yaku::SanshokuDoujun, han, true);
    }

    // Sanshoku doukou: same triplet in all three suits.
    if sanshoku_doukou(decomp) {
        raw.push((Yaku::SanshokuDoukou, 2));
    }

    // Ittsuu: straight (123/456/789) in one suit.
    if let Some(han) = ittsuu(decomp) {
        push(&mut raw, Yaku::Ittsuu, han, true);
    }

    // Chanta: every set and pair contains a terminal or honor.
    if is_chanta(decomp) && !is_junchan(decomp) && !is_honroutou(decomp) {
        push(&mut raw, Yaku::Chanta, 2, true);
    }

    // Junchan: every set and pair contains a terminal (no honors).
    if is_junchan(decomp) && !is_honroutou(decomp) {
        push(&mut raw, Yaku::Junchan, 3, true);
    }

    // Toitoi: all triplets/kans (no sequences).
    if is_toitoi(decomp) {
        raw.push((Yaku::Toitoi, 2));
    }

    // Sanankou: 3 concealed triplets.
    if is_sanankou(hand, decomp, ctx) {
        raw.push((Yaku::Sanankou, 2));
    }

    // Sankantsu: 3 kans.
    if hand.kan_count() == 3 {
        raw.push((Yaku::Sankantsu, 2));
    }

    // Honroutou: all terminals and honors (implies toitoi or chiitoitsu).
    if is_honroutou(decomp) {
        raw.push((Yaku::Honroutou, 2));
    }

    // Shousangen: two dragon triplets + dragon pair.
    if is_shousangen(decomp) {
        raw.push((Yaku::Shousangen, 2));
    }

    // Honitsu: one suit + honors.
    if let Some(han) = is_honitsu(hand, decomp) {
        push(&mut raw, Yaku::Honitsu, han, true);
    }

    // Chinitsu: one suit, no honors.
    if let Some(han) = is_chinitsu(hand, decomp) {
        push(&mut raw, Yaku::Chinitsu, han, true);
    }

    // ── Yakuman detection ─────────────────────────────────────────────────────
    let mut yakuman: Vec<(Yaku, u8)> = Vec::new();

    // Tenhou / Chiihou.
    if ctx.is_tenhou {
        yakuman.push((Yaku::Tenhou, 13));
    }
    if ctx.is_chiihou {
        yakuman.push((Yaku::Chiihou, 13));
    }

    // Kokushi.
    if decomp.wait == WaitShape::KokushiThirteen {
        yakuman.push((Yaku::KokushiThirteen, 26));
    } else if decomp.wait == WaitShape::Kokushi {
        yakuman.push((Yaku::Kokushi, 13));
    }

    // Suuankou / Suuankou-tanki.
    if is_suuankou(hand, decomp, ctx) {
        if decomp.wait == WaitShape::Tanki {
            yakuman.push((Yaku::SuuankouTanki, 26));
        } else {
            yakuman.push((Yaku::Suuankou, 13));
        }
    }

    // Daisangen.
    if is_daisangen(decomp) {
        yakuman.push((Yaku::Daisangen, 13));
    }

    // Daisuushii / Shousuushii — mutually exclusive; daisuushii takes precedence.
    if is_daisuushii(decomp) {
        yakuman.push((Yaku::Daisuushii, 26));
    } else if is_shousuushii(decomp) {
        yakuman.push((Yaku::Shousuushii, 13));
    }

    // Tsuuiisou: all honors.
    if is_tsuuiisou(hand, decomp) {
        yakuman.push((Yaku::Tsuuiisou, 13));
    }

    // Ryuuiisou: all green tiles.
    if is_ryuuiisou(hand, decomp) {
        yakuman.push((Yaku::Ryuuiisou, 13));
    }

    // Chinroutou: all terminals.
    if is_chinroutou(hand, decomp) {
        yakuman.push((Yaku::Chinroutou, 13));
    }

    // Chuuren poutou / pure.
    if let Some(y) = is_chuuren(hand, decomp) {
        yakuman.push((y, y.base_han()));
    }

    // Suukantsu: 4 kans.
    if hand.kan_count() == 4 {
        yakuman.push((Yaku::Suukantsu, 13));
    }

    // ── Compose result ────────────────────────────────────────────────────────

    let aka = hand.aka_total();

    if !yakuman.is_empty() {
        // Yakuman present: suppress regular yaku and dora.
        let multiplier: u8 = yakuman.iter().map(|(y, _)| {
            // Each double-yakuman (26-han) counts as 2; single as 1.
            if y.base_han() >= 26 { 2 } else { 1 }
        }).sum();
        return YakuResult {
            yaku: yakuman,
            dora: 0,
            uradora: 0,
            aka: 0,
            is_yakuman: true,
            yakuman_multiplier: multiplier,
        };
    }

    // No yaku at all — hand is not valid for scoring, but we still return.
    let dora = count_dora_with_win(hand, &ctx.dora_indicators, decomp.winning_tile);
    let uradora = if ctx.is_riichi || ctx.is_double_riichi {
        count_dora_with_win(hand, &ctx.uradora_indicators, decomp.winning_tile)
    } else {
        0
    };

    YakuResult {
        yaku: raw,
        dora,
        uradora,
        aka,
        is_yakuman: false,
        yakuman_multiplier: 0,
    }
}

// ── Dora counting ─────────────────────────────────────────────────────────────

fn count_dora(hand: &Hand, indicators: &[TileKind]) -> u8 {
    let mut total = 0u8;
    for &ind in indicators {
        let dora = ind.dora_from_indicator();
        // Count in closed tiles.
        total += hand.closed[dora.index() as usize];
        // Count in open meld tiles.
        for meld in &hand.melds {
            total += meld.tiles.iter().filter(|t| t.kind == dora).count() as u8;
        }
    }
    total
}

fn count_dora_with_win(hand: &Hand, indicators: &[TileKind], winning_tile: TileKind) -> u8 {
    let base = count_dora(hand, indicators);
    // Add dora count for the winning tile itself.
    let extra: u8 = indicators
        .iter()
        .filter(|&&ind| ind.dora_from_indicator() == winning_tile)
        .count() as u8;
    base + extra
}

// ── Yaku helpers ──────────────────────────────────────────────────────────────

/// All tiles across closed + melds as TileKind counts.
fn all_tile_counts(hand: &Hand) -> [u8; 34] {
    let mut counts = hand.closed;
    for meld in &hand.melds {
        for t in &meld.tiles {
            counts[t.kind.index() as usize] += 1;
        }
    }
    counts
}

/// All tiles across closed + melds + winning tile as TileKind counts.
fn all_tile_counts_with_win(hand: &Hand, winning_tile: TileKind) -> [u8; 34] {
    let mut c = all_tile_counts(hand);
    c[winning_tile.index() as usize] += 1;
    c
}

/// Iterate over all tile kinds including the winning tile, yielding (kind, count).
fn all_tiles_iter_with_win(hand: &Hand, winning_tile: TileKind) -> impl Iterator<Item = (TileKind, u8)> {
    all_tile_counts_with_win(hand, winning_tile)
        .into_iter()
        .enumerate()
        .filter(|&(_, c)| c > 0)
        .map(|(i, c)| (TileKind::from_index(i as u8), c))
}

// Tanyao: all tiles are simples (2-8, suited, no terminals/honors).
fn is_tanyao(hand: &Hand, decomp: &Decomposition) -> bool {
    if decomp.wait == WaitShape::Kokushi || decomp.wait == WaitShape::KokushiThirteen {
        return false;
    }
    all_tiles_iter_with_win(hand, decomp.winning_tile).all(|(t, _)| t.is_simple())
}

// Pinfu: menzen (checked by caller), all sequences, ryanmen wait, non-yakuhai pair.
fn is_pinfu(decomp: &Decomposition, ctx: &WinContext) -> bool {
    if decomp.wait != WaitShape::Ryanmen {
        return false;
    }
    // All closed sets must be sequences (open melds disqualify via menzen check, but for
    // safety also check there are no triplets among closed sets).
    for set in &decomp.sets {
        match set {
            SetShape::Sequence { .. } => {}
            SetShape::Triplet { .. } | SetShape::Kan { .. } => return false,
        }
    }
    // Pair must not be a value tile (yakuhai).
    let pair = decomp.pair;
    if is_yakuhai_tile(pair, ctx) {
        return false;
    }
    true
}

fn is_yakuhai_tile(tile: TileKind, ctx: &WinContext) -> bool {
    if tile == TileKind::HAKU || tile == TileKind::HATSU || tile == TileKind::CHUN {
        return true;
    }
    if tile == ctx.round_wind.to_tile() {
        return true;
    }
    if tile == ctx.seat_wind.to_tile() {
        return true;
    }
    false
}

// Count iipeikou pairs (identical sequences in closed sets).
fn count_peikou(sets: &[SetShape]) -> u8 {
    let sequences: Vec<TileKind> = sets
        .iter()
        .filter_map(|s| match s {
            SetShape::Sequence { low } => Some(*low),
            _ => None,
        })
        .collect();
    // Count pairs of identical sequences.
    let mut used = vec![false; sequences.len()];
    let mut pairs = 0u8;
    for i in 0..sequences.len() {
        if used[i] {
            continue;
        }
        for j in (i + 1)..sequences.len() {
            if !used[j] && sequences[i] == sequences[j] {
                used[i] = true;
                used[j] = true;
                pairs += 1;
                break;
            }
        }
    }
    pairs
}

// Yakuhai: triplets/kans of dragons, round wind, seat wind.
fn detect_yakuhai(
    hand: &Hand,
    decomp: &Decomposition,
    ctx: &WinContext,
    raw: &mut Vec<(Yaku, u8)>,
) {
    // Chiitoitsu can't have yakuhai triplets.
    if decomp.wait == WaitShape::Chiitoitsu {
        return;
    }
    let triplet_kinds: Vec<TileKind> = decomp
        .sets
        .iter()
        .filter_map(|s| match s {
            SetShape::Triplet { kind, .. } | SetShape::Kan { kind, .. } => Some(*kind),
            _ => None,
        })
        .collect();

    // Also include open melds (pon/kan from hand.melds).
    let meld_kinds: Vec<TileKind> = hand
        .melds
        .iter()
        .filter(|m| m.is_triplet_like())
        .filter_map(|m| m.triplet_kind())
        .collect();

    let all_triplet_kinds: Vec<TileKind> = {
        let mut v = triplet_kinds.clone();
        v.extend_from_slice(&meld_kinds);
        v
    };

    // Deduplicate to avoid double-counting from decomp (which already includes melds).
    // The decomp sets already contain meld-derived sets; meld_kinds re-adds them.
    // Use just the decomp sets to avoid double counting.
    let triplet_kinds_dedup: Vec<TileKind> = decomp
        .sets
        .iter()
        .filter_map(|s| match s {
            SetShape::Triplet { kind, .. } | SetShape::Kan { kind, .. } => Some(*kind),
            _ => None,
        })
        .collect();

    let _ = all_triplet_kinds; // silence warning

    for &kind in &triplet_kinds_dedup {
        if kind == TileKind::HAKU {
            raw.push((Yaku::Yakuhai(YakuhaiKind::DragonHaku), 1));
        } else if kind == TileKind::HATSU {
            raw.push((Yaku::Yakuhai(YakuhaiKind::DragonHatsu), 1));
        } else if kind == TileKind::CHUN {
            raw.push((Yaku::Yakuhai(YakuhaiKind::DragonChun), 1));
        } else if kind == ctx.round_wind.to_tile() && kind == ctx.seat_wind.to_tile() {
            // Double wind: both round and seat wind — push twice (2 han total for one triplet).
            raw.push((Yaku::Yakuhai(YakuhaiKind::RoundWind), 1));
            raw.push((Yaku::Yakuhai(YakuhaiKind::SeatWind), 1));
        } else if kind == ctx.round_wind.to_tile() {
            raw.push((Yaku::Yakuhai(YakuhaiKind::RoundWind), 1));
        } else if kind == ctx.seat_wind.to_tile() {
            raw.push((Yaku::Yakuhai(YakuhaiKind::SeatWind), 1));
        }
    }
}

// Sanshoku doujun: same sequence number in all three suits.
fn sanshoku_doujun(decomp: &Decomposition) -> Option<u8> {
    let seqs: Vec<(Suit, u8)> = decomp
        .sets
        .iter()
        .filter_map(|s| match s {
            SetShape::Sequence { low } => {
                if low.is_suited() {
                    Some((low.suit(), low.number()))
                } else {
                    None
                }
            }
            _ => None,
        })
        .collect();

    // For each number, check if man/pin/sou all present.
    for n in 1..=7u8 {
        let has_man = seqs.iter().any(|&(s, num)| s == Suit::Man && num == n);
        let has_pin = seqs.iter().any(|&(s, num)| s == Suit::Pin && num == n);
        let has_sou = seqs.iter().any(|&(s, num)| s == Suit::Sou && num == n);
        if has_man && has_pin && has_sou {
            return Some(2);
        }
    }
    None
}

// Sanshoku doukou: same triplet number in all three suits.
fn sanshoku_doukou(decomp: &Decomposition) -> bool {
    let trips: Vec<(Suit, u8)> = decomp
        .sets
        .iter()
        .filter_map(|s| match s {
            SetShape::Triplet { kind, .. } | SetShape::Kan { kind, .. } => {
                if kind.is_suited() {
                    Some((kind.suit(), kind.number()))
                } else {
                    None
                }
            }
            _ => None,
        })
        .collect();

    for n in 1..=9u8 {
        let has_man = trips.iter().any(|&(s, num)| s == Suit::Man && num == n);
        let has_pin = trips.iter().any(|&(s, num)| s == Suit::Pin && num == n);
        let has_sou = trips.iter().any(|&(s, num)| s == Suit::Sou && num == n);
        if has_man && has_pin && has_sou {
            return true;
        }
    }
    false
}

// Ittsuu: 1-2-3 / 4-5-6 / 7-8-9 all in same suit.
fn ittsuu(decomp: &Decomposition) -> Option<u8> {
    let seqs: Vec<(Suit, u8)> = decomp
        .sets
        .iter()
        .filter_map(|s| match s {
            SetShape::Sequence { low } => {
                if low.is_suited() {
                    Some((low.suit(), low.number()))
                } else {
                    None
                }
            }
            _ => None,
        })
        .collect();

    for &suit in &[Suit::Man, Suit::Pin, Suit::Sou] {
        let has1 = seqs.iter().any(|&(s, n)| s == suit && n == 1);
        let has4 = seqs.iter().any(|&(s, n)| s == suit && n == 4);
        let has7 = seqs.iter().any(|&(s, n)| s == suit && n == 7);
        if has1 && has4 && has7 {
            return Some(2);
        }
    }
    None
}

// Chanta: every set and the pair has a terminal or honor.
fn is_chanta(decomp: &Decomposition) -> bool {
    if decomp.wait == WaitShape::Chiitoitsu || decomp.wait == WaitShape::Kokushi
        || decomp.wait == WaitShape::KokushiThirteen
    {
        return false;
    }
    if !decomp.pair.is_terminal_or_honor() {
        return false;
    }
    for set in &decomp.sets {
        if !set_has_terminal_or_honor(set) {
            return false;
        }
    }
    // Must have at least one sequence (otherwise it's toitoi, not chanta — though both can
    // coexist only if there are sequences; check that at least one sequence exists for
    // the "true" chanta, but rules allow chanta with all triplets too).
    // Actually standard rules: chanta requires at least one sequence; pure toitoi doesn't get chanta.
    // Let's enforce: at least one sequence among the sets.
    decomp.sets.iter().any(|s| matches!(s, SetShape::Sequence { .. }))
}

fn set_has_terminal_or_honor(set: &SetShape) -> bool {
    match set {
        SetShape::Sequence { low } => {
            // Sequence contains a terminal if it starts at 1 or ends at 9.
            low.number() == 1 || low.number() == 7
        }
        SetShape::Triplet { kind, .. } | SetShape::Kan { kind, .. } => {
            kind.is_terminal_or_honor()
        }
    }
}

// Junchan: every set and pair has a terminal (no honors count).
fn is_junchan(decomp: &Decomposition) -> bool {
    if decomp.wait == WaitShape::Chiitoitsu || decomp.wait == WaitShape::Kokushi
        || decomp.wait == WaitShape::KokushiThirteen
    {
        return false;
    }
    if !decomp.pair.is_terminal() {
        return false;
    }
    for set in &decomp.sets {
        if !set_has_terminal(set) {
            return false;
        }
    }
    // Must have at least one sequence.
    decomp.sets.iter().any(|s| matches!(s, SetShape::Sequence { .. }))
}

fn set_has_terminal(set: &SetShape) -> bool {
    match set {
        SetShape::Sequence { low } => low.number() == 1 || low.number() == 7,
        SetShape::Triplet { kind, .. } | SetShape::Kan { kind, .. } => kind.is_terminal(),
    }
}

// Toitoi: all sets are triplets or kans (no sequences).
fn is_toitoi(decomp: &Decomposition) -> bool {
    if decomp.wait == WaitShape::Chiitoitsu || decomp.wait == WaitShape::Kokushi
        || decomp.wait == WaitShape::KokushiThirteen
    {
        return false;
    }
    decomp.sets.iter().all(|s| matches!(s, SetShape::Triplet { .. } | SetShape::Kan { .. }))
}

// Sanankou: exactly 3 concealed triplets (excluding the winning triplet when ron-shanpon).
fn is_sanankou(hand: &Hand, decomp: &Decomposition, ctx: &WinContext) -> bool {
    count_concealed_triplets(decomp, ctx.is_tsumo) == 3
}

fn count_concealed_triplets(decomp: &Decomposition, is_tsumo: bool) -> u8 {
    let mut count = 0u8;
    for set in &decomp.sets {
        match set {
            SetShape::Triplet { concealed, kind } => {
                // A triplet is "concealed" if:
                // - it was formed from closed tiles (concealed == true), AND
                // - it's not the shanpon-completed triplet won by ron.
                if *concealed {
                    // If this is a shanpon wait won by ron, the winning triplet is not concealed.
                    let is_winning_triplet =
                        !is_tsumo && decomp.wait == WaitShape::Shanpon && *kind == decomp.winning_tile;
                    if !is_winning_triplet {
                        count += 1;
                    }
                }
            }
            SetShape::Kan { concealed, .. } => {
                if *concealed {
                    count += 1;
                }
            }
            SetShape::Sequence { .. } => {}
        }
    }
    count
}

// Honroutou: all tiles are terminals or honors (implies toitoi or chiitoitsu).
fn is_honroutou(decomp: &Decomposition) -> bool {
    if decomp.wait == WaitShape::Kokushi || decomp.wait == WaitShape::KokushiThirteen {
        return false;
    }
    if !decomp.pair.is_terminal_or_honor() {
        return false;
    }
    for set in &decomp.sets {
        match set {
            SetShape::Triplet { kind, .. } | SetShape::Kan { kind, .. } => {
                if !kind.is_terminal_or_honor() {
                    return false;
                }
            }
            SetShape::Sequence { .. } => return false,
        }
    }
    true
}

// Shousangen: 2 dragon triplets + dragon pair.
fn is_shousangen(decomp: &Decomposition) -> bool {
    let dragon_trips = decomp.sets.iter().filter(|s| match s {
        SetShape::Triplet { kind, .. } | SetShape::Kan { kind, .. } => kind.is_dragon(),
        _ => false,
    }).count();
    let dragon_pair = decomp.pair.is_dragon();
    dragon_trips == 2 && dragon_pair
}

// Honitsu: exactly one suited suit + honors allowed; returns Some(han) if present.
fn is_honitsu(hand: &Hand, decomp: &Decomposition) -> Option<u8> {
    if decomp.wait == WaitShape::Kokushi || decomp.wait == WaitShape::KokushiThirteen {
        return None;
    }
    let suit = single_suit_with_win(hand, decomp.winning_tile)?;
    // Must have at least one honor tile too for honitsu (otherwise it's chinitsu).
    let has_honor = all_tiles_iter_with_win(hand, decomp.winning_tile).any(|(t, _)| t.is_honor());
    if has_honor {
        Some(3) // open-hand penalty applied by caller
    } else {
        let _ = suit;
        None
    }
}

// Chinitsu: exactly one suited suit, no honors.
fn is_chinitsu(hand: &Hand, decomp: &Decomposition) -> Option<u8> {
    if decomp.wait == WaitShape::Kokushi || decomp.wait == WaitShape::KokushiThirteen {
        return None;
    }
    let _suit = single_suit_with_win(hand, decomp.winning_tile)?;
    let has_honor = all_tiles_iter_with_win(hand, decomp.winning_tile).any(|(t, _)| t.is_honor());
    if !has_honor {
        Some(6) // open-hand penalty applied by caller
    } else {
        None
    }
}

/// Returns the single suited suit present including the winning tile, or None if multiple suits.
fn single_suit_with_win(hand: &Hand, winning_tile: TileKind) -> Option<Suit> {
    let mut found: Option<Suit> = None;
    for (t, _) in all_tiles_iter_with_win(hand, winning_tile) {
        if t.is_suited() {
            let s = t.suit();
            match found {
                None => found = Some(s),
                Some(f) if f == s => {}
                Some(_) => return None, // multiple suits
            }
        }
    }
    found
}

// ── Yakuman helpers ───────────────────────────────────────────────────────────

// Suuankou: 4 concealed triplets.
fn is_suuankou(hand: &Hand, decomp: &Decomposition, ctx: &WinContext) -> bool {
    if decomp.wait == WaitShape::Chiitoitsu
        || decomp.wait == WaitShape::Kokushi
        || decomp.wait == WaitShape::KokushiThirteen
    {
        return false;
    }
    count_concealed_triplets(decomp, ctx.is_tsumo) == 4
}

// Daisangen: triplets of all 3 dragons.
fn is_daisangen(decomp: &Decomposition) -> bool {
    let dragon_trips = decomp.sets.iter().filter(|s| match s {
        SetShape::Triplet { kind, .. } | SetShape::Kan { kind, .. } => kind.is_dragon(),
        _ => false,
    }).count();
    dragon_trips == 3
}

// Daisuushii: triplets of all 4 winds.
fn is_daisuushii(decomp: &Decomposition) -> bool {
    let wind_trips = decomp.sets.iter().filter(|s| match s {
        SetShape::Triplet { kind, .. } | SetShape::Kan { kind, .. } => kind.is_wind(),
        _ => false,
    }).count();
    wind_trips == 4
}

// Shousuushii: triplets of 3 winds + pair of the 4th wind.
fn is_shousuushii(decomp: &Decomposition) -> bool {
    let wind_trips = decomp.sets.iter().filter(|s| match s {
        SetShape::Triplet { kind, .. } | SetShape::Kan { kind, .. } => kind.is_wind(),
        _ => false,
    }).count();
    let wind_pair = decomp.pair.is_wind();
    wind_trips == 3 && wind_pair
}

// Tsuuiisou: all tiles are honors.
fn is_tsuuiisou(hand: &Hand, decomp: &Decomposition) -> bool {
    if decomp.wait == WaitShape::Kokushi || decomp.wait == WaitShape::KokushiThirteen {
        return false;
    }
    all_tiles_iter_with_win(hand, decomp.winning_tile).all(|(t, _)| t.is_honor())
}

// Ryuuiisou: all tiles are green (2s,3s,4s,6s,8s,hatsu).
fn is_ryuuiisou(hand: &Hand, decomp: &Decomposition) -> bool {
    all_tiles_iter_with_win(hand, decomp.winning_tile).all(|(t, _)| t.is_green())
}

// Chinroutou: all tiles are terminals (1 or 9 of a suit).
fn is_chinroutou(hand: &Hand, decomp: &Decomposition) -> bool {
    if decomp.wait == WaitShape::Kokushi || decomp.wait == WaitShape::KokushiThirteen {
        return false;
    }
    all_tiles_iter_with_win(hand, decomp.winning_tile).all(|(t, _)| t.is_terminal())
}

// Chuuren poutou: 1112345678999 in one suit + any one tile of same suit.
// Pure variant: the closed hand before winning was exactly 1112345678999.
fn is_chuuren(hand: &Hand, decomp: &Decomposition) -> Option<Yaku> {
    if !hand.melds.is_empty() {
        return None; // must be closed
    }
    if decomp.wait == WaitShape::Chiitoitsu
        || decomp.wait == WaitShape::Kokushi
        || decomp.wait == WaitShape::KokushiThirteen
    {
        return None;
    }

    // Find the single suit of the hand (including the winning tile).
    let suit = single_suit_with_win(hand, decomp.winning_tile)?;
    // All tiles must be of that suit (no honors).
    if all_tiles_iter_with_win(hand, decomp.winning_tile).any(|(t, _)| t.is_honor()) {
        return None;
    }

    // The 14-tile hand must satisfy: counts >= 1112345678999 (each tile appears at least as many
    // times as in the base pattern, with exactly one extra tile somewhere).
    let base_offset = match suit {
        Suit::Man => 0,
        Suit::Pin => 9,
        Suit::Sou => 18,
        Suit::Honor => return None,
    };
    // Build 14-tile counts by adding the winning tile (not yet in hand.closed).
    let mut counts_14 = hand.closed;
    counts_14[decomp.winning_tile.index() as usize] += 1;
    let counts = &counts_14;

    // Required minimum counts for chuuren: 1:3, 2-8:1, 9:3 = 13 tiles.
    let required = [3u8, 1, 1, 1, 1, 1, 1, 1, 3]; // index 0..=8 → 1m..9m
    let mut extras = 0u8;
    for i in 0..9usize {
        let have = counts[base_offset + i];
        let need = required[i];
        if have < need {
            return None; // missing required tiles
        }
        extras += have - need;
    }
    if extras != 1 {
        return None; // must have exactly 1 extra tile
    }

    // Determine if it's pure chuuren: the 13-tile closed hand (before winning tile) was
    // exactly 1112345678999.  That means the winning tile is the "extra" tile.
    // Equivalently: the pre-win counts = current - winning_tile.
    let win_idx = decomp.winning_tile.index() as usize;
    if win_idx < base_offset || win_idx >= base_offset + 9 {
        return None; // winning tile isn't in the right suit
    }
    let win_pos = win_idx - base_offset;
    // Subtract winning tile and check if remaining equals required.
    let pre_win_count = counts[win_idx] - 1;
    let pure = pre_win_count == required[win_pos]
        && extras == 1
        // Also verify all other positions are exactly required.
        && (0..9usize).all(|i| {
            if i == win_pos {
                true // already checked
            } else {
                counts[base_offset + i] == required[i]
            }
        });

    if pure {
        Some(Yaku::ChuurenPoutouPure)
    } else {
        Some(Yaku::ChuurenPoutou)
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agari::{decompose, Decomposition, WaitShape};
    use crate::hand::Hand;
    use crate::meld::{Meld, MeldKind};
    use crate::tile::{Suit, Tile, TileKind, Wind};

    // ── Test helpers ──────────────────────────────────────────────────────────

    fn tk(suit: Suit, n: u8) -> TileKind {
        TileKind::from_suit_number(suit, n)
    }
    fn wind_tile(w: Wind) -> TileKind {
        w.to_tile()
    }

    /// Build a closed hand from a slice of (TileKind, count).
    fn build_hand(tiles: &[(TileKind, u8)]) -> Hand {
        let mut h = Hand::new();
        for &(kind, count) in tiles {
            h.closed[kind.index() as usize] = count;
        }
        h
    }

    /// Standard WinContext: east-round east-seat, no special flags.
    fn default_ctx() -> WinContext {
        WinContext {
            round_wind: Wind::East,
            seat_wind: Wind::East,
            is_tsumo: true,
            is_riichi: false,
            is_double_riichi: false,
            is_ippatsu: false,
            is_haitei: false,
            is_houtei: false,
            is_rinshan: false,
            is_chankan: false,
            is_tenhou: false,
            is_chiihou: false,
            dora_indicators: vec![],
            uradora_indicators: vec![],
        }
    }

    /// Get the first decomposition or panic.
    fn first_decomp(hand: &Hand, win: TileKind) -> Decomposition {
        let ds = decompose(hand, win);
        assert!(!ds.is_empty(), "no decomposition for hand");
        ds.into_iter().next().unwrap()
    }

    fn has_yaku(result: &YakuResult, yaku: Yaku) -> bool {
        result.yaku.iter().any(|(y, _)| *y == yaku)
    }

    fn yaku_han(result: &YakuResult, yaku: Yaku) -> u8 {
        result.yaku.iter().find(|(y, _)| *y == yaku).map(|(_, h)| *h).unwrap_or(0)
    }

    // ── Test 1: Tanyao (closed) ───────────────────────────────────────────────
    #[test]
    fn test_tanyao_closed() {
        // 234m 567m 234p 678s, tanki wait on 5p — all simples.
        // 13-tile hand: 4 complete sequences + 1 tile for tanki; win on 5p.
        let hand = build_hand(&[
            (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1), (tk(Suit::Man, 4), 1),
            (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1), (tk(Suit::Man, 7), 1),
            (tk(Suit::Pin, 2), 1), (tk(Suit::Pin, 3), 1), (tk(Suit::Pin, 4), 1),
            (tk(Suit::Sou, 6), 1), (tk(Suit::Sou, 7), 1), (tk(Suit::Sou, 8), 1),
            (tk(Suit::Pin, 5), 1), // tanki — win on 5p
        ]);
        let win = tk(Suit::Pin, 5);
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&result, Yaku::Tanyao), "should have tanyao");
    }

    // ── Test 2: Pinfu + MenzenTsumo ──────────────────────────────────────────
    #[test]
    fn test_pinfu_tsumo() {
        // 123m 456p 789s 23m (ryanmen on 1m or 4m), pair 55p
        // Build: 1m 2m 3m 4m 5m 6m 7m 8m 9m 1p 2p 5p 5p (13 tiles), win on 3p (ryanmen)
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 1), (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1),
            (tk(Suit::Man, 4), 1), (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1),
            (tk(Suit::Man, 7), 1), (tk(Suit::Man, 8), 1), (tk(Suit::Man, 9), 1),
            (tk(Suit::Pin, 1), 1), (tk(Suit::Pin, 2), 1),
            (tk(Suit::Pin, 5), 2),
        ]);
        let win = tk(Suit::Pin, 3);
        let ds = decompose(&hand, win);
        let ryanmen_decomp = ds.iter().find(|d| d.wait == WaitShape::Ryanmen);
        assert!(ryanmen_decomp.is_some(), "need ryanmen decomp");
        let decomp = ryanmen_decomp.unwrap().clone();
        let mut ctx = default_ctx();
        ctx.is_tsumo = true;
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&result, Yaku::Pinfu), "should have pinfu");
        assert!(has_yaku(&result, Yaku::MenzenTsumo), "should have menzen tsumo");
    }

    // ── Test 3: Pinfu rejected — kanchan wait ─────────────────────────────────
    #[test]
    fn test_pinfu_rejected_kanchan() {
        // 123m 456m 789m 13s (kanchan), pair 55p — win on 2s
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 1), (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1),
            (tk(Suit::Man, 4), 1), (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1),
            (tk(Suit::Man, 7), 1), (tk(Suit::Man, 8), 1), (tk(Suit::Man, 9), 1),
            (tk(Suit::Pin, 5), 2),
            (tk(Suit::Sou, 1), 1), (tk(Suit::Sou, 3), 1),
        ]);
        let win = tk(Suit::Sou, 2);
        let ds = decompose(&hand, win);
        let kanchan_decomp = ds.iter().find(|d| d.wait == WaitShape::Kanchan);
        assert!(kanchan_decomp.is_some(), "should have kanchan decomp");
        let decomp = kanchan_decomp.unwrap().clone();
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(!has_yaku(&result, Yaku::Pinfu), "pinfu should be rejected for kanchan");
    }

    // ── Test 4: Pinfu rejected — shanpon wait ─────────────────────────────────
    #[test]
    fn test_pinfu_rejected_shanpon() {
        // 123m 456m 789m 1p 1p 2p 2p (shanpon 1p/2p) — win on 1p
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 1), (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1),
            (tk(Suit::Man, 4), 1), (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1),
            (tk(Suit::Man, 7), 1), (tk(Suit::Man, 8), 1), (tk(Suit::Man, 9), 1),
            (tk(Suit::Pin, 1), 2), (tk(Suit::Pin, 2), 2),
        ]);
        let win = tk(Suit::Pin, 2);
        let ds = decompose(&hand, win);
        let shanpon_decomp = ds.iter().find(|d| d.wait == WaitShape::Shanpon);
        assert!(shanpon_decomp.is_some(), "should have shanpon decomp");
        let decomp = shanpon_decomp.unwrap().clone();
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(!has_yaku(&result, Yaku::Pinfu), "pinfu rejected on shanpon");
    }

    // ── Test 5: Iipeikou ─────────────────────────────────────────────────────
    #[test]
    fn test_iipeikou() {
        // 1m 2m 3m 1m 2m 3m 4p 5p 6p 7s 8s 9s pair 1p (closed)
        // Wait on 1p tanki
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 2), (tk(Suit::Man, 2), 2), (tk(Suit::Man, 3), 2),
            (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 5), 1), (tk(Suit::Pin, 6), 1),
            (tk(Suit::Sou, 7), 1), (tk(Suit::Sou, 8), 1), (tk(Suit::Sou, 9), 1),
            (tk(Suit::Pin, 1), 1),
        ]);
        let win = tk(Suit::Pin, 1);
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&result, Yaku::Iipeikou), "should have iipeikou");
    }

    // ── Test 6: Ryanpeikou ───────────────────────────────────────────────────
    #[test]
    fn test_ryanpeikou() {
        // 1m 2m 3m 1m 2m 3m 1p 2p 3p 1p 2p 3p pair 1s (tanki)
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 2), (tk(Suit::Man, 2), 2), (tk(Suit::Man, 3), 2),
            (tk(Suit::Pin, 1), 2), (tk(Suit::Pin, 2), 2), (tk(Suit::Pin, 3), 2),
            (tk(Suit::Sou, 1), 1),
        ]);
        let win = tk(Suit::Sou, 1);
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&result, Yaku::Ryanpeikou), "should have ryanpeikou");
        assert!(!has_yaku(&result, Yaku::Iipeikou), "iipeikou should not coexist with ryanpeikou");
    }

    // ── Test 7: Yakuhai — dragon ──────────────────────────────────────────────
    #[test]
    fn test_yakuhai_dragon() {
        // Three haku + 234m 456p 789s + pair 1m
        let hand = build_hand(&[
            (TileKind::HAKU, 3),
            (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1), (tk(Suit::Man, 4), 1),
            (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 5), 1), (tk(Suit::Pin, 6), 1),
            (tk(Suit::Sou, 7), 1), (tk(Suit::Sou, 8), 1), (tk(Suit::Sou, 9), 1),
            (tk(Suit::Man, 1), 1),
        ]);
        let win = tk(Suit::Man, 1);
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&result, Yaku::Yakuhai(YakuhaiKind::DragonHaku)), "should have haku yakuhai");
    }

    // ── Test 8: Double wind yakuhai (east-round east-seat) ───────────────────
    #[test]
    fn test_double_wind_yakuhai() {
        // Triple east + 234m 456p 789s pair 1p
        let hand = build_hand(&[
            (TileKind::EAST, 3),
            (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1), (tk(Suit::Man, 4), 1),
            (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 5), 1), (tk(Suit::Pin, 6), 1),
            (tk(Suit::Sou, 7), 1), (tk(Suit::Sou, 8), 1), (tk(Suit::Sou, 9), 1),
            (tk(Suit::Pin, 1), 1),
        ]);
        let win = tk(Suit::Pin, 1);
        let decomp = first_decomp(&hand, win);
        let mut ctx = default_ctx();
        ctx.round_wind = Wind::East;
        ctx.seat_wind = Wind::East;
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&result, Yaku::Yakuhai(YakuhaiKind::RoundWind)), "should have round wind");
        assert!(has_yaku(&result, Yaku::Yakuhai(YakuhaiKind::SeatWind)), "should have seat wind");
        let total: u8 = result.yaku.iter()
            .filter(|(y, _)| matches!(y, Yaku::Yakuhai(_)))
            .map(|(_, h)| h)
            .sum();
        assert_eq!(total, 2, "double wind = 2 han total");
    }

    // ── Test 9: Riichi ────────────────────────────────────────────────────────
    #[test]
    fn test_riichi() {
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 1), (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1),
            (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 5), 1), (tk(Suit::Pin, 6), 1),
            (tk(Suit::Sou, 7), 1), (tk(Suit::Sou, 8), 1), (tk(Suit::Sou, 9), 1),
            (tk(Suit::Man, 4), 1), (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1),
            (tk(Suit::Pin, 1), 1),
        ]);
        let win = tk(Suit::Pin, 1);
        let decomp = first_decomp(&hand, win);
        let mut ctx = default_ctx();
        ctx.is_riichi = true;
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&result, Yaku::Riichi));
        assert!(!has_yaku(&result, Yaku::DoubleRiichi));
    }

    // ── Test 10: Double riichi excludes riichi ────────────────────────────────
    #[test]
    fn test_double_riichi_excludes_riichi() {
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 1), (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1),
            (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 5), 1), (tk(Suit::Pin, 6), 1),
            (tk(Suit::Sou, 7), 1), (tk(Suit::Sou, 8), 1), (tk(Suit::Sou, 9), 1),
            (tk(Suit::Man, 4), 1), (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1),
            (tk(Suit::Pin, 1), 1),
        ]);
        let win = tk(Suit::Pin, 1);
        let decomp = first_decomp(&hand, win);
        let mut ctx = default_ctx();
        ctx.is_riichi = true;
        ctx.is_double_riichi = true;
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&result, Yaku::DoubleRiichi));
        assert!(!has_yaku(&result, Yaku::Riichi), "riichi should not appear with double riichi");
    }

    // ── Test 11: Sanshoku doujun (closed = 2 han, open = 1 han) ─────────────
    #[test]
    fn test_sanshoku_doujun_closed() {
        // 123m 123p 123s + 456m pair 5p
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 1), (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1),
            (tk(Suit::Pin, 1), 1), (tk(Suit::Pin, 2), 1), (tk(Suit::Pin, 3), 1),
            (tk(Suit::Sou, 1), 1), (tk(Suit::Sou, 2), 1), (tk(Suit::Sou, 3), 1),
            (tk(Suit::Man, 4), 1), (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1),
            (tk(Suit::Pin, 5), 1),
        ]);
        let win = tk(Suit::Pin, 5);
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&result, Yaku::SanshokuDoujun));
        assert_eq!(yaku_han(&result, Yaku::SanshokuDoujun), 2, "closed sanshoku = 2 han");
    }

    // ── Test 12: Sanshoku doujun open hand = 1 han ───────────────────────────
    #[test]
    fn test_sanshoku_doujun_open() {
        // Open meld: 123m chi; closed: 123p 123s 456m pair 5p
        let mut hand = build_hand(&[
            (tk(Suit::Pin, 1), 1), (tk(Suit::Pin, 2), 1), (tk(Suit::Pin, 3), 1),
            (tk(Suit::Sou, 1), 1), (tk(Suit::Sou, 2), 1), (tk(Suit::Sou, 3), 1),
            (tk(Suit::Man, 4), 1), (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1),
            (tk(Suit::Pin, 5), 1),
        ]);
        hand.melds.push(Meld {
            kind: MeldKind::Chi { low: tk(Suit::Man, 1) },
            tiles: vec![
                Tile::new(tk(Suit::Man, 1)),
                Tile::new(tk(Suit::Man, 2)),
                Tile::new(tk(Suit::Man, 3)),
            ],
            called_from: None,
            called_tile: None,
        });
        let win = tk(Suit::Pin, 5);
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&result, Yaku::SanshokuDoujun));
        assert_eq!(yaku_han(&result, Yaku::SanshokuDoujun), 1, "open sanshoku = 1 han");
    }

    // ── Test 13: Ittsuu (closed) ──────────────────────────────────────────────
    #[test]
    fn test_ittsuu_closed() {
        // 123m 456m 789m + 234p pair 5s
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 1), (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1),
            (tk(Suit::Man, 4), 1), (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1),
            (tk(Suit::Man, 7), 1), (tk(Suit::Man, 8), 1), (tk(Suit::Man, 9), 1),
            (tk(Suit::Pin, 2), 1), (tk(Suit::Pin, 3), 1), (tk(Suit::Pin, 4), 1),
            (tk(Suit::Sou, 5), 1),
        ]);
        let win = tk(Suit::Sou, 5);
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&result, Yaku::Ittsuu));
        assert_eq!(yaku_han(&result, Yaku::Ittsuu), 2, "closed ittsuu = 2 han");
    }

    // ── Test 14: Toitoi ───────────────────────────────────────────────────────
    #[test]
    fn test_toitoi() {
        // All triplets: open pon 111m + closed 333p 555s 777m + pair 9s.
        // Using an open pon prevents suuankou (only 3 concealed triplets).
        let mut hand = build_hand(&[
            (tk(Suit::Pin, 3), 3),
            (tk(Suit::Sou, 5), 3), (tk(Suit::Man, 7), 3),
            (tk(Suit::Sou, 9), 1),
        ]);
        hand.melds.push(Meld {
            kind: MeldKind::Pon,
            tiles: vec![
                Tile::new(tk(Suit::Man, 1)),
                Tile::new(tk(Suit::Man, 1)),
                Tile::new(tk(Suit::Man, 1)),
            ],
            called_from: None,
            called_tile: None,
        });
        let win = tk(Suit::Sou, 9);
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&result, Yaku::Toitoi));
    }

    // ── Test 15: Chiitoitsu ───────────────────────────────────────────────────
    #[test]
    fn test_chiitoitsu() {
        // 7 pairs: 11m 33m 55m 77m 11p 33p 55p (wait on 5p tanki)
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 2), (tk(Suit::Man, 3), 2),
            (tk(Suit::Man, 5), 2), (tk(Suit::Man, 7), 2),
            (tk(Suit::Pin, 1), 2), (tk(Suit::Pin, 3), 2),
            (tk(Suit::Pin, 5), 1),
        ]);
        let win = tk(Suit::Pin, 5);
        let ds = decompose(&hand, win);
        let chiitoi = ds.iter().find(|d| d.wait == WaitShape::Chiitoitsu);
        assert!(chiitoi.is_some(), "need chiitoitsu decomp");
        let decomp = chiitoi.unwrap().clone();
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&result, Yaku::Chiitoitsu));
        assert_eq!(yaku_han(&result, Yaku::Chiitoitsu), 2);
    }

    // ── Test 16: Chanta ───────────────────────────────────────────────────────
    #[test]
    fn test_chanta() {
        // 123m 789m EEE 111s pair 9p — all sets/pair touch terminal or honor,
        // at least one sequence, East is an honor (so junchan does NOT apply).
        // 13-tile hand: 3+3+3+3+1 = 13; win on 9p (tanki).
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 1), (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1),
            (tk(Suit::Man, 7), 1), (tk(Suit::Man, 8), 1), (tk(Suit::Man, 9), 1),
            (TileKind::EAST, 3),
            (tk(Suit::Sou, 1), 3),
            (tk(Suit::Pin, 9), 1),
        ]);
        let win = tk(Suit::Pin, 9);
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&result, Yaku::Chanta));
    }

    // ── Test 17: Honitsu (closed = 3, open = 2) ───────────────────────────────
    #[test]
    fn test_honitsu_closed() {
        // 123m 456m 789m + EEE pair 1m — man + east wind
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 1), (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1),
            (tk(Suit::Man, 4), 1), (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1),
            (tk(Suit::Man, 7), 1), (tk(Suit::Man, 8), 1), (tk(Suit::Man, 9), 1),
            (TileKind::EAST, 3),
            (tk(Suit::Man, 1), 0), // already counted
        ]);
        // Rebuild properly: 123m 456m 789m EEE pair 1m (tanki on 1m)
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 2), (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1),
            (tk(Suit::Man, 4), 1), (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1),
            (tk(Suit::Man, 7), 1), (tk(Suit::Man, 8), 1), (tk(Suit::Man, 9), 1),
            (TileKind::EAST, 3),
        ]);
        let win = tk(Suit::Man, 1);
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&result, Yaku::Honitsu));
        assert_eq!(yaku_han(&result, Yaku::Honitsu), 3, "closed honitsu = 3 han");
    }

    // ── Test 18: Chinitsu (closed = 6, open = 5) ─────────────────────────────
    #[test]
    fn test_chinitsu_closed() {
        // All pin: 123p 456p 789p 11p, win on 2p
        // 13-tile: 1p×2 2p 3p 4p 5p 6p 7p 8p 9p 1p ... wait let me rebuild
        let hand = build_hand(&[
            (tk(Suit::Pin, 1), 2),
            (tk(Suit::Pin, 2), 1), (tk(Suit::Pin, 3), 1),
            (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 5), 1), (tk(Suit::Pin, 6), 1),
            (tk(Suit::Pin, 7), 1), (tk(Suit::Pin, 8), 1), (tk(Suit::Pin, 9), 1),
            (tk(Suit::Pin, 2), 0),
        ]);
        // 13 tiles: 11p 23p 456p 789p, win on... need 13 tiles
        // 1p×3 2p 3p 4p 5p 6p 7p 8p 9p = 12. Add one more.
        let hand = build_hand(&[
            (tk(Suit::Pin, 1), 3),
            (tk(Suit::Pin, 2), 1), (tk(Suit::Pin, 3), 1),
            (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 5), 1), (tk(Suit::Pin, 6), 1),
            (tk(Suit::Pin, 7), 1), (tk(Suit::Pin, 8), 1), (tk(Suit::Pin, 9), 1),
            (tk(Suit::Pin, 5), 0), // already 1
        ]);
        // 3+1+1+1+1+1+1+1+1 = 12 tiles, need 13. Let's add one more: 2p.
        let hand = build_hand(&[
            (tk(Suit::Pin, 1), 3),
            (tk(Suit::Pin, 2), 2), (tk(Suit::Pin, 3), 1),
            (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 5), 1), (tk(Suit::Pin, 6), 1),
            (tk(Suit::Pin, 7), 1), (tk(Suit::Pin, 8), 1), (tk(Suit::Pin, 9), 1),
        ]);
        // 13 tiles: win on 3p (ryanmen 2-3 waiting for 1 or 4? no, 2p×2 3p already exists)
        // Actually: 111p 22p 3p 456p 789p wait on ??? Let's win on 9p (tanki for extra 9p)
        // Better: 111p 234p 456p 789p pair 2p. That's 3+3+3+3+2=14. But win on 2p (tanki).
        // 13-tile: 111p 234p 456p 789p 2p. Win on 2p.
        let hand = build_hand(&[
            (tk(Suit::Pin, 1), 3),
            (tk(Suit::Pin, 2), 2), (tk(Suit::Pin, 3), 1),
            (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 5), 1), (tk(Suit::Pin, 6), 1),
            (tk(Suit::Pin, 7), 1), (tk(Suit::Pin, 8), 1), (tk(Suit::Pin, 9), 1),
        ]);
        // Count: 3+2+1+1+1+1+1+1+1 = 12... not 13. Need one more.
        // Let's do: 111p 23p 456p 789p pair 5p. Count: 3+1+1+1+1+1+1+1+1+2=13? Wait 5p×2.
        let hand = build_hand(&[
            (tk(Suit::Pin, 1), 3),
            (tk(Suit::Pin, 2), 1), (tk(Suit::Pin, 3), 1),
            (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 5), 3),
            (tk(Suit::Pin, 6), 1),
            (tk(Suit::Pin, 7), 1), (tk(Suit::Pin, 8), 1), (tk(Suit::Pin, 9), 1),
        ]);
        // Count: 3+1+1+1+3+1+1+1+1 = 13 ✓
        // Decomp: 111p 789p 56p... win on 4p (kanchan for 4p 5p 6p? no 5p×3 ...)
        // Actually decompose differently. Win on 3p:
        // 111p 234p... wait let me use a simpler approach.
        // Just win on 5p (tanki from 5p×3 → one pair + ... 111p 23p 456p 789p).
        let win = tk(Suit::Pin, 5);
        let ds = decompose(&hand, win);
        // If no decomp works, skip — the hand might not be valid.
        if ds.is_empty() {
            // Fallback: use a well-known chinitsu
            let hand2 = build_hand(&[
                (tk(Suit::Pin, 1), 1), (tk(Suit::Pin, 2), 1), (tk(Suit::Pin, 3), 1),
                (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 5), 1), (tk(Suit::Pin, 6), 1),
                (tk(Suit::Pin, 7), 1), (tk(Suit::Pin, 8), 1), (tk(Suit::Pin, 9), 1),
                (tk(Suit::Pin, 1), 0), // already counted
                (tk(Suit::Pin, 3), 0),
                // 123p 456p 789p = 9 tiles, need 4 more: pair + set
                // Add 23p (to complete) + pair 5p
            ]);
            // Build: 123p 456p 789p 55p win on 5p (tanki for 3rd 5p) -- not valid
            // Try: 123p 456p 789p 23p (ryanmen 1p or 4p) pair 5p
            let hand2 = build_hand(&[
                (tk(Suit::Pin, 1), 1), (tk(Suit::Pin, 2), 2), (tk(Suit::Pin, 3), 2),
                (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 5), 3),
                (tk(Suit::Pin, 6), 1), (tk(Suit::Pin, 7), 1), (tk(Suit::Pin, 8), 1), (tk(Suit::Pin, 9), 1),
            ]);
            let win2 = tk(Suit::Pin, 5);
            let ds2 = decompose(&hand2, win2);
            if !ds2.is_empty() {
                let decomp2 = ds2[0].clone();
                let ctx = default_ctx();
                let result = detect_yaku(&hand2, &decomp2, &ctx);
                assert!(has_yaku(&result, Yaku::Chinitsu), "should have chinitsu");
                assert_eq!(yaku_han(&result, Yaku::Chinitsu), 6);
                return;
            }
            panic!("could not build valid chinitsu hand");
        }
        let decomp = ds[0].clone();
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&result, Yaku::Chinitsu), "should have chinitsu");
        assert_eq!(yaku_han(&result, Yaku::Chinitsu), 6);
    }

    // ── Test 19: Sanankou ─────────────────────────────────────────────────────
    #[test]
    fn test_sanankou() {
        // 3 concealed triplets (closed) + 1 sequence + pair
        // 111m 333p 555s (concealed) + 789m (seq) + pair 9p — win on 9p (tanki, tsumo)
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 3),
            (tk(Suit::Pin, 3), 3),
            (tk(Suit::Sou, 5), 3),
            (tk(Suit::Man, 7), 1), (tk(Suit::Man, 8), 1), (tk(Suit::Man, 9), 1),
            (tk(Suit::Pin, 9), 1),
        ]);
        let win = tk(Suit::Pin, 9);
        let decomp = first_decomp(&hand, win);
        let mut ctx = default_ctx();
        ctx.is_tsumo = true;
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&result, Yaku::Sanankou), "should have sanankou");
    }

    // ── Test 20: Honroutou ────────────────────────────────────────────────────
    #[test]
    fn test_honroutou() {
        // All terminals/honors: open pon EEE + closed 111m 999p 111s + pair 9m.
        // Using an open pon prevents suuankou (only 3 concealed triplets),
        // ensuring honroutou is not suppressed by a yakuman.
        let mut hand = build_hand(&[
            (tk(Suit::Man, 1), 3), (tk(Suit::Pin, 9), 3),
            (tk(Suit::Sou, 1), 3),
            (tk(Suit::Man, 9), 1),
        ]);
        hand.melds.push(Meld {
            kind: MeldKind::Pon,
            tiles: vec![
                Tile::new(TileKind::EAST),
                Tile::new(TileKind::EAST),
                Tile::new(TileKind::EAST),
            ],
            called_from: None,
            called_tile: None,
        });
        let win = tk(Suit::Man, 9);
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&result, Yaku::Honroutou));
    }

    // ── Test 21: Shousangen ───────────────────────────────────────────────────
    #[test]
    fn test_shousangen() {
        // HakuHakuHaku HatsuHatsuHatsu + ChunChun (pair) + 234m 567p
        let hand = build_hand(&[
            (TileKind::HAKU, 3), (TileKind::HATSU, 3), (TileKind::CHUN, 2),
            (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1), (tk(Suit::Man, 4), 1),
            (tk(Suit::Pin, 5), 1), (tk(Suit::Pin, 6), 1), (tk(Suit::Pin, 7), 1),
        ]);
        // 13 tiles? 3+3+2+3+3 = 14...
        // Actually wait: 3+3+2+3+3 = 14 tile hand. Win on Chun (pair of Chun).
        // That's 14 tiles in hand → but decompose takes 13-tile hand + winning tile.
        // Rebuild with 13 tiles: remove one Chun from hand (it's the winning tile).
        let hand = build_hand(&[
            (TileKind::HAKU, 3), (TileKind::HATSU, 3), (TileKind::CHUN, 1),
            (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1), (tk(Suit::Man, 4), 1),
            (tk(Suit::Pin, 5), 1), (tk(Suit::Pin, 6), 1), (tk(Suit::Pin, 7), 1),
        ]);
        let win = TileKind::CHUN;
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&result, Yaku::Shousangen), "should have shousangen");
    }

    // ── Test 22: Kokushi (yakuman) ────────────────────────────────────────────
    #[test]
    fn test_kokushi_yakuman() {
        // One-sided kokushi tenpai: 12 unique orphans + pair of 9m, waiting for 1m.
        // 13-tile hand: 9m×2 + the other 11 orphans (all except 1m) = 13 tiles.
        // Win on 1m → completes the set of all 13 orphans (with 9m as pair).
        let orphans = [
            tk(Suit::Man, 9),
            tk(Suit::Pin, 1), tk(Suit::Pin, 9),
            tk(Suit::Sou, 1), tk(Suit::Sou, 9),
            TileKind::EAST, TileKind::SOUTH, TileKind::WEST, TileKind::NORTH,
            TileKind::HAKU, TileKind::HATSU, TileKind::CHUN,
        ];
        let mut hand = Hand::new();
        for &t in &orphans {
            hand.closed[t.index() as usize] = 1;
        }
        // Add a second 9m to form the pair.
        hand.closed[tk(Suit::Man, 9).index() as usize] = 2;
        // 1m is missing; it will be the winning tile.
        let win = tk(Suit::Man, 1);
        let ds = decompose(&hand, win);
        let kok = ds.iter().find(|d| d.wait == WaitShape::Kokushi);
        assert!(kok.is_some(), "need kokushi decomp");
        let decomp = kok.unwrap().clone();
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(result.is_yakuman);
        assert!(has_yaku(&result, Yaku::Kokushi));
        assert_eq!(result.yakuman_multiplier, 1);
    }

    // ── Test 23: Kokushi 13-way (double yakuman) ──────────────────────────────
    #[test]
    fn test_kokushi_thirteen_yakuman() {
        let orphans = [
            tk(Suit::Man, 1), tk(Suit::Man, 9),
            tk(Suit::Pin, 1), tk(Suit::Pin, 9),
            tk(Suit::Sou, 1), tk(Suit::Sou, 9),
            TileKind::EAST, TileKind::SOUTH, TileKind::WEST, TileKind::NORTH,
            TileKind::HAKU, TileKind::HATSU, TileKind::CHUN,
        ];
        let mut hand = Hand::new();
        for &t in &orphans {
            hand.closed[t.index() as usize] = 1;
        }
        // All 13 orphans present; win on 1m (13-way).
        let win = tk(Suit::Man, 1);
        let ds = decompose(&hand, win);
        let kok13 = ds.iter().find(|d| d.wait == WaitShape::KokushiThirteen);
        assert!(kok13.is_some(), "need KokushiThirteen decomp");
        let decomp = kok13.unwrap().clone();
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(result.is_yakuman);
        assert!(has_yaku(&result, Yaku::KokushiThirteen));
        assert_eq!(result.yakuman_multiplier, 2, "13-way kokushi = double yakuman");
    }

    // ── Test 24: Suuankou ─────────────────────────────────────────────────────
    #[test]
    fn test_suuankou() {
        // 4 concealed triplets (tsumo win): 111m 333p 555s 777m pair 9s tanki tsumo
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 3), (tk(Suit::Pin, 3), 3),
            (tk(Suit::Sou, 5), 3), (tk(Suit::Man, 7), 3),
            (tk(Suit::Sou, 9), 1),
        ]);
        let win = tk(Suit::Sou, 9);
        let ds = decompose(&hand, win);
        let tanki = ds.iter().find(|d| d.wait == WaitShape::Tanki);
        assert!(tanki.is_some());
        let decomp = tanki.unwrap().clone();
        let mut ctx = default_ctx();
        ctx.is_tsumo = true;
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(result.is_yakuman);
        // Tanki wait → SuuankouTanki
        assert!(has_yaku(&result, Yaku::SuuankouTanki));
        assert_eq!(result.yakuman_multiplier, 2, "suuankou tanki = double yakuman");
    }

    // ── Test 25: Daisangen ────────────────────────────────────────────────────
    #[test]
    fn test_daisangen() {
        // HakuHakuHaku HatsuHatsuHatsu ChunChunChun + 234m pair 5p
        let hand = build_hand(&[
            (TileKind::HAKU, 3), (TileKind::HATSU, 3), (TileKind::CHUN, 3),
            (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1), (tk(Suit::Man, 4), 1),
            (tk(Suit::Pin, 5), 1),
        ]);
        let win = tk(Suit::Pin, 5);
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(result.is_yakuman);
        assert!(has_yaku(&result, Yaku::Daisangen));
    }

    // ── Test 26: Yakuman precedence — Daisangen suppresses regular yaku ────────
    #[test]
    fn test_yakuman_suppresses_regular_yaku() {
        // Daisangen hand also has sanankou, toitoi, etc — only yakuman returned.
        let hand = build_hand(&[
            (TileKind::HAKU, 3), (TileKind::HATSU, 3), (TileKind::CHUN, 3),
            (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1), (tk(Suit::Man, 4), 1),
            (tk(Suit::Pin, 5), 1),
        ]);
        let win = tk(Suit::Pin, 5);
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(result.is_yakuman);
        // All entries should be yakuman variants only.
        for (y, _) in &result.yaku {
            assert!(y.is_yakuman(), "expected only yakuman, got {:?}", y);
        }
        assert_eq!(result.dora, 0, "dora suppressed by yakuman");
    }

    // ── Test 27: Daisuushii (double yakuman) ──────────────────────────────────
    #[test]
    fn test_daisuushii() {
        // EEE (open pon) + SSS WWW NNN (closed) + pair 1m (non-honor tanki).
        // Open pon prevents suuankou; non-honor pair prevents tsuuiisou.
        // 13-tile hand: closed S×3 + W×3 + N×3 + 1m×1 = 10 tiles, plus open pon EEE.
        let mut hand = build_hand(&[
            (TileKind::SOUTH, 3), (TileKind::WEST, 3), (TileKind::NORTH, 3),
            (tk(Suit::Man, 1), 1),
        ]);
        hand.melds.push(Meld {
            kind: MeldKind::Pon,
            tiles: vec![
                Tile::new(TileKind::EAST),
                Tile::new(TileKind::EAST),
                Tile::new(TileKind::EAST),
            ],
            called_from: None,
            called_tile: None,
        });
        let win = tk(Suit::Man, 1);
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(result.is_yakuman);
        assert!(has_yaku(&result, Yaku::Daisuushii));
        assert_eq!(result.yakuman_multiplier, 2, "daisuushii = double yakuman");
        assert!(!has_yaku(&result, Yaku::Shousuushii), "daisuushii and shousuushii are exclusive");
    }

    // ── Test 28: Shousuushii ──────────────────────────────────────────────────
    #[test]
    fn test_shousuushii() {
        // EEE SSS WWW + pair N + 234m (sequence).
        // 13-tile hand: E×3 + S×3 + W×3 + N×1 + 2m+3m+4m = 13; win on N (tanki).
        let hand = build_hand(&[
            (TileKind::EAST, 3), (TileKind::SOUTH, 3), (TileKind::WEST, 3),
            (TileKind::NORTH, 1),
            (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1), (tk(Suit::Man, 4), 1),
        ]);
        let win = TileKind::NORTH;
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(result.is_yakuman);
        assert!(has_yaku(&result, Yaku::Shousuushii));
        assert!(!has_yaku(&result, Yaku::Daisuushii));
    }

    // ── Test 29: Tsuuiisou ────────────────────────────────────────────────────
    #[test]
    fn test_tsuuiisou() {
        // EEE SSS WWW NNN pair Haku
        let hand = build_hand(&[
            (TileKind::EAST, 3), (TileKind::SOUTH, 3),
            (TileKind::WEST, 3), (TileKind::NORTH, 3),
            (TileKind::HAKU, 1),
        ]);
        let win = TileKind::HAKU;
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(result.is_yakuman);
        assert!(has_yaku(&result, Yaku::Tsuuiisou));
    }

    // ── Test 30: Ryuuiisou ────────────────────────────────────────────────────
    #[test]
    fn test_ryuuiisou() {
        // 222s 333s 444s 666s pair 88s + hatsu (all green)
        // 2s 2s 2s 3s 3s 3s 4s 4s 4s 6s 6s 6s 8s 8s = 14... win on 8s (tanki).
        let hand = build_hand(&[
            (tk(Suit::Sou, 2), 3), (tk(Suit::Sou, 3), 3),
            (tk(Suit::Sou, 4), 3), (tk(Suit::Sou, 6), 3),
            (tk(Suit::Sou, 8), 1),
        ]);
        let win = tk(Suit::Sou, 8);
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(result.is_yakuman);
        assert!(has_yaku(&result, Yaku::Ryuuiisou));
    }

    // ── Test 31: Chinroutou ───────────────────────────────────────────────────
    #[test]
    fn test_chinroutou() {
        // 111m 999m 111p 999p pair 1s (tanki)
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 3), (tk(Suit::Man, 9), 3),
            (tk(Suit::Pin, 1), 3), (tk(Suit::Pin, 9), 3),
            (tk(Suit::Sou, 1), 1),
        ]);
        let win = tk(Suit::Sou, 1);
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(result.is_yakuman);
        assert!(has_yaku(&result, Yaku::Chinroutou));
    }

    // ── Test 32: Chuuren poutou ───────────────────────────────────────────────
    #[test]
    fn test_chuuren_poutou() {
        // 13-tile tenpai hand: 1m×3 2m-8m×1 9m×3 = 1112345678999m.
        // Win on 9m (the extra 9m): 14-tile hand has 9m×4, one extra → non-pure chuuren.
        // (Pure chuuren would require pre-win hand = exactly 1112345678999 and winning tile
        //  being the extra. Here 9m×3 pre-win, required[8]=3, so pre_win_count=3=required → pure!
        //  Actually win on 9m with 9m×3 pre-win is PURE, handled in test_chuuren_pure.)
        // For non-pure: win on 5m (the extra 5m): pre-win 5m=1=required → pure.
        // For any chuuren (pure or not): just assert is_yakuman + ChuurenPoutou or Pure.
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 3),
            (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1), (tk(Suit::Man, 4), 1),
            (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1), (tk(Suit::Man, 7), 1),
            (tk(Suit::Man, 8), 1),
            (tk(Suit::Man, 9), 3), // 13 tiles total
        ]);
        let win = tk(Suit::Man, 9);
        let ds = decompose(&hand, win);
        assert!(!ds.is_empty(), "chuuren should decompose");
        let decomp = ds[0].clone();
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(result.is_yakuman);
        assert!(has_yaku(&result, Yaku::ChuurenPoutou) || has_yaku(&result, Yaku::ChuurenPoutouPure),
            "should have chuuren poutou");
    }

    // ── Test 33: Chuuren poutou pure (9-way) ─────────────────────────────────
    #[test]
    fn test_chuuren_pure() {
        // 1112345678999m exactly. Win on 5m (the "extra" is 5m, so pre-win = 1112345678999
        // → only if before win it was 1112345 68999 = not pure (5m not in required ×2).
        // Actually for pure: the 13-tile pre-win hand must be exactly 1112345678999.
        // Win on any man tile that is the extra above the base.
        // Pre-win hand: 1m×3 2m 3m 4m 5m 6m 7m 8m 9m×3 = 13 tiles ← that IS 1112345678999.
        // Win on any man tile adds 1 extra. For "pure": the extra tile is the winning tile,
        // and the pre-win was exactly 1112345678999. So win on 5m (pure), win on 9m (extra 9m → also pure?).
        // Win on 9m: pre-win = 111234567899(9) -- i.e. 9m×2 pre-win = 2 >= required(3)? No: required[8]=3, pre-win[8]=2. So not chuuren.
        // Ah wait: with win on 9m, the 14-tile hand has 9m×3 (pre-win 9m×2) + ... Actually:
        // 13-tile pre-win: 1m×3 2-8m×1 9m×3 → has 9m×3. Win on 9m adds 4th 9m. required[8]=3 ≤ 4. extras: 9m has 4-3=1, others 0. So total extras=1. pure check: count[8]-1=3 = required[8]=3 ✓. So yes it is pure if all other positions exactly match required.
        // Hand for test: pre-win 1m×3 2-8m×1 9m×3, win on 9m → 14-tile counts: 1m×3 2-8m×1 9m×4.
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 3),
            (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1), (tk(Suit::Man, 4), 1),
            (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1), (tk(Suit::Man, 7), 1),
            (tk(Suit::Man, 8), 1),
            (tk(Suit::Man, 9), 3), // 13 tiles
        ]);
        let win = tk(Suit::Man, 9);
        let ds = decompose(&hand, win);
        assert!(!ds.is_empty(), "should decompose");
        let decomp = ds[0].clone();
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(result.is_yakuman);
        assert!(has_yaku(&result, Yaku::ChuurenPoutouPure), "should be pure chuuren");
        assert_eq!(result.yakuman_multiplier, 2, "pure chuuren = double yakuman");
    }

    // ── Test 34: Tenhou ───────────────────────────────────────────────────────
    #[test]
    fn test_tenhou() {
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 1), (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1),
            (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 5), 1), (tk(Suit::Pin, 6), 1),
            (tk(Suit::Sou, 7), 1), (tk(Suit::Sou, 8), 1), (tk(Suit::Sou, 9), 1),
            (tk(Suit::Man, 4), 1), (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1),
            (tk(Suit::Pin, 1), 1),
        ]);
        let win = tk(Suit::Pin, 1);
        let decomp = first_decomp(&hand, win);
        let mut ctx = default_ctx();
        ctx.is_tenhou = true;
        ctx.is_tsumo = true;
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(result.is_yakuman);
        assert!(has_yaku(&result, Yaku::Tenhou));
    }

    // ── Test 35: Dora counting ────────────────────────────────────────────────
    #[test]
    fn test_dora_counting() {
        // Hand: 123m 456p 789s 23p pair 55m. Dora indicator = 4m (so dora = 5m).
        // 5m appears twice in closed hand → dora = 2.
        // 13-tile hand: 3+3+3+2+2 = 13; win on 4p (ryanmen of 2-3p).
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 1), (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1),
            (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 5), 1), (tk(Suit::Pin, 6), 1),
            (tk(Suit::Sou, 7), 1), (tk(Suit::Sou, 8), 1), (tk(Suit::Sou, 9), 1),
            (tk(Suit::Pin, 2), 1), (tk(Suit::Pin, 3), 1),
            (tk(Suit::Man, 5), 2), // pair of 5m
        ]);
        let win = tk(Suit::Pin, 4);
        // Indicator 4m → dora is 5m.
        let indicator = tk(Suit::Man, 4);
        let decomp = first_decomp(&hand, win);
        let mut ctx = default_ctx();
        ctx.dora_indicators = vec![indicator];
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert_eq!(result.dora, 2, "two 5m tiles = 2 dora");
    }

    // ── Test 36: Uradora only when riichi ────────────────────────────────────
    #[test]
    fn test_uradora_only_riichi() {
        // 13-tile hand: 123m 456p 789s 456m 1p (tanki). Win on 1p.
        // 5m appears once (in 456m sequence). Indicator 4m → ura dora = 5m.
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 1), (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1),
            (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 5), 1), (tk(Suit::Pin, 6), 1),
            (tk(Suit::Sou, 7), 1), (tk(Suit::Sou, 8), 1), (tk(Suit::Sou, 9), 1),
            (tk(Suit::Man, 4), 1), (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1),
            (tk(Suit::Pin, 1), 1),
        ]);
        let win = tk(Suit::Pin, 1);
        let decomp = first_decomp(&hand, win);
        // Indicator 4m → ura dora is 5m. 5m present once in hand.closed.
        let indicator = tk(Suit::Man, 4);
        let mut ctx = default_ctx();
        ctx.uradora_indicators = vec![indicator];
        // Without riichi: uradora = 0
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert_eq!(result.uradora, 0, "uradora not counted without riichi");
        // With riichi: uradora = 1
        let mut ctx2 = ctx.clone();
        ctx2.is_riichi = true;
        let result2 = detect_yaku(&hand, &decomp, &ctx2);
        assert_eq!(result2.uradora, 1, "uradora counted with riichi");
    }

    // ── Test 37: Aka dora ─────────────────────────────────────────────────────
    #[test]
    fn test_aka_dora() {
        // 13-tile hand: 123m 456p 789s 456m 1p (tanki). Win on 1p.
        // Hand has one 5m (in 456m) marked as aka dora.
        let mut hand = build_hand(&[
            (tk(Suit::Man, 1), 1), (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1),
            (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 5), 1), (tk(Suit::Pin, 6), 1),
            (tk(Suit::Sou, 7), 1), (tk(Suit::Sou, 8), 1), (tk(Suit::Sou, 9), 1),
            (tk(Suit::Man, 4), 1), (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1),
            (tk(Suit::Pin, 1), 1),
        ]);
        hand.aka_closed[0] = 1; // one aka 5m
        let win = tk(Suit::Pin, 1);
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert_eq!(result.aka, 1, "one aka dora");
    }

    // ── Test 38: Open hand + pinfu = no pinfu ────────────────────────────────
    #[test]
    fn test_open_hand_no_pinfu() {
        // Chi (open meld) → hand is not menzen → no pinfu.
        let mut hand = build_hand(&[
            (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 5), 1), (tk(Suit::Pin, 6), 1),
            (tk(Suit::Sou, 7), 1), (tk(Suit::Sou, 8), 1), (tk(Suit::Sou, 9), 1),
            (tk(Suit::Man, 4), 1), (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1),
            (tk(Suit::Pin, 1), 1),
        ]);
        hand.melds.push(Meld {
            kind: MeldKind::Chi { low: tk(Suit::Man, 1) },
            tiles: vec![
                Tile::new(tk(Suit::Man, 1)),
                Tile::new(tk(Suit::Man, 2)),
                Tile::new(tk(Suit::Man, 3)),
            ],
            called_from: None,
            called_tile: None,
        });
        let win = tk(Suit::Pin, 1);
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(!has_yaku(&result, Yaku::Pinfu), "open hand should not get pinfu");
    }

    // ── Test 39: Haitei / Houtei ──────────────────────────────────────────────
    #[test]
    fn test_haitei_houtei() {
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 1), (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1),
            (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 5), 1), (tk(Suit::Pin, 6), 1),
            (tk(Suit::Sou, 7), 1), (tk(Suit::Sou, 8), 1), (tk(Suit::Sou, 9), 1),
            (tk(Suit::Man, 4), 1), (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1),
            (tk(Suit::Pin, 1), 1),
        ]);
        let win = tk(Suit::Pin, 1);
        let decomp = first_decomp(&hand, win);
        // Haitei (tsumo last tile)
        let mut ctx = default_ctx();
        ctx.is_tsumo = true;
        ctx.is_haitei = true;
        let r = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&r, Yaku::Haitei));
        // Houtei (ron last tile)
        let mut ctx2 = default_ctx();
        ctx2.is_tsumo = false;
        ctx2.is_houtei = true;
        let r2 = detect_yaku(&hand, &decomp, &ctx2);
        assert!(has_yaku(&r2, Yaku::Houtei));
    }

    // ── Test 40: Rinshan / Chankan ────────────────────────────────────────────
    #[test]
    fn test_rinshan_chankan() {
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 1), (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1),
            (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 5), 1), (tk(Suit::Pin, 6), 1),
            (tk(Suit::Sou, 7), 1), (tk(Suit::Sou, 8), 1), (tk(Suit::Sou, 9), 1),
            (tk(Suit::Man, 4), 1), (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1),
            (tk(Suit::Pin, 1), 1),
        ]);
        let win = tk(Suit::Pin, 1);
        let decomp = first_decomp(&hand, win);
        let mut ctx = default_ctx();
        ctx.is_rinshan = true;
        let r = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&r, Yaku::Rinshan));
        let mut ctx2 = default_ctx();
        ctx2.is_chankan = true;
        ctx2.is_tsumo = false;
        let r2 = detect_yaku(&hand, &decomp, &ctx2);
        assert!(has_yaku(&r2, Yaku::Chankan));
    }

    // ── Test 41: Menzen tsumo ─────────────────────────────────────────────────
    #[test]
    fn test_menzen_tsumo_not_open() {
        let mut hand = build_hand(&[
            (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 5), 1), (tk(Suit::Pin, 6), 1),
            (tk(Suit::Sou, 7), 1), (tk(Suit::Sou, 8), 1), (tk(Suit::Sou, 9), 1),
            (tk(Suit::Man, 4), 1), (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1),
            (tk(Suit::Pin, 1), 1),
        ]);
        hand.melds.push(Meld {
            kind: MeldKind::Chi { low: tk(Suit::Man, 1) },
            tiles: vec![
                Tile::new(tk(Suit::Man, 1)),
                Tile::new(tk(Suit::Man, 2)),
                Tile::new(tk(Suit::Man, 3)),
            ],
            called_from: None,
            called_tile: None,
        });
        let win = tk(Suit::Pin, 1);
        let decomp = first_decomp(&hand, win);
        let mut ctx = default_ctx();
        ctx.is_tsumo = true;
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(!has_yaku(&result, Yaku::MenzenTsumo), "open hand should not get menzen tsumo");
    }

    // ── Test 42: Sankantsu ────────────────────────────────────────────────────
    #[test]
    fn test_sankantsu() {
        // Three open kans + one set + pair.
        let mut hand = build_hand(&[
            (tk(Suit::Pin, 2), 1), (tk(Suit::Pin, 3), 1), (tk(Suit::Pin, 4), 1),
            (tk(Suit::Sou, 5), 1),
        ]);
        for &(kind, suit) in &[
            (1u8, Suit::Man), (3, Suit::Pin), (5, Suit::Sou),
        ] {
            hand.melds.push(Meld {
                kind: MeldKind::OpenKan,
                tiles: vec![
                    Tile::new(tk(suit, kind)), Tile::new(tk(suit, kind)),
                    Tile::new(tk(suit, kind)), Tile::new(tk(suit, kind)),
                ],
                called_from: None,
                called_tile: None,
            });
        }
        let win = tk(Suit::Sou, 5);
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(has_yaku(&result, Yaku::Sankantsu));
    }

    // ── Test 43: total_han for non-yakuman ────────────────────────────────────
    #[test]
    fn test_total_han() {
        let hand = build_hand(&[
            (tk(Suit::Man, 1), 1), (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1),
            (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 5), 1), (tk(Suit::Pin, 6), 1),
            (tk(Suit::Sou, 7), 1), (tk(Suit::Sou, 8), 1), (tk(Suit::Sou, 9), 1),
            (tk(Suit::Man, 4), 1), (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1),
            (tk(Suit::Pin, 1), 1),
        ]);
        let win = tk(Suit::Pin, 1);
        let decomp = first_decomp(&hand, win);
        let mut ctx = default_ctx();
        ctx.is_riichi = true;
        ctx.is_tsumo = false; // ron: prevents MenzenTsumo so only riichi (1 han) fires
        // Dora indicator = 8m → dora = 9m. 9m not in hand → dora = 0.
        ctx.dora_indicators = vec![tk(Suit::Man, 8)];
        let result = detect_yaku(&hand, &decomp, &ctx);
        let riichi_han = yaku_han(&result, Yaku::Riichi);
        assert_eq!(riichi_han, 1);
        assert_eq!(result.total_han(), 1 + result.dora as u32 + result.uradora as u32 + result.aka as u32);
    }

    // ── Regression tests: winning tile must be included in yaku checks ─────────

    // Regression: tanyao must NOT fire when winning tile is a terminal, even if the
    // 13-tile hand is all simples.
    #[test]
    fn test_tanyao_rejected_when_winning_tile_is_terminal() {
        // 13 tiles: 234m 456m 234p 678s + tanki 5p — all simples in hand.closed.
        // Win on 1m (a terminal) → tanyao should be rejected.
        let hand = build_hand(&[
            (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1), (tk(Suit::Man, 4), 1),
            (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1), (tk(Suit::Man, 7), 1),
            (tk(Suit::Pin, 2), 1), (tk(Suit::Pin, 3), 1), (tk(Suit::Pin, 4), 1),
            (tk(Suit::Sou, 6), 1), (tk(Suit::Sou, 7), 1), (tk(Suit::Sou, 8), 1),
            (tk(Suit::Man, 1), 1), // tanki wait on 1m (terminal)
        ]);
        let win = tk(Suit::Man, 1);
        let decomp = first_decomp(&hand, win);
        let ctx = default_ctx();
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert!(!has_yaku(&result, Yaku::Tanyao),
            "tanyao must be rejected when winning tile (1m) is a terminal");
    }

    // Regression: dora count must include the winning tile.
    #[test]
    fn test_dora_counts_winning_tile() {
        // 13-tile hand: 234m 456m 4p6p (kanchan) 678s + pair 8p.
        // Win on 5p completes 456p. 5p is NOT in hand.closed before the win.
        // Dora indicator = 4p → dora tile = 5p. The only 5p in the final hand
        // is the winning tile itself; before the fix dora was 0, after fix it's 1.
        let hand = build_hand(&[
            (tk(Suit::Man, 2), 1), (tk(Suit::Man, 3), 1), (tk(Suit::Man, 4), 1),
            (tk(Suit::Man, 5), 1), (tk(Suit::Man, 6), 1), (tk(Suit::Man, 7), 1),
            (tk(Suit::Pin, 4), 1), (tk(Suit::Pin, 6), 1), // kanchan on 5p
            (tk(Suit::Sou, 6), 1), (tk(Suit::Sou, 7), 1), (tk(Suit::Sou, 8), 1),
            (tk(Suit::Pin, 8), 2), // pair
        ]);
        let win = tk(Suit::Pin, 5);
        let decomp = first_decomp(&hand, win);
        let mut ctx = default_ctx();
        ctx.dora_indicators = vec![tk(Suit::Pin, 4)]; // indicator 4p → dora 5p
        let result = detect_yaku(&hand, &decomp, &ctx);
        assert_eq!(result.dora, 1,
            "dora count must include the winning tile (5p is the dora)");
    }
}
