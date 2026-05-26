//! Tile encoding.
//!
//! `TileKind` is a 0..=33 index. `Tile` adds an aka-dora flag.
//!
//! Layout of `TileKind`:
//! - 0..=8   man  (1m..9m)
//! - 9..=17  pin  (1p..9p)
//! - 18..=26 sou  (1s..9s)
//! - 27..=30 winds: East, South, West, North
//! - 31..=33 dragons: White (haku), Green (hatsu), Red (chun)

use serde::{Deserialize, Serialize};

pub const NUM_TILE_KINDS: usize = 34;

#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, Ord, PartialOrd, Serialize, Deserialize)]
pub enum Suit {
    Man,
    Pin,
    Sou,
    Honor,
}

#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, Ord, PartialOrd, Serialize, Deserialize)]
pub enum Wind {
    East,
    South,
    West,
    North,
}

impl Wind {
    pub fn to_tile(self) -> TileKind {
        match self {
            Wind::East => TileKind::EAST,
            Wind::South => TileKind::SOUTH,
            Wind::West => TileKind::WEST,
            Wind::North => TileKind::NORTH,
        }
    }
    pub fn next(self) -> Wind {
        match self {
            Wind::East => Wind::South,
            Wind::South => Wind::West,
            Wind::West => Wind::North,
            Wind::North => Wind::East,
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, Ord, PartialOrd, Serialize, Deserialize)]
pub struct TileKind(u8);

impl TileKind {
    pub const EAST: TileKind = TileKind(27);
    pub const SOUTH: TileKind = TileKind(28);
    pub const WEST: TileKind = TileKind(29);
    pub const NORTH: TileKind = TileKind(30);
    pub const HAKU: TileKind = TileKind(31);
    pub const HATSU: TileKind = TileKind(32);
    pub const CHUN: TileKind = TileKind(33);

    /// Construct from a raw 0..=33 index.
    pub const fn from_index(idx: u8) -> Self {
        debug_assert!(idx < NUM_TILE_KINDS as u8);
        TileKind(idx)
    }

    pub const fn index(self) -> u8 {
        self.0
    }

    /// Suited tile from suit + 1..=9 number.
    pub fn from_suit_number(suit: Suit, n: u8) -> Self {
        assert!((1..=9).contains(&n), "suit number must be 1..=9");
        let base = match suit {
            Suit::Man => 0,
            Suit::Pin => 9,
            Suit::Sou => 18,
            Suit::Honor => panic!("use from_honor for honors"),
        };
        TileKind(base + n - 1)
    }

    pub fn suit(self) -> Suit {
        match self.0 {
            0..=8 => Suit::Man,
            9..=17 => Suit::Pin,
            18..=26 => Suit::Sou,
            27..=33 => Suit::Honor,
            _ => unreachable!(),
        }
    }

    /// Number 1..=9 for suited tiles, 1..=7 for honors (E=1, S=2, W=3, N=4, Haku=5, Hatsu=6, Chun=7).
    pub fn number(self) -> u8 {
        match self.0 {
            0..=8 => self.0 + 1,
            9..=17 => self.0 - 9 + 1,
            18..=26 => self.0 - 18 + 1,
            27..=33 => self.0 - 27 + 1,
            _ => unreachable!(),
        }
    }

    pub fn is_honor(self) -> bool {
        self.0 >= 27
    }

    pub fn is_wind(self) -> bool {
        (27..=30).contains(&self.0)
    }

    pub fn is_dragon(self) -> bool {
        (31..=33).contains(&self.0)
    }

    pub fn is_suited(self) -> bool {
        self.0 < 27
    }

    /// 1 or 9 of a suit.
    pub fn is_terminal(self) -> bool {
        self.is_suited() && (self.number() == 1 || self.number() == 9)
    }

    pub fn is_terminal_or_honor(self) -> bool {
        self.is_honor() || self.is_terminal()
    }

    /// 2..=8 of a suit (used for tanyao).
    pub fn is_simple(self) -> bool {
        self.is_suited() && (2..=8).contains(&self.number())
    }

    /// Green-only tiles for ryuuiisou: 2s, 3s, 4s, 6s, 8s, hatsu.
    pub fn is_green(self) -> bool {
        if self == Self::HATSU {
            return true;
        }
        if self.suit() != Suit::Sou {
            return false;
        }
        matches!(self.number(), 2 | 3 | 4 | 6 | 8)
    }

    /// Next tile in same suit (for chi-sequence building). None at edges/honors.
    pub fn next_in_suit(self) -> Option<Self> {
        if self.is_honor() || self.number() == 9 {
            None
        } else {
            Some(TileKind(self.0 + 1))
        }
    }

    /// The tile that this indicator reveals as dora.
    /// Suits: 1->2..9->1. Winds: E->S->W->N->E. Dragons: haku->hatsu->chun->haku.
    pub fn dora_from_indicator(self) -> Self {
        match self.0 {
            // man 1..9 -> man 2..9, 1
            0..=8 => TileKind(if self.0 == 8 { 0 } else { self.0 + 1 }),
            9..=17 => TileKind(if self.0 == 17 { 9 } else { self.0 + 1 }),
            18..=26 => TileKind(if self.0 == 26 { 18 } else { self.0 + 1 }),
            // winds 27..30 -> next wrap
            27..=30 => TileKind(if self.0 == 30 { 27 } else { self.0 + 1 }),
            // dragons 31..33 -> next wrap
            31..=33 => TileKind(if self.0 == 33 { 31 } else { self.0 + 1 }),
            _ => unreachable!(),
        }
    }

    /// Short ASCII label like "1m", "E", "Hk".
    pub fn ascii(self) -> &'static str {
        const LABELS: [&str; 34] = [
            "1m", "2m", "3m", "4m", "5m", "6m", "7m", "8m", "9m",
            "1p", "2p", "3p", "4p", "5p", "6p", "7p", "8p", "9p",
            "1s", "2s", "3s", "4s", "5s", "6s", "7s", "8s", "9s",
            "E", "S", "W", "N",
            "Hk", "Ht", "Ch",
        ];
        LABELS[self.0 as usize]
    }

    /// CJK character for large-tile rendering. Man/pin/sou share numerals (1–9);
    /// suits are distinguished by color in the TUI. Honors use their own characters.
    pub fn cjk_char(self) -> &'static str {
        const CHARS: [&str; 34] = [
            "一","二","三","四","五","六","七","八","九", // man 1-9
            "一","二","三","四","五","六","七","八","九", // pin 1-9
            "一","二","三","四","五","六","七","八","九", // sou 1-9
            "東","南","西","北",                          // winds
            "白","發","中",                               // dragons
        ];
        CHARS[self.0 as usize]
    }

    /// Unicode mahjong tile character (U+1F000..).
    pub fn unicode(self) -> char {
        // Mahjong block ordering: man 1-9 (1F007..1F00F), pin 1-9 (1F019..1F021),
        // sou 1-9 (1F010..1F018), winds E S W N (1F000..1F003),
        // dragons Red(Chun, 1F004) White(1F006) Green(1F005).
        // The block ordering is not man/pin/sou, so we map carefully.
        let base = match self.0 {
            0..=8 => 0x1F007 + self.0 as u32,                 // man
            9..=17 => 0x1F019 + (self.0 - 9) as u32,          // pin
            18..=26 => 0x1F010 + (self.0 - 18) as u32,        // sou
            27 => 0x1F000, // East
            28 => 0x1F001, // South
            29 => 0x1F002, // West
            30 => 0x1F003, // North
            31 => 0x1F006, // White (Haku)
            32 => 0x1F005, // Green (Hatsu)
            33 => 0x1F004, // Red   (Chun)
            _ => unreachable!(),
        };
        char::from_u32(base).unwrap()
    }
}

/// A tile instance: a kind plus whether this particular copy is aka (red 5).
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, Ord, PartialOrd, Serialize, Deserialize)]
pub struct Tile {
    pub kind: TileKind,
    pub aka: bool,
}

impl Tile {
    pub const fn new(kind: TileKind) -> Self {
        Tile { kind, aka: false }
    }
    pub const fn aka(kind: TileKind) -> Self {
        Tile { kind, aka: true }
    }
    pub fn ascii(self) -> String {
        if self.aka {
            format!("0{}", &self.kind.ascii()[1..])
        } else {
            self.kind.ascii().to_string()
        }
    }
}

impl From<TileKind> for Tile {
    fn from(kind: TileKind) -> Self {
        Tile::new(kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suited_round_trip() {
        for n in 1..=9 {
            for &s in &[Suit::Man, Suit::Pin, Suit::Sou] {
                let t = TileKind::from_suit_number(s, n);
                assert_eq!(t.suit(), s);
                assert_eq!(t.number(), n);
            }
        }
    }

    #[test]
    fn dora_wrap() {
        assert_eq!(TileKind::from_suit_number(Suit::Man, 9).dora_from_indicator(),
                   TileKind::from_suit_number(Suit::Man, 1));
        assert_eq!(TileKind::from_suit_number(Suit::Man, 1).dora_from_indicator(),
                   TileKind::from_suit_number(Suit::Man, 2));
        assert_eq!(TileKind::NORTH.dora_from_indicator(), TileKind::EAST);
        assert_eq!(TileKind::CHUN.dora_from_indicator(), TileKind::HAKU);
    }

    #[test]
    fn terminals_and_honors() {
        assert!(TileKind::from_suit_number(Suit::Man, 1).is_terminal());
        assert!(TileKind::from_suit_number(Suit::Pin, 9).is_terminal());
        assert!(!TileKind::from_suit_number(Suit::Sou, 5).is_terminal());
        assert!(TileKind::EAST.is_honor());
        assert!(TileKind::HAKU.is_dragon());
    }

    #[test]
    fn green_tiles() {
        assert!(TileKind::HATSU.is_green());
        for n in [2u8, 3, 4, 6, 8] {
            assert!(TileKind::from_suit_number(Suit::Sou, n).is_green());
        }
        assert!(!TileKind::from_suit_number(Suit::Sou, 5).is_green());
        assert!(!TileKind::from_suit_number(Suit::Man, 2).is_green());
    }
}
