//! Open/called melds and seat identifiers.

use crate::tile::{Tile, TileKind};
use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, Ord, PartialOrd, Serialize, Deserialize)]
pub enum Seat {
    East = 0,
    South = 1,
    West = 2,
    North = 3,
}

impl Seat {
    pub const ALL: [Seat; 4] = [Seat::East, Seat::South, Seat::West, Seat::North];

    pub fn from_index(i: u8) -> Self {
        match i & 3 {
            0 => Seat::East,
            1 => Seat::South,
            2 => Seat::West,
            3 => Seat::North,
            _ => unreachable!(),
        }
    }

    pub fn index(self) -> u8 {
        self as u8
    }

    /// Seat to the right (next in turn order).
    pub fn shimocha(self) -> Seat {
        Seat::from_index(self.index() + 1)
    }

    /// Seat across the table.
    pub fn toimen(self) -> Seat {
        Seat::from_index(self.index() + 2)
    }

    /// Seat to the left (kamicha) — the only seat you can chi from.
    pub fn kamicha(self) -> Seat {
        Seat::from_index(self.index() + 3)
    }

    /// Relative position of `other` from `self`'s perspective.
    pub fn relative(self, other: Seat) -> RelSeat {
        match (other.index() + 4 - self.index()) & 3 {
            0 => RelSeat::Self_,
            1 => RelSeat::Shimocha,
            2 => RelSeat::Toimen,
            3 => RelSeat::Kamicha,
            _ => unreachable!(),
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum RelSeat {
    Self_,
    Shimocha,
    Toimen,
    Kamicha,
}

#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, Serialize, Deserialize)]
pub enum MeldKind {
    /// Sequence; `low` is the lowest tile in the run.
    Chi { low: TileKind },
    /// Triplet called from another player's discard.
    Pon,
    /// Open kan (daiminkan), called from a discard.
    OpenKan,
    /// Concealed kan, declared from own hand.
    ClosedKan,
    /// Added kan (shouminkan): upgrade an existing pon with a fourth tile.
    AddedKan,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Meld {
    pub kind: MeldKind,
    /// Tiles in the meld. Length 3 for chi/pon, 4 for kan.
    pub tiles: Vec<Tile>,
    /// Source of the called tile. None for ClosedKan.
    pub called_from: Option<Seat>,
    /// Which seat originally discarded the called tile (for added kan = original pon's source).
    pub called_tile: Option<Tile>,
}

impl Meld {
    pub fn is_open(&self) -> bool {
        !matches!(self.kind, MeldKind::ClosedKan)
    }

    pub fn is_kan(&self) -> bool {
        matches!(
            self.kind,
            MeldKind::OpenKan | MeldKind::ClosedKan | MeldKind::AddedKan
        )
    }

    pub fn is_triplet_like(&self) -> bool {
        matches!(
            self.kind,
            MeldKind::Pon | MeldKind::OpenKan | MeldKind::ClosedKan | MeldKind::AddedKan
        )
    }

    /// The tile kind of the triplet (pon/kan), or None for chi.
    pub fn triplet_kind(&self) -> Option<TileKind> {
        if self.is_triplet_like() {
            self.tiles.first().map(|t| t.kind)
        } else {
            None
        }
    }
}
