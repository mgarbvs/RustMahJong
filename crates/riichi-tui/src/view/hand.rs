use ratatui::{
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};
use riichi_core::{
    meld::{MeldKind, Seat},
    tile::{Suit, Tile, TileKind, NUM_TILE_KINDS},
};

const TILE_BG: Color = Color::Rgb(242, 232, 210);

fn suit_color(kind: TileKind) -> Color {
    match kind.index() {
        0..=8   => Color::Rgb(185, 28, 54),   // man  — deep crimson
        9..=17  => Color::Rgb(0, 110, 125),   // pin  — deep teal
        18..=26 => Color::Rgb(22, 100, 32),   // sou  — forest green
        27..=30 => Color::Rgb(135, 85, 0),    // wind — dark amber
        31      => Color::Rgb(75, 68, 60),    // haku — warm dark gray
        32      => Color::Rgb(22, 100, 32),   // hatsu
        33      => Color::Rgb(185, 28, 54),   // chun
        _       => Color::Rgb(75, 68, 60),
    }
}

fn suit_char(kind: TileKind) -> &'static str {
    match kind.index() {
        0..=8   => "萬",
        9..=17  => "筒",
        18..=26 => "索",
        _       => unreachable!(),
    }
}

fn suit_symbol(kind: TileKind) -> char {
    match kind.suit() {
        Suit::Pin => '●',
        Suit::Sou => '║',
        _ => ' ',
    }
}

fn symbol_grid(n: u8) -> [[bool; 3]; 3] {
    match n {
        1 => [[false,false,false],[false,true, false],[false,false,false]],
        2 => [[false,true, false],[false,false,false],[false,true, false]],
        3 => [[true, false,false],[false,true, false],[false,false,true ]],
        4 => [[true, false,true ],[false,false,false],[true, false,true ]],
        5 => [[true, false,true ],[false,true, false],[true, false,true ]],
        6 => [[true, false,true ],[true, false,true ],[true, false,true ]],
        7 => [[true, true, true ],[true, false,true ],[true, false,true ]],
        8 => [[true, true, true ],[true, false,true ],[true, true, true ]],
        9 => [[true, true, true ],[true, true, true ],[true, true, true ]],
        _ => [[false,false,false],[false,false,false],[false,false,false]],
    }
}

use crate::app::App;
use super::{back_glyph, glyph};

// ── North (AI, concealed) ─────────────────────────────────────────────────────

pub fn render_north(f: &mut Frame, app: &App, area: Rect) {
    render_ai_seat(f, app, area, Seat::North, "North (AI)");
}

pub fn render_west(f: &mut Frame, app: &App, area: Rect) {
    render_ai_seat(f, app, area, Seat::West, "West (AI)");
}

pub fn render_east(f: &mut Frame, app: &App, area: Rect) {
    render_ai_seat(f, app, area, Seat::East, "East (AI)");
}

fn render_ai_seat(f: &mut Frame, app: &App, area: Rect, seat: Seat, title: &str) {
    let block = Block::default()
        .borders(Borders::ALL)
        .title(format!(" {title} "));
    let inner = block.inner(area);
    f.render_widget(block, area);

    let Some(round) = app.engine.game.round.as_ref() else { return };
    let player = &round.players[seat.index() as usize];
    let ascii = app.ascii;

    let total_closed = player.hand.closed_total() as usize;
    let back = back_glyph(ascii);

    // Build concealed tiles as backs
    let mut hand_str = String::new();
    for _ in 0..total_closed {
        hand_str.push_str(back);
        hand_str.push(' ');
    }

    // Open melds
    let meld_str = render_melds(&player.hand.melds, ascii);

    let score_label = format!("{}pt", player.score);
    let riichi_label = if player.is_in_riichi() { " [RIICHI]" } else { "" };

    let lines = vec![
        Line::from(format!("{score_label}{riichi_label}")),
        Line::from(hand_str),
        Line::from(meld_str),
        Line::from(format!("River: {} tiles", player.river.len())),
    ];

    // Also render river tiles inline
    let mut river_str = String::new();
    for rt in &player.river {
        if rt.was_called {
            river_str.push('·');
        }
        river_str.push_str(&glyph(rt.tile, ascii));
        river_str.push(' ');
    }

    let mut all_lines = lines;
    if !river_str.is_empty() {
        all_lines.push(Line::from(river_str));
    }

    let p = Paragraph::new(all_lines).alignment(Alignment::Left);
    f.render_widget(p, inner);
}

// ── South (human, visible) ────────────────────────────────────────────────────

pub fn render_south(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" South (you) ");
    let inner = block.inner(area);
    f.render_widget(block, area);

    let Some(round) = app.engine.game.round.as_ref() else { return };
    let player = &round.players[Seat::South.index() as usize];

    let score_label = format!("{}pt", player.score);
    let riichi_label = if player.is_in_riichi() { " [RIICHI]" } else { "" };

    // Build sorted tile list from closed counts for display. Drawn tile is
    // already included in `closed`; we separate it at the right with a gap.
    let mut tiles = closed_tiles_sorted(player.hand.closed, &player.hand);
    let drawn_tile = player.hand.last_drawn;
    if let Some(drawn) = drawn_tile {
        if let Some(pos) = tiles.iter().rposition(|t| t.kind == drawn.kind && t.aka == drawn.aka) {
            let t = tiles.remove(pos);
            tiles.push(t); // keep it at the end so it lines up with the gap
        }
    }
    let cursor = app.selected_hand_index.min(tiles.len().saturating_sub(1));

    // Tiles are 9-wide × 7-tall boxes. Layout per tile (9 terminal columns):
    //
    //   ┏━━━━━━━┓
    //   ┃       ┃   row_a: spacer
    //   ┃ ║   ║ ┃   row_b: sym1 (pin/sou) / numeral (man) / spacer (honor)
    //   ┃   ║   ┃   row_c: sym2 (pin/sou) / suit char (man) / tile char (honor)
    //   ┃ ║   ║ ┃   row_d: sym3 (pin/sou) / spacer (man+honor)
    //   ┃       ┃   row_e: spacer
    //   ┗━━━━━━━┛
    //       1        row_key: 4+1+4 = 9 cols
    let mut row_top: Vec<Span> = Vec::new();
    let mut row_a:   Vec<Span> = Vec::new();
    let mut row_b:   Vec<Span> = Vec::new();
    let mut row_c:   Vec<Span> = Vec::new();
    let mut row_d:   Vec<Span> = Vec::new();
    let mut row_e:   Vec<Span> = Vec::new();
    let mut row_bot: Vec<Span> = Vec::new();
    let mut row_key: Vec<Span> = Vec::new();

    for (i, t) in tiles.iter().enumerate() {
        let is_drawn = drawn_tile.is_some() && i + 1 == tiles.len();
        if is_drawn {
            for r in [&mut row_top, &mut row_a, &mut row_b, &mut row_c,
                      &mut row_d, &mut row_e, &mut row_bot, &mut row_key] {
                r.push(Span::raw("  "));
            }
        }

        let is_cursor = i == cursor && !player.is_in_riichi();

        let mut style = Style::default().fg(suit_color(t.kind)).bg(TILE_BG);
        if t.aka    { style = style.add_modifier(Modifier::BOLD); }
        if is_drawn { style = style.add_modifier(Modifier::UNDERLINED); }
        if is_cursor { style = style.add_modifier(Modifier::REVERSED | Modifier::BOLD); }

        let (rb, rc, rd) = if app.ascii {
            let label = if t.aka {
                match t.kind.index() { 4 => "0m", 13 => "0p", 22 => "0s", _ => t.kind.ascii() }
            } else {
                t.kind.ascii()
            };
            ("┃       ┃".to_string(),
             format!("┃ {:<5} ┃", label),
             "┃       ┃".to_string())
        } else if t.kind.is_honor() {
            ("┃       ┃".to_string(),
             format!("┃  {}   ┃", t.kind.cjk_char()),
             "┃       ┃".to_string())
        } else if t.kind.suit() == Suit::Man {
            (format!("┃  {}   ┃", t.kind.cjk_char()),
             format!("┃  {}   ┃", suit_char(t.kind)),
             "┃       ┃".to_string())
        } else {
            let grid = symbol_grid(t.kind.number());
            let sym = suit_symbol(t.kind);
            let make_row = |row: [bool; 3]| -> String {
                let c = |b: bool| if b { sym } else { ' ' };
                format!("┃ {} {} {} ┃", c(row[0]), c(row[1]), c(row[2]))
            };
            (make_row(grid[0]), make_row(grid[1]), make_row(grid[2]))
        };

        row_top.push(Span::styled("┏━━━━━━━┓", style));
        row_a.push(Span::styled("┃       ┃", style));
        row_b.push(Span::styled(rb, style));
        row_c.push(Span::styled(rc, style));
        row_d.push(Span::styled(rd, style));
        row_e.push(Span::styled("┃       ┃", style));
        row_bot.push(Span::styled("┗━━━━━━━┛", style));

        let key = key_for_index(i);
        let hint_style = if is_cursor {
            Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        row_key.push(Span::styled(format!("    {}    ", key), hint_style));
    }

    let meld_str = render_melds(&player.hand.melds, app.ascii);

    let lines = vec![
        Line::from(format!("{score_label}{riichi_label}")),
        Line::from(row_top),
        Line::from(row_a),
        Line::from(row_b),
        Line::from(row_c),
        Line::from(row_d),
        Line::from(row_e),
        Line::from(row_bot),
        Line::from(row_key),
        Line::from(meld_str),
    ];

    let p = Paragraph::new(lines);
    f.render_widget(p, inner);
}

fn key_for_index(i: usize) -> char {
    match i {
        0..=8 => char::from_digit((i + 1) as u32, 10).unwrap(),
        9 => '0',
        10 => '-',
        11 => '=',
        12 => '`',
        _ => '?',
    }
}

// ── Meld rendering ────────────────────────────────────────────────────────────

fn render_melds(melds: &[riichi_core::meld::Meld], ascii: bool) -> String {
    let mut out = String::new();
    for meld in melds {
        out.push('[');
        match meld.kind {
            MeldKind::ClosedKan => out.push_str("CK:"),
            MeldKind::OpenKan | MeldKind::AddedKan => out.push_str("K:"),
            MeldKind::Pon => out.push_str("P:"),
            MeldKind::Chi { .. } => out.push_str("C:"),
        }
        for t in &meld.tiles {
            out.push_str(&glyph(*t, ascii));
        }
        out.push(']');
        out.push(' ');
    }
    out
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Return all tiles in hand's closed portion as a sorted Vec<Tile>, honoring aka flags.
pub fn closed_tiles_sorted(closed: [u8; NUM_TILE_KINDS], hand: &riichi_core::hand::Hand) -> Vec<Tile> {
    let mut tiles = Vec::new();
    let mut aka_remaining = hand.aka_closed;
    for idx in 0..NUM_TILE_KINDS {
        let kind = TileKind::from_index(idx as u8);
        for _ in 0..closed[idx] {
            let aka = if let Some(slot) = aka_slot(kind) {
                if aka_remaining[slot] > 0 {
                    aka_remaining[slot] -= 1;
                    true
                } else {
                    false
                }
            } else {
                false
            };
            tiles.push(Tile { kind, aka });
        }
    }
    tiles
}

fn aka_slot(kind: TileKind) -> Option<usize> {
    match kind.index() {
        4  => Some(0), // 5m
        13 => Some(1), // 5p
        22 => Some(2), // 5s
        _  => None,
    }
}
