//! Han + fu → points + payment splits.
//!
//! Design notes:
//! - Kiriage mangan (rounding up 3han70fu or 4han30fu) is NOT applied.
//!   Only strict calculation is used: base_points = fu * 2^(han+2), capped at 2000 for mangan.
//! - All per-player payments are rounded UP to the nearest 100 independently.
//! - Honba adds 300 per stick to the ronner's payment (ron) or 100 per stick from each
//!   non-winner (tsumo).
//! - Riichi sticks (1000 each) go entirely to the winner.

// ── Public types ──────────────────────────────────────────────────────────────

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum ScoreCategory {
    BelowMangan,
    Mangan,
    Haneman,
    Baiman,
    Sanbaiman,
    Yakuman,
}

#[derive(Clone, Debug)]
pub struct Payment {
    /// Points each non-dealer pays (tsumo) or paid by the ronner.
    pub from_non_dealer: i32,
    /// Points the dealer pays on tsumo (equals from_non_dealer on ron since there's one payer).
    pub from_dealer: i32,
    /// Total points the winner gains (all payments + riichi-stick pot).
    pub winner_gains: i32,
    pub category: ScoreCategory,
}

// ── Public API ────────────────────────────────────────────────────────────────

/// Compute the (base_points, category) pair before applying seat multipliers.
///
/// base_points is already capped at mangan/haneman/baiman/sanbaiman/yakuman levels.
pub fn base_points(han: u32, fu: u32) -> (i32, ScoreCategory) {
    // Raw calculation: fu * 2^(han+2)
    let raw: i32 = if han >= 13 {
        8000
    } else {
        // Clamp to avoid overflow; max sensible is 13 han × 130 fu ≈ large
        (fu as i64 * (1i64 << (han + 2))).min(i32::MAX as i64) as i32
    };

    // Apply caps in ascending order.
    if han >= 13 {
        return (8000, ScoreCategory::Yakuman);
    }
    if han >= 11 {
        return (6000, ScoreCategory::Sanbaiman);
    }
    if han >= 8 {
        return (4000, ScoreCategory::Baiman);
    }
    if han >= 6 {
        return (3000, ScoreCategory::Haneman);
    }
    if han == 5 || raw >= 2000 {
        return (2000, ScoreCategory::Mangan);
    }
    (raw, ScoreCategory::BelowMangan)
}

/// Ron payment from a non-dealer winner.
/// Single payer pays `base * 4`, rounded up to 100.
pub fn payments_ron(
    han: u32,
    fu: u32,
    dealer_winner: bool,
    honba: u32,
    riichi_sticks: u32,
) -> Payment {
    let (base, category) = base_points(han, fu);
    let multiplier = if dealer_winner { 6 } else { 4 };
    let raw_payment = base * multiplier;
    let player_payment = round_up_100(raw_payment);
    let honba_bonus = 300 * honba as i32;
    let riichi_bonus = 1000 * riichi_sticks as i32;

    Payment {
        from_non_dealer: player_payment,
        from_dealer: player_payment, // ron: single payer, field is same
        winner_gains: player_payment + honba_bonus + riichi_bonus,
        category,
    }
}

/// Tsumo payment splits.
///
/// Non-dealer winner: dealer pays `base*2`, each other non-dealer pays `base*1`.
/// Dealer winner: each of the 3 non-dealers pays `base*2`.
pub fn payments_tsumo(
    han: u32,
    fu: u32,
    dealer_winner: bool,
    honba: u32,
    riichi_sticks: u32,
) -> Payment {
    let (base, category) = base_points(han, fu);
    let honba_bonus = 100 * honba as i32; // per non-winner player
    let riichi_bonus = 1000 * riichi_sticks as i32;

    if dealer_winner {
        // Each of 3 non-dealers pays base*2, rounded up independently.
        let each = round_up_100(base * 2);
        let total = each * 3 + honba_bonus * 3 + riichi_bonus;
        Payment {
            from_non_dealer: each,
            from_dealer: 0,
            winner_gains: total,
            category,
        }
    } else {
        // Dealer pays base*2; each other non-dealer pays base*1.
        let dealer_pay = round_up_100(base * 2);
        let non_dealer_pay = round_up_100(base);
        // 3 other players: 1 dealer + 2 non-dealers.
        let total = dealer_pay + non_dealer_pay * 2 + honba_bonus * 3 + riichi_bonus;
        Payment {
            from_non_dealer: non_dealer_pay,
            from_dealer: dealer_pay,
            winner_gains: total,
            category,
        }
    }
}

/// Yakuman ron. Base is 8000 × multiplier per seat.
pub fn payments_yakuman_ron(
    multiplier: u32,
    dealer_winner: bool,
    honba: u32,
    riichi_sticks: u32,
) -> Payment {
    let base = 8000i32 * multiplier as i32;
    let seat_mult = if dealer_winner { 6 } else { 4 };
    let payment = round_up_100(base * seat_mult);
    let honba_bonus = 300 * honba as i32;
    let riichi_bonus = 1000 * riichi_sticks as i32;
    Payment {
        from_non_dealer: payment,
        from_dealer: payment,
        winner_gains: payment + honba_bonus + riichi_bonus,
        category: ScoreCategory::Yakuman,
    }
}

/// Yakuman tsumo. Each payer pays 8000×multiplier at the appropriate rate.
pub fn payments_yakuman_tsumo(
    multiplier: u32,
    dealer_winner: bool,
    honba: u32,
    riichi_sticks: u32,
) -> Payment {
    let base = 8000i32 * multiplier as i32;
    let honba_bonus = 100 * honba as i32;
    let riichi_bonus = 1000 * riichi_sticks as i32;

    if dealer_winner {
        let each = round_up_100(base * 2);
        let total = each * 3 + honba_bonus * 3 + riichi_bonus;
        Payment {
            from_non_dealer: each,
            from_dealer: 0,
            winner_gains: total,
            category: ScoreCategory::Yakuman,
        }
    } else {
        let dealer_pay = round_up_100(base * 2);
        let non_dealer_pay = round_up_100(base);
        let total = dealer_pay + non_dealer_pay * 2 + honba_bonus * 3 + riichi_bonus;
        Payment {
            from_non_dealer: non_dealer_pay,
            from_dealer: dealer_pay,
            winner_gains: total,
            category: ScoreCategory::Yakuman,
        }
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Round `n` up to the nearest multiple of 100.
fn round_up_100(n: i32) -> i32 {
    ((n + 99) / 100) * 100
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    // ── base_points ───────────────────────────────────────────────────────────

    #[test]
    fn base_3han_30fu() {
        // 30 * 2^5 = 30 * 32 = 960 → BelowMangan
        let (bp, cat) = base_points(3, 30);
        assert_eq!(bp, 960);
        assert_eq!(cat, ScoreCategory::BelowMangan);
    }

    #[test]
    fn base_4han_40fu_mangan() {
        // 40 * 2^6 = 40 * 64 = 2560 > 2000 → Mangan (2000)
        let (bp, cat) = base_points(4, 40);
        assert_eq!(bp, 2000);
        assert_eq!(cat, ScoreCategory::Mangan);
    }

    #[test]
    fn base_3han_70fu_mangan() {
        // 70 * 2^5 = 70 * 32 = 2240 > 2000 → Mangan (2000)
        let (bp, cat) = base_points(3, 70);
        assert_eq!(bp, 2000);
        assert_eq!(cat, ScoreCategory::Mangan);
    }

    #[test]
    fn base_5han_mangan() {
        let (bp, cat) = base_points(5, 30);
        assert_eq!(bp, 2000);
        assert_eq!(cat, ScoreCategory::Mangan);
    }

    #[test]
    fn base_6han_haneman() {
        let (bp, cat) = base_points(6, 30);
        assert_eq!(bp, 3000);
        assert_eq!(cat, ScoreCategory::Haneman);
    }

    #[test]
    fn base_7han_haneman() {
        let (bp, cat) = base_points(7, 30);
        assert_eq!(bp, 3000);
        assert_eq!(cat, ScoreCategory::Haneman);
    }

    #[test]
    fn base_8han_baiman() {
        let (bp, cat) = base_points(8, 30);
        assert_eq!(bp, 4000);
        assert_eq!(cat, ScoreCategory::Baiman);
    }

    #[test]
    fn base_11han_sanbaiman() {
        let (bp, cat) = base_points(11, 30);
        assert_eq!(bp, 6000);
        assert_eq!(cat, ScoreCategory::Sanbaiman);
    }

    #[test]
    fn base_13han_yakuman() {
        let (bp, cat) = base_points(13, 30);
        assert_eq!(bp, 8000);
        assert_eq!(cat, ScoreCategory::Yakuman);
    }

    // ── Standard reference hands ───────────────────────────────────────────────

    #[test]
    fn ref_3han_30fu_non_dealer_ron() {
        // 3han 30fu non-dealer ron = 3900.
        let p = payments_ron(3, 30, false, 0, 0);
        assert_eq!(p.winner_gains, 3900);
        assert_eq!(p.from_non_dealer, 3900);
    }

    #[test]
    fn ref_3han_30fu_dealer_ron() {
        // 3han 30fu dealer ron = 5800.
        // base = 960; dealer ron = 960*6 = 5760 → 5800.
        let p = payments_ron(3, 30, true, 0, 0);
        assert_eq!(p.winner_gains, 5800);
    }

    #[test]
    fn mangan_non_dealer_ron() {
        // Mangan non-dealer ron = 8000.
        let p = payments_ron(5, 30, false, 0, 0);
        assert_eq!(p.winner_gains, 8000);
    }

    #[test]
    fn mangan_dealer_ron() {
        // Mangan dealer ron = 12000.
        let p = payments_ron(5, 30, true, 0, 0);
        assert_eq!(p.winner_gains, 12000);
    }

    // ── Tsumo splits ──────────────────────────────────────────────────────────

    #[test]
    fn tsumo_non_dealer_splits_sum_to_total() {
        // 3han 30fu non-dealer tsumo.
        let p = payments_tsumo(3, 30, false, 0, 0);
        let sum = p.from_dealer + p.from_non_dealer * 2;
        assert_eq!(sum, p.winner_gains);
    }

    #[test]
    fn tsumo_dealer_splits_sum_to_total() {
        // 3han 30fu dealer tsumo.
        let p = payments_tsumo(3, 30, true, 0, 0);
        let sum = p.from_non_dealer * 3;
        assert_eq!(sum, p.winner_gains);
    }

    #[test]
    fn mangan_non_dealer_tsumo() {
        // Mangan non-dealer tsumo: dealer=4000, each non-dealer=2000. Total=8000.
        let p = payments_tsumo(5, 30, false, 0, 0);
        assert_eq!(p.from_dealer, 4000);
        assert_eq!(p.from_non_dealer, 2000);
        assert_eq!(p.winner_gains, 8000);
    }

    #[test]
    fn mangan_dealer_tsumo() {
        // Mangan dealer tsumo: each=4000, total=12000.
        let p = payments_tsumo(5, 30, true, 0, 0);
        assert_eq!(p.from_non_dealer, 4000);
        assert_eq!(p.winner_gains, 12000);
    }

    // ── Honba bonuses ─────────────────────────────────────────────────────────

    #[test]
    fn honba_ron_adds_300_per_stick() {
        // 3han 30fu, 2 honba, no riichi sticks.
        let p_no_honba = payments_ron(3, 30, false, 0, 0);
        let p_honba = payments_ron(3, 30, false, 2, 0);
        assert_eq!(p_honba.winner_gains, p_no_honba.winner_gains + 600);
    }

    #[test]
    fn honba_tsumo_adds_100_per_player_per_stick() {
        // 3han 30fu, 1 honba non-dealer tsumo: 3 × 100 = 300 extra.
        let p_no = payments_tsumo(3, 30, false, 0, 0);
        let p_h = payments_tsumo(3, 30, false, 1, 0);
        assert_eq!(p_h.winner_gains, p_no.winner_gains + 300);
    }

    // ── Riichi sticks ─────────────────────────────────────────────────────────

    #[test]
    fn riichi_sticks_added_to_winner() {
        let p = payments_ron(3, 30, false, 0, 3);
        let p_base = payments_ron(3, 30, false, 0, 0);
        assert_eq!(p.winner_gains, p_base.winner_gains + 3000);
    }

    // ── Yakuman ───────────────────────────────────────────────────────────────

    #[test]
    fn yakuman_single_non_dealer_ron() {
        // Single yakuman non-dealer ron: 8000*4 = 32000.
        let p = payments_yakuman_ron(1, false, 0, 0);
        assert_eq!(p.winner_gains, 32000);
        assert_eq!(p.category, ScoreCategory::Yakuman);
    }

    #[test]
    fn yakuman_double_dealer_ron() {
        // Double yakuman dealer ron: 8000*2*6 = 96000.
        let p = payments_yakuman_ron(2, true, 0, 0);
        assert_eq!(p.winner_gains, 96000);
    }

    #[test]
    fn yakuman_tsumo_non_dealer_splits_sum() {
        let p = payments_yakuman_tsumo(1, false, 0, 0);
        let sum = p.from_dealer + p.from_non_dealer * 2;
        assert_eq!(sum, p.winner_gains);
    }

    #[test]
    fn yakuman_tsumo_dealer_each_16000() {
        // Single yakuman dealer tsumo: each non-dealer pays 8000*2=16000.
        let p = payments_yakuman_tsumo(1, true, 0, 0);
        assert_eq!(p.from_non_dealer, 16000);
        assert_eq!(p.winner_gains, 48000);
    }

    // ── Rounding up to 100 ────────────────────────────────────────────────────

    #[test]
    fn round_up_100_fn() {
        assert_eq!(round_up_100(100), 100);
        assert_eq!(round_up_100(101), 200);
        assert_eq!(round_up_100(0), 0);
        assert_eq!(round_up_100(1999), 2000);
    }

    // ── Dealer vs non-dealer parity ───────────────────────────────────────────

    #[test]
    fn dealer_ron_exceeds_non_dealer() {
        let p_dealer = payments_ron(3, 30, true, 0, 0);
        let p_non = payments_ron(3, 30, false, 0, 0);
        assert!(p_dealer.winner_gains > p_non.winner_gains);
    }

    #[test]
    fn haneman_non_dealer_ron_12000() {
        // Haneman (6han) non-dealer ron: 3000*4=12000.
        let p = payments_ron(6, 30, false, 0, 0);
        assert_eq!(p.winner_gains, 12000);
    }

    #[test]
    fn baiman_dealer_ron_24000() {
        // Baiman (8han) dealer ron: 4000*6=24000.
        let p = payments_ron(8, 30, true, 0, 0);
        assert_eq!(p.winner_gains, 24000);
    }

    #[test]
    fn sanbaiman_non_dealer_ron_24000() {
        // Sanbaiman (11han) non-dealer ron: 6000*4=24000.
        let p = payments_ron(11, 30, false, 0, 0);
        assert_eq!(p.winner_gains, 24000);
    }
}
