//! Configurable rule variants. Defaults match common Japanese (Tenhou-ish) play.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RuleConfig {
    /// East-only ("tonpuusen") if true, otherwise East + South ("hanchan").
    pub tonpuusen: bool,
    /// Open tanyao allowed (kuitan).
    pub kuitan: bool,
    /// Number of aka-dora per suit (5m/5p/5s). 0..=4; typical: 1 each (so 3 total).
    pub aka_per_suit: u8,
    /// Starting points per player.
    pub starting_points: i32,
    /// Riichi bet (carried over until won, then to the winner).
    pub riichi_bet: i32,
    /// Honba (continuance) bonus paid per stick by losers (300 to winner).
    pub honba_bonus: i32,
    /// Nooten penalty paid by not-tenpai players at exhaustive draw (split 3000 total).
    pub nooten_penalty_total: i32,
    /// Minimum score required to declare riichi (must have at least this many points).
    pub riichi_min_points: i32,
    /// Whether to use uma at end of game (not implemented in v1 scoring helpers).
    pub uma: Option<[i32; 4]>,
    /// Whether triple-ron aborts the hand (true) or allows multi-ron (false).
    pub triple_ron_abort: bool,
    /// Whether dealer-tenpai keeps dealership at exhaustive draw (yes per standard rules).
    pub renchan_on_tenpai: bool,
    /// Whether chankan can apply to kokushi (Tenhou: yes).
    pub kokushi_chankan: bool,
}

impl Default for RuleConfig {
    fn default() -> Self {
        Self {
            tonpuusen: false,
            kuitan: true,
            aka_per_suit: 1,
            starting_points: 25_000,
            riichi_bet: 1_000,
            honba_bonus: 100, // per loser per honba on ron; 100 from each non-winner on tsumo
            nooten_penalty_total: 3_000,
            riichi_min_points: 1_000,
            uma: Some([15, 5, -5, -15].map(|x| x * 1000)),
            triple_ron_abort: true,
            renchan_on_tenpai: true,
            kokushi_chankan: true,
        }
    }
}
