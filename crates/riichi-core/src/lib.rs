//! riichi-core: pure rules engine for Japanese (Riichi) mahjong.
//!
//! No I/O, no global state. Every game is reproducible from `(seed, RuleConfig)`.

pub mod tile;
pub mod meld;
pub mod hand;
pub mod wall;
pub mod rules;
pub mod rng;
pub mod shanten;
pub mod agari;
pub mod yaku;
pub mod fu;
pub mod score;
pub mod furiten;
pub mod action;
pub mod state;
pub mod engine;

pub use tile::{Tile, TileKind, Suit};
pub use meld::{Meld, MeldKind, Seat};
pub use hand::Hand;
pub use wall::Wall;
pub use rules::RuleConfig;
