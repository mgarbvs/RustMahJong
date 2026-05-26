use ratatui::{
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};
use riichi_core::tile::Wind;

use crate::app::App;
use super::glyph_kind;

pub fn render(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Table ");

    let inner = block.inner(area);
    f.render_widget(block, area);

    if inner.height == 0 {
        return;
    }

    let Some(round) = app.engine.game.round.as_ref() else {
        let msg = Paragraph::new("No hand in progress")
            .alignment(Alignment::Center);
        f.render_widget(msg, inner);
        return;
    };

    let ascii = app.ascii;

    let round_wind_str = wind_label(round.round_wind);
    let turn_seat = round.current_decision.seat;
    let dealer = round.dealer_seat;

    // Dora indicators line
    let dora_spans: Vec<Span> = round.wall.dora_indicators()
        .iter()
        .map(|t| {
            let dora_kind = t.kind.dora_from_indicator();
            let s = glyph_kind(dora_kind, ascii);
            Span::styled(s + " ", Style::default().fg(Color::Yellow))
        })
        .collect();

    let wall_remaining = round.wall.live_remaining();

    let turn_arrow = match turn_seat {
        riichi_core::meld::Seat::East  => "▶ East",
        riichi_core::meld::Seat::South => "▶ South (you)",
        riichi_core::meld::Seat::West  => "▶ West",
        riichi_core::meld::Seat::North => "▶ North",
    };

    let dealer_label = match dealer {
        riichi_core::meld::Seat::East  => "East",
        riichi_core::meld::Seat::South => "South",
        riichi_core::meld::Seat::West  => "West",
        riichi_core::meld::Seat::North => "North",
    };

    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::from(vec![
        Span::raw(format!("Round: {} ", round_wind_str)),
        Span::raw(format!("Hand #{} ", round.hand_number + 1)),
        Span::raw(format!("Honba: {} ", round.honba)),
    ]));
    lines.push(Line::from(vec![
        Span::raw(format!("Dealer: {} ", dealer_label)),
        Span::styled(
            format!("Riichi: {} ", round.riichi_sticks),
            Style::default().fg(Color::Cyan),
        ),
    ]));
    lines.push(Line::from(vec![
        Span::raw("Dora: "),
    ].into_iter().chain(dora_spans).collect::<Vec<_>>()));
    lines.push(Line::from(format!("Wall: {} left", wall_remaining)));
    lines.push(Line::from(
        Span::styled(turn_arrow, Style::default().add_modifier(Modifier::BOLD))
    ));

    // Show riichi flags
    let riichi_flags: Vec<&str> = riichi_core::meld::Seat::ALL.iter()
        .filter(|&&s| round.players[s.index() as usize].is_in_riichi())
        .map(|s| match s {
            riichi_core::meld::Seat::East  => "E",
            riichi_core::meld::Seat::South => "S",
            riichi_core::meld::Seat::West  => "W",
            riichi_core::meld::Seat::North => "N",
        })
        .collect();
    if !riichi_flags.is_empty() {
        lines.push(Line::from(format!("Riichi: {}", riichi_flags.join(" "))));
    }

    let p = Paragraph::new(lines).alignment(Alignment::Center);
    f.render_widget(p, inner);
}

fn wind_label(w: Wind) -> &'static str {
    match w {
        Wind::East  => "East",
        Wind::South => "South",
        Wind::West  => "West",
        Wind::North => "North",
    }
}
