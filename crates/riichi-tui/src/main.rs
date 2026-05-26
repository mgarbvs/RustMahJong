mod app;
mod input;
mod persist;
mod view;

use std::{
    io,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::Context;
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};

use app::App;

fn main() -> anyhow::Result<()> {
    let (seed, ascii, ai_pause_ms) = parse_args();

    // Install panic hook that restores terminal before printing panic info.
    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = restore_terminal();
        original_hook(info);
    }));

    // Set up terminal.
    enable_raw_mode().context("enable raw mode")?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen).context("enter alternate screen")?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend).context("create terminal")?;

    let result = run(&mut terminal, seed, ascii, ai_pause_ms);

    restore_terminal()?;
    result
}

fn run(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    seed: u64,
    ascii: bool,
    ai_pause_ms: u64,
) -> anyhow::Result<()> {
    let mut app = App::new(seed, ascii, ai_pause_ms);

    loop {
        terminal.draw(|f| view::render(f, &app))?;

        if app.is_game_over() && !matches!(app.input_mode, app::InputMode::ShowingGameEnd) {
            break;
        }
        // Poll for input with a short timeout so AI ticks can run.
        if event::poll(Duration::from_millis(50))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    app.handle_key(key)?;
                    if app.is_game_over() && !matches!(app.input_mode, app::InputMode::ShowingGameEnd) {
                        break;
                    }
                }
            }
        } else {
            // No input — advance AI if needed.
            if ai_pause_ms > 0 && !matches!(
                app.input_mode,
                app::InputMode::SelectingDiscard | app::InputMode::AwaitingCall { .. }
                | app::InputMode::ShowingHandEnd | app::InputMode::ShowingGameEnd
                | app::InputMode::ConfirmQuit | app::InputMode::Help
            ) {
                std::thread::sleep(Duration::from_millis(ai_pause_ms));
            }
            app.tick()?;
        }
    }

    Ok(())
}

fn restore_terminal() -> anyhow::Result<()> {
    disable_raw_mode()?;
    execute!(io::stdout(), LeaveAlternateScreen)?;
    Ok(())
}

fn parse_args() -> (u64, bool, u64) {
    let args: Vec<String> = std::env::args().collect();
    let mut seed = default_seed();
    let mut ascii = false;
    let mut ai_pause_ms = 400u64;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--seed" => {
                i += 1;
                if let Some(s) = args.get(i) {
                    seed = s.parse().unwrap_or(seed);
                }
            }
            "--ascii" => {
                ascii = true;
            }
            "--no-ai-pause" => {
                ai_pause_ms = 0;
            }
            _ => {}
        }
        i += 1;
    }

    (seed, ascii, ai_pause_ms)
}

fn default_seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(42)
}
