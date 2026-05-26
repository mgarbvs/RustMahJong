use ratatui::{
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};
use riichi_core::yaku::Yaku;

use crate::app::{App, InputMode};

pub fn render_log(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Log / Prompt ");
    let inner = block.inner(area);
    f.render_widget(block, area);

    if inner.height == 0 {
        return;
    }

    let mut lines: Vec<Line> = Vec::new();

    // Show prompt based on input mode
    match &app.input_mode {
        InputMode::SelectingDiscard => {
            lines.push(Line::from(vec![
                Span::styled("> ", Style::default().fg(Color::Yellow)),
                Span::raw("Select tile (1-13/hjkl) then press 'd' to discard, 'r' for riichi, 't' tsumo"),
            ]));
        }
        InputMode::AwaitingCall { can_chi, can_pon, can_kan, can_ron } => {
            let mut opts = Vec::new();
            if *can_chi { opts.push("c=chi"); }
            if *can_pon { opts.push("p=pon"); }
            if *can_kan { opts.push("k=kan"); }
            if *can_ron { opts.push("o=ron"); }
            opts.push("space/x=pass");
            lines.push(Line::from(vec![
                Span::styled("> ", Style::default().fg(Color::Cyan)),
                Span::raw(format!("Call window: {}", opts.join("  "))),
            ]));
        }
        InputMode::AwaitingDraw => {
            lines.push(Line::from(Span::styled(
                "> Drawing...",
                Style::default().fg(Color::DarkGray),
            )));
        }
        InputMode::ShowingHandEnd => {
            lines.push(Line::from(vec![
                Span::styled("> ", Style::default().fg(Color::Green)),
                Span::raw("Hand ended. Press any key to continue."),
            ]));
        }
        InputMode::ShowingGameEnd => {
            lines.push(Line::from(vec![
                Span::styled("> ", Style::default().fg(Color::Magenta)),
                Span::raw("Game over! Press 'q' to quit."),
            ]));
        }
        InputMode::ConfirmQuit => {
            lines.push(Line::from(vec![
                Span::styled("> ", Style::default().fg(Color::Red)),
                Span::raw("Quit? Press 'q' to confirm, Esc to cancel."),
            ]));
        }
        InputMode::Help => {
            lines.push(Line::from(Span::styled(
                "> [Help] Press '?' or Esc to close",
                Style::default().fg(Color::Blue),
            )));
        }
        InputMode::Settings => {
            lines.push(Line::from(Span::styled(
                "> [Settings] arrows/enter to toggle, Esc to close",
                Style::default().fg(Color::Blue),
            )));
        }
        InputMode::ShowingStats => {
            lines.push(Line::from(Span::styled(
                "> [Stats] Press 'T' or Esc to close",
                Style::default().fg(Color::Blue),
            )));
        }
        InputMode::ChiPicker { options } => {
            let count = options.len();
            lines.push(Line::from(vec![
                Span::styled("> ", Style::default().fg(Color::Cyan)),
                Span::raw(format!("Chi picker: press 1-{count} to choose sequence, Esc to cancel")),
            ]));
        }
    }

    // Last log lines (fill remaining space)
    let remaining = inner.height.saturating_sub(lines.len() as u16) as usize;
    let log_start = app.log.len().saturating_sub(remaining);
    for entry in app.log.iter().skip(log_start) {
        lines.push(Line::from(Span::styled(
            entry.as_str(),
            Style::default().fg(Color::Gray),
        )));
    }

    let p = Paragraph::new(lines);
    f.render_widget(p, inner);
}

pub fn yaku_name(yaku: Yaku) -> &'static str {
    use Yaku::*;
    match yaku {
        Riichi => "Riichi",
        DoubleRiichi => "Double Riichi",
        Ippatsu => "Ippatsu",
        MenzenTsumo => "Menzen Tsumo",
        Pinfu => "Pinfu",
        Tanyao => "Tanyao",
        Iipeikou => "Iipeiko",
        Yakuhai(_) => "Yakuhai",
        Haitei => "Haitei",
        Houtei => "Houtei",
        Rinshan => "Rinshan Kaihou",
        Chankan => "Chankan",
        NagashiMangan => "Nagashi Mangan",
        SanshokuDoujun => "Sanshoku Doujun",
        SanshokuDoukou => "Sanshoku Doukou",
        Ittsuu => "Ittsu",
        Chanta => "Chanta",
        Junchan => "Junchan",
        Toitoi => "Toitoi",
        Sanankou => "Sanankou",
        Sankantsu => "Sankantsu",
        Honroutou => "Honroutou",
        Shousangen => "Shousangen",
        Honitsu => "Honitsu",
        Chinitsu => "Chinitsu",
        Chiitoitsu => "Chiitoitsu",
        Ryanpeikou => "Ryanpeikou",
        Kokushi => "Kokushi Musou",
        KokushiThirteen => "Kokushi (13-way)",
        Suuankou => "Suuankou",
        SuuankouTanki => "Suuankou Tanki",
        Daisangen => "Daisangen",
        Shousuushii => "Shousuushii",
        Daisuushii => "Daisuushii",
        Tsuuiisou => "Tsuuiisou",
        Ryuuiisou => "Ryuuiisou",
        Chinroutou => "Chinroutou",
        ChuurenPoutou => "Chuuren Poutou",
        ChuurenPoutouPure => "Chuuren Poutou (9-way)",
        Suukantsu => "Suukantsu",
        Tenhou => "Tenhou",
        Chiihou => "Chiihou",
    }
}
