use ratatui::{
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};
use riichi_core::meld::Seat;

use crate::app::App;
use super::glyph;

const RIVER_COLS: usize = 6;

pub fn render(f: &mut Frame, app: &App, seat: Seat, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Discards ");
    let inner = block.inner(area);
    f.render_widget(block, area);

    let Some(round) = app.engine.game.round.as_ref() else { return };
    let river = &round.players[seat.index() as usize].river;
    let ascii = app.ascii;

    let mut lines: Vec<Line> = Vec::new();
    let mut row: Vec<Span> = Vec::new();

    for (i, rt) in river.iter().enumerate() {
        let s = glyph(rt.tile, ascii) + " ";
        let mut style = Style::default();
        if rt.riichi_declared {
            style = style.fg(Color::Cyan).add_modifier(Modifier::UNDERLINED);
        }
        if rt.was_called {
            style = style.fg(Color::DarkGray).add_modifier(Modifier::DIM);
        }
        row.push(Span::styled(s, style));

        if row.len() == RIVER_COLS || i == river.len() - 1 {
            lines.push(Line::from(row.drain(..).collect::<Vec<_>>()));
        }
    }

    let p = Paragraph::new(lines);
    f.render_widget(p, inner);
}
