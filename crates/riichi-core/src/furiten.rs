//! Furiten tracking — Phase 4.
//!
//! Three furiten conditions, checked before allowing a ron:
//!
//! 1. **Permanent furiten**: any of the player's own wait tiles appears in their
//!    own river. Set on every discard; cleared only on win or start of new hand.
//!
//! 2. **Temporary furiten**: player skipped a valid ron opportunity. Cleared on
//!    the player's next self-draw.
//!
//! 3. **Riichi furiten** (sub-case of permanent): once in riichi, any missed ron
//!    locks the player for the rest of the hand (equivalent to permanent furiten
//!    while riichi is active — temporary_furiten while in_riichi = locked).

use crate::agari::is_winning;
use crate::shanten::ukeire;
use crate::state::PlayerState;
use crate::tile::TileKind;

/// Recompute permanent furiten after a player's discard.
///
/// If the player is in tenpai (shanten == 0) and any of their wait tiles
/// is present in their own river, they are permanently furiten.
pub fn update_permanent_furiten(player: &mut PlayerState) {
    if !is_tenpai(player) {
        player.permanent_furiten = false;
        return;
    }
    let waits = waits_for(player);
    let river_kinds: Vec<TileKind> = player
        .river
        .iter()
        .map(|rt| rt.tile.kind)
        .collect();

    player.permanent_furiten = waits.iter().any(|w| river_kinds.contains(w));
}

/// Set temporary furiten (player skipped a ron).
pub fn set_temporary_furiten(player: &mut PlayerState) {
    player.temporary_furiten = true;
}

/// Clear temporary furiten (player just drew — their turn started again).
pub fn clear_temporary_furiten(player: &mut PlayerState) {
    // If in riichi, missed ron becomes permanent furiten (handled by the engine —
    // engine promotes temporary_furiten to permanent_furiten before clearing).
    player.temporary_furiten = false;
}

/// True if the player is currently furiten for any reason.
pub fn is_furiten(player: &PlayerState) -> bool {
    if player.permanent_furiten {
        return true;
    }
    if player.temporary_furiten {
        return true;
    }
    false
}

/// Returns the set of tile kinds that would win the player's current hand.
pub fn waits_for(player: &PlayerState) -> Vec<TileKind> {
    // ukeire works on a 13-tile (pre-draw) hand. If the hand currently has 14
    // tiles (last_drawn set), we need to check each possible discard to find
    // wait tiles. But for furiten purposes we want the player's actual waits
    // given their 13-tile closed hand (before their current draw).
    //
    // Simplest correct approach: for each of the 34 kinds, check is_winning.
    use crate::tile::NUM_TILE_KINDS;
    let mut hand = player.hand.clone();
    // If the player has 14 tiles in hand (last_drawn present), work with 13-tile
    // ukeire; otherwise work directly.
    if player.hand.last_drawn.is_some() {
        // Temporarily remove last drawn to get 13-tile hand.
        let drawn = player.hand.last_drawn.unwrap();
        hand.closed[drawn.kind.index() as usize] -= 1;
        if drawn.aka {
            if let Some(slot) = crate::hand::aka_slot(drawn.kind) {
                if hand.aka_closed[slot] > 0 {
                    hand.aka_closed[slot] -= 1;
                }
            }
        }
        hand.last_drawn = None;
        // Now get ukeire for the 13-tile hand.
        return ukeire(&hand);
    }

    // 13-tile hand — check via is_winning for each kind.
    let mut result = Vec::new();
    for idx in 0..NUM_TILE_KINDS {
        let kind = TileKind::from_index(idx as u8);
        if hand.closed[idx] >= 4 {
            continue;
        }
        if is_winning(&hand, kind) {
            result.push(kind);
        }
    }
    result
}

/// Check if a player can win on a specific tile (for call-window ron checks).
///
/// This does NOT check furiten — the engine must check `is_furiten` separately.
pub fn can_win_on(player: &PlayerState, tile: TileKind) -> bool {
    is_winning(&player.hand, tile)
}

/// True if player's hand is in tenpai (shanten == 0).
fn is_tenpai(player: &PlayerState) -> bool {
    use crate::shanten::shanten;
    // For tenpai check we want the 13-tile hand.
    let mut hand = player.hand.clone();
    if let Some(drawn) = player.hand.last_drawn {
        hand.closed[drawn.kind.index() as usize] =
            hand.closed[drawn.kind.index() as usize].saturating_sub(1);
        hand.last_drawn = None;
    }
    shanten(&hand) == 0
}
