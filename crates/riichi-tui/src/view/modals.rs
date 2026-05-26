use ratatui::{
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
    Frame,
};

use crate::app::{App, InputMode};
use super::info::yaku_name;

pub fn render(f: &mut Frame, app: &App, area: Rect) {
    match &app.input_mode {
        InputMode::AwaitingCall { can_chi, can_pon, can_kan, can_ron } => {
            render_call_modal(f, area, *can_chi, *can_pon, *can_kan, *can_ron);
        }
        InputMode::ShowingHandEnd => {
            if let Some(ref summary) = app.last_score_summary {
                render_score_modal(f, area, summary);
            }
        }
        InputMode::ShowingGameEnd => {
            render_game_end_modal(f, app, area);
        }
        InputMode::Help => {
            render_help_modal(f, area);
        }
        InputMode::ConfirmQuit => {
            render_quit_modal(f, area);
        }
        _ => {}
    }
}

fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    Rect {
        x,
        y,
        width: width.min(area.width),
        height: height.min(area.height),
    }
}

fn render_call_modal(f: &mut Frame, area: Rect, can_chi: bool, can_pon: bool, can_kan: bool, can_ron: bool) {
    let r = centered_rect(42, 10, area);
    f.render_widget(Clear, r);

    let mut lines = vec![
        Line::from(Span::styled("── Call Window ──", Style::default().add_modifier(Modifier::BOLD))),
        Line::from(""),
    ];

    let add = |label: &'static str, key: &'static str, enabled: bool, lines: &mut Vec<Line>| {
        let style = if enabled {
            Style::default().fg(Color::Yellow)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        lines.push(Line::from(Span::styled(format!("  [{key}] {label}"), style)));
    };

    let mut lines_mut = lines;
    add("Chi  (sequence)", "c", can_chi, &mut lines_mut);
    add("Pon  (triplet)",  "p", can_pon, &mut lines_mut);
    add("Kan  (quad)",     "k", can_kan, &mut lines_mut);
    add("Ron  (win!)",     "o", can_ron, &mut lines_mut);
    lines_mut.push(Line::from(""));
    lines_mut.push(Line::from(Span::styled(
        "  [Space / x] Pass",
        Style::default().fg(Color::Gray),
    )));

    let block = Block::default().borders(Borders::ALL).title(" Call? ");
    let p = Paragraph::new(lines_mut)
        .block(block)
        .alignment(Alignment::Left);
    f.render_widget(p, r);
}

fn render_score_modal(f: &mut Frame, area: Rect, summary: &crate::app::ScoreSummary) {
    let height = (6 + summary.yaku.len() + 2) as u16;
    let r = centered_rect(52, height.max(10), area);
    f.render_widget(Clear, r);

    let mut lines = Vec::new();

    match &summary.outcome {
        crate::app::HandOutcome::Win { winner, by_tsumo, loser } => {
            let winner_label = seat_label(*winner);
            let how = if *by_tsumo { "Tsumo" } else {
                format!("Ron from {}", seat_label(loser.unwrap())).leak()
            };
            lines.push(Line::from(Span::styled(
                format!("{winner_label} wins by {how}!"),
                Style::default().fg(Color::Green).add_modifier(Modifier::BOLD),
            )));
        }
        crate::app::HandOutcome::ExhaustiveDraw => {
            lines.push(Line::from(Span::styled(
                "Exhaustive Draw (Ryuukyoku)",
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            )));
        }
        crate::app::HandOutcome::AbortiveDraw { reason } => {
            lines.push(Line::from(Span::styled(
                format!("Abortive Draw: {reason}"),
                Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
            )));
        }
    }

    lines.push(Line::from(""));

    for (y, han) in &summary.yaku {
        lines.push(Line::from(format!("  {} — {}han", yaku_name(*y), han)));
    }
    if summary.dora > 0 {
        lines.push(Line::from(format!("  Dora: {}han", summary.dora)));
    }
    if summary.uradora > 0 {
        lines.push(Line::from(format!("  Uradora: {}han", summary.uradora)));
    }
    if summary.aka > 0 {
        lines.push(Line::from(format!("  Aka dora: {}han", summary.aka)));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(format!("  Total: {}han {}fu", summary.han, summary.fu)));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "  Score changes:",
        Style::default().add_modifier(Modifier::UNDERLINED),
    )));
    for (i, &delta) in summary.deltas.iter().enumerate() {
        let label = ["East", "South", "West", "North"][i];
        let color = if delta > 0 { Color::Green } else if delta < 0 { Color::Red } else { Color::Gray };
        lines.push(Line::from(Span::styled(
            format!("  {label}: {:+}", delta),
            Style::default().fg(color),
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "  [Any key] Next hand",
        Style::default().fg(Color::Yellow),
    )));

    let block = Block::default().borders(Borders::ALL).title(" Hand Result ");
    let p = Paragraph::new(lines).block(block);
    f.render_widget(p, r);
}

fn render_game_end_modal(f: &mut Frame, app: &App, area: Rect) {
    let r = centered_rect(44, 12, area);
    f.render_widget(Clear, r);

    let scores = app.engine.game.scores;
    let mut indexed: Vec<(usize, i32)> = scores.iter().copied().enumerate().collect();
    indexed.sort_by_key(|&(_, s)| std::cmp::Reverse(s));

    let mut lines = vec![
        Line::from(Span::styled(
            "── Game Over ──",
            Style::default().fg(Color::Magenta).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
    ];
    for (rank, (i, score)) in indexed.iter().enumerate() {
        let label = ["East", "South", "West", "North"][*i];
        let suffix = if *i == 1 { " (you)" } else { "" };
        lines.push(Line::from(format!("  {}. {label}{suffix}: {}pt", rank + 1, score)));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "  [q] Quit",
        Style::default().fg(Color::Yellow),
    )));

    let block = Block::default().borders(Borders::ALL).title(" Final Standings ");
    let p = Paragraph::new(lines).block(block).alignment(Alignment::Left);
    f.render_widget(p, r);
}

fn render_help_modal(f: &mut Frame, area: Rect) {
    let r = centered_rect(54, 22, area);
    f.render_widget(Clear, r);

    let lines = vec![
        Line::from(Span::styled("Keys", Style::default().add_modifier(Modifier::BOLD | Modifier::UNDERLINED))),
        Line::from(""),
        Line::from("  1-9, 0, -, =, `   Select tile by position"),
        Line::from("  h / l  or  ← / →  Move cursor left / right"),
        Line::from("  d                  Discard selected tile"),
        Line::from("  r                  Riichi + discard selected"),
        Line::from("  t                  Declare Tsumo"),
        Line::from("  c                  Chi (call sequence)"),
        Line::from("  p                  Pon (call triplet)"),
        Line::from("  k                  Kan (call quad)"),
        Line::from("  o                  Ron (win on discard)"),
        Line::from("  Space / x          Pass call window"),
        Line::from(""),
        Line::from("  ?                  Toggle this help"),
        Line::from("  q                  Quit (with confirmation)"),
        Line::from("  Esc                Cancel / close modal"),
        Line::from(""),
        Line::from(Span::styled(
            "  [? or Esc] Close",
            Style::default().fg(Color::Yellow),
        )),
    ];

    let block = Block::default().borders(Borders::ALL).title(" Help ");
    let p = Paragraph::new(lines).block(block);
    f.render_widget(p, r);
}

fn render_quit_modal(f: &mut Frame, area: Rect) {
    let r = centered_rect(36, 6, area);
    f.render_widget(Clear, r);

    let lines = vec![
        Line::from(""),
        Line::from(Span::styled("  Really quit?", Style::default().fg(Color::Red))),
        Line::from(""),
        Line::from("  [q] Yes    [Esc] No"),
    ];

    let block = Block::default().borders(Borders::ALL).title(" Quit ");
    let p = Paragraph::new(lines).block(block);
    f.render_widget(p, r);
}

fn seat_label(seat: riichi_core::meld::Seat) -> &'static str {
    match seat {
        riichi_core::meld::Seat::East  => "East",
        riichi_core::meld::Seat::South => "South",
        riichi_core::meld::Seat::West  => "West",
        riichi_core::meld::Seat::North => "North",
    }
}

// Leak a String to get a &'static str — only used for small, short-lived modal labels.
trait LeakStr {
    fn leak(self) -> &'static str;
}
impl LeakStr for String {
    fn leak(self) -> &'static str {
        Box::leak(self.into_boxed_str())
    }
}

use std::cmp::Reverse;
