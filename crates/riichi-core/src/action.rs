//! Player actions. Filled in Phase 4.

use crate::tile::{Tile, TileKind};

#[derive(Clone, Debug)]
pub enum Action {
    Draw,
    Discard { tile: Tile, riichi: bool },
    Chi { low: TileKind, called: Tile },
    Pon { kind: TileKind, called: Tile },
    OpenKan { kind: TileKind, called: Tile },
    ClosedKan { kind: TileKind },
    AddedKan { kind: TileKind },
    Tsumo,
    Ron,
    Pass,
}
