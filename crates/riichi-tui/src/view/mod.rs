pub mod discards;
pub mod hand;
pub mod info;
pub mod modals;
pub mod table;

use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Style},
    widgets::Block,
    Frame,
};

use crate::app::App;
use riichi_core::tile::{Tile, TileKind};

// ── Tile glyphs ───────────────────────────────────────────────────────────────

/// Return a display string for a tile. Unicode default; ASCII if `ascii` is true.
/// Aka tiles get a leading `*` in ASCII mode; color is handled by the caller.
pub fn glyph(tile: Tile, ascii: bool) -> String {
    if ascii {
        tile.ascii()
    } else {
        tile.kind.unicode().to_string()
    }
}

pub fn glyph_kind(kind: TileKind, ascii: bool) -> String {
    if ascii {
        kind.ascii().to_string()
    } else {
        kind.unicode().to_string()
    }
}

/// Back-of-tile glyph shown for hidden AI hands.
pub fn back_glyph(ascii: bool) -> &'static str {
    if ascii { "?" } else { "\u{1F02B}" }
}

// ── Root render ───────────────────────────────────────────────────────────────

const FELT: Color = Color::Rgb(35, 105, 55);

pub fn render(f: &mut Frame, app: &App) {
    let area = f.area();

    f.render_widget(Block::default().style(Style::default().bg(FELT)), area);

    // Outer vertical split: north | middle | south | log
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(5),  // North player
            Constraint::Min(8),     // Middle row (west + center + east)
            Constraint::Length(12), // South player (human) — big multi-line tile faces
            Constraint::Length(4),  // Log / prompt
        ])
        .split(area);

    let north_area = rows[0];
    let mid_area = rows[1];
    let south_area = rows[2];
    let log_area = rows[3];

    // Middle row: west | center | east
    let mid_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(25),
            Constraint::Percentage(50),
            Constraint::Percentage(25),
        ])
        .split(mid_area);

    let west_area = mid_cols[0];
    let center_area = mid_cols[1];
    let east_area = mid_cols[2];

    // Render each panel.
    hand::render_north(f, app, north_area);
    hand::render_west(f, app, west_area);
    table::render(f, app, center_area);
    hand::render_east(f, app, east_area);
    hand::render_south(f, app, south_area);
    info::render_log(f, app, log_area);

    // Modals overlay everything.
    modals::render(f, app, area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use riichi_core::tile::{TileKind, Suit};

    #[test]
    fn glyph_unicode_man() {
        // Man 1 = U+1F007
        let t = Tile::new(TileKind::from_suit_number(Suit::Man, 1));
        let g = glyph(t, false);
        let ch = g.chars().next().unwrap();
        assert_eq!(ch as u32, 0x1F007);
    }

    #[test]
    fn glyph_unicode_man9() {
        let t = Tile::new(TileKind::from_suit_number(Suit::Man, 9));
        let g = glyph(t, false);
        let ch = g.chars().next().unwrap();
        assert_eq!(ch as u32, 0x1F00F);
    }

    #[test]
    fn glyph_unicode_pin1() {
        // Pin 1 = U+1F019
        let t = Tile::new(TileKind::from_suit_number(Suit::Pin, 1));
        let g = glyph(t, false);
        let ch = g.chars().next().unwrap();
        assert_eq!(ch as u32, 0x1F019);
    }

    #[test]
    fn glyph_unicode_sou1() {
        // Sou 1 = U+1F010
        let t = Tile::new(TileKind::from_suit_number(Suit::Sou, 1));
        let g = glyph(t, false);
        let ch = g.chars().next().unwrap();
        assert_eq!(ch as u32, 0x1F010);
    }

    #[test]
    fn glyph_unicode_east() {
        let t = Tile::new(TileKind::EAST);
        let g = glyph(t, false);
        let ch = g.chars().next().unwrap();
        assert_eq!(ch as u32, 0x1F000);
    }

    #[test]
    fn glyph_unicode_haku() {
        let t = Tile::new(TileKind::HAKU);
        let g = glyph(t, false);
        let ch = g.chars().next().unwrap();
        assert_eq!(ch as u32, 0x1F006);
    }

    #[test]
    fn glyph_unicode_hatsu() {
        let t = Tile::new(TileKind::HATSU);
        let g = glyph(t, false);
        let ch = g.chars().next().unwrap();
        assert_eq!(ch as u32, 0x1F005);
    }

    #[test]
    fn glyph_unicode_chun() {
        let t = Tile::new(TileKind::CHUN);
        let g = glyph(t, false);
        let ch = g.chars().next().unwrap();
        assert_eq!(ch as u32, 0x1F004);
    }

    #[test]
    fn glyph_ascii_man() {
        let t = Tile::new(TileKind::from_suit_number(Suit::Man, 3));
        assert_eq!(glyph(t, true), "3m");
    }

    #[test]
    fn glyph_ascii_aka() {
        let t = Tile::aka(TileKind::from_suit_number(Suit::Man, 5));
        assert_eq!(glyph(t, true), "0m");
    }

    #[test]
    fn back_glyph_ascii() {
        assert_eq!(back_glyph(true), "?");
    }
}
