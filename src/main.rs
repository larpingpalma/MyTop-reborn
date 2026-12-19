mod app;
mod cli;
mod format;
mod monitor;
mod theme;
mod tree;
mod ui;

use std::io::{self, Stdout};
use std::time::Duration;

use anyhow::Result;
use clap::Parser;
use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use crate::app::{App, InputMode, SortColumn};
use crate::cli::Cli;

struct TerminalGuard {
    mouse_enabled: bool,
}

impl TerminalGuard {
    fn enter(mouse_enabled: bool) -> Result<Self> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen)?;
        if mouse_enabled {
            execute!(stdout, EnableMouseCapture)?;
        }
        Ok(Self { mouse_enabled })
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let mut stdout = io::stdout();
        if self.mouse_enabled {
            let _ = execute!(stdout, DisableMouseCapture);
        }
        let _ = execute!(stdout, LeaveAlternateScreen);
    }
}

fn install_panic_hook(mouse_enabled: bool) {
    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let mut stdout = io::stdout();
        if mouse_enabled {
            let _ = execute!(stdout, DisableMouseCapture);
        }
        let _ = execute!(stdout, LeaveAlternateScreen);
        original_hook(info);
    }));
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let mouse_enabled = !cli.no_mouse;

    install_panic_hook(mouse_enabled);
    let _guard = TerminalGuard::enter(mouse_enabled)?;

    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    let mut app = App::new(
        cli.interval,
        cli.sort,
        cli.reverse,
        cli.tree,
        cli.filter,
    );

    run_loop(&mut terminal, &mut app)
}

fn run_loop(terminal: &mut Terminal<CrosstermBackend<Stdout>>, app: &mut App) -> Result<()> {
    loop {
        terminal.draw(|frame| ui::render(frame, app))?;

        if app.should_quit {
            break;
        }

        // Poll quickly enough for crisp input while refreshing system metrics only on schedule.
        let poll_timeout = if app.paused {
            Duration::from_millis(100)
        } else {
            let remaining = app
                .refresh_interval
                .saturating_sub(app.last_refresh.elapsed());
            remaining.min(Duration::from_millis(100))
        };

        if event::poll(poll_timeout)? {
            match event::read()? {
                Event::Key(key) => {
                    // On Windows, crossterm emits both Press and Release key events; ignore Release.
                    if key.kind != KeyEventKind::Release {
                        handle_key(app, key);
                    }
                }
                Event::Mouse(mouse) => handle_mouse(app, mouse),
                Event::Resize(_, _) => {}
                _ => {}
            }
        }

        app.maybe_refresh();
    }

    Ok(())
}

fn handle_key(app: &mut App, key: KeyEvent) {
    // Global hard quit shortcut.
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        app.should_quit = true;
        return;
    }

    match app.mode {
        InputMode::Search => handle_search_key(app, key),
        InputMode::ConfirmKill => handle_kill_modal_key(app, key),
        InputMode::Details => handle_details_key(app, key),
        InputMode::Help => handle_help_key(app, key),
        InputMode::Normal => handle_normal_key(app, key),
    }
}

fn handle_search_key(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Enter => {
            app.mode = InputMode::Normal;
        }
        KeyCode::Esc => {
            app.filter.clear();
            app.mode = InputMode::Normal;
            app.rebuild_rows();
        }
        KeyCode::Backspace => {
            app.filter.pop();
            app.rebuild_rows();
        }
        KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.filter.clear();
            app.rebuild_rows();
        }
        KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.filter.push(c);
            app.rebuild_rows();
        }
        KeyCode::Down => app.move_selection(1),
        KeyCode::Up => app.move_selection(-1),
        _ => {}
    }
}

fn handle_kill_modal_key(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => app.confirm_kill(),
        KeyCode::Char('f') | KeyCode::Char('F') => {
            if let Some(target) = app.kill_target.as_mut() {
                target.force = !target.force;
            }
        }
        KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
            app.kill_target = None;
            app.mode = InputMode::Normal;
        }
        _ => {}
    }
}

fn handle_details_key(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Esc | KeyCode::Enter | KeyCode::Char('i') | KeyCode::Char('q') => {
            app.detail_pid = None;
            app.mode = InputMode::Normal;
        }
        KeyCode::Char('x') | KeyCode::F(9) | KeyCode::Delete => {
            app.detail_pid = None;
            app.open_kill_modal(false);
        }
        KeyCode::Char('X') => {
            app.detail_pid = None;
            app.open_kill_modal(true);
        }
        _ => {}
    }
}

fn handle_help_key(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Esc | KeyCode::Enter | KeyCode::Char('?') | KeyCode::Char('h') | KeyCode::Char('q') => {
            app.mode = InputMode::Normal;
        }
        _ => {}
    }
}

fn handle_normal_key(app: &mut App, key: KeyEvent) {
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        match key.code {
            KeyCode::Char('d') => app.move_selection(app.page_size() / 2 + 1),
            KeyCode::Char('u') => app.move_selection(-(app.page_size() / 2 + 1)),
            _ => {}
        }
        return;
    }

    match key.code {
        KeyCode::Char('q') | KeyCode::Char('Q') => app.should_quit = true,
        KeyCode::Down | KeyCode::Char('j') => app.move_selection(1),
        KeyCode::Up | KeyCode::Char('k') => app.move_selection(-1),
        KeyCode::PageDown => app.move_selection(app.page_size()),
        KeyCode::PageUp => app.move_selection(-app.page_size()),
        KeyCode::Home | KeyCode::Char('g') => app.select_first(),
        KeyCode::End | KeyCode::Char('G') => app.select_last(),
        KeyCode::Enter | KeyCode::Char('i') => app.open_details(),
        KeyCode::Char('/') => app.mode = InputMode::Search,
        KeyCode::Esc => {
            if !app.filter.is_empty() {
                app.filter.clear();
                app.rebuild_rows();
                app.set_status("Filter cleared", false);
            }
        }
        KeyCode::Char('x') | KeyCode::F(9) | KeyCode::Delete => app.open_kill_modal(false),
        KeyCode::Char('X') => app.open_kill_modal(true),
        KeyCode::Char('t') | KeyCode::Char('T') => app.toggle_tree(),
        KeyCode::Char('s') => app.cycle_sort(),
        KeyCode::Char('r') => app.reverse_sort(),
        KeyCode::Char('1') => app.set_sort(SortColumn::Pid),
        KeyCode::Char('2') => app.set_sort(SortColumn::Name),
        KeyCode::Char('3') => app.set_sort(SortColumn::User),
        KeyCode::Char('4') => app.set_sort(SortColumn::Cpu),
        KeyCode::Char('5') => app.set_sort(SortColumn::Mem),
        KeyCode::Char('6') => app.set_sort(SortColumn::Time),
        KeyCode::Char(' ') | KeyCode::Char('p') => app.toggle_pause(),
        KeyCode::Char('I') => app.toggle_cpu_mode(),
        KeyCode::Char('+') | KeyCode::Char('=') => app.adjust_interval(250),
        KeyCode::Char('-') | KeyCode::Char('_') => app.adjust_interval(-250),
        KeyCode::F(5) | KeyCode::Char('R') => {
            app.refresh_now();
            app.set_status("Refreshed", false);
        }
        KeyCode::Char('c') => app.cycle_theme(),
        KeyCode::Char('?') | KeyCode::Char('h') => app.mode = InputMode::Help,
        _ => {}
    }
}

fn handle_mouse(app: &mut App, mouse: MouseEvent) {
    match mouse.kind {
        MouseEventKind::ScrollDown => {
            if app.mode == InputMode::Normal {
                app.move_selection(3);
            }
        }
        MouseEventKind::ScrollUp => {
            if app.mode == InputMode::Normal {
                app.move_selection(-3);
            }
        }
        MouseEventKind::Down(MouseButton::Left) => {
            app.handle_mouse_click(mouse.column, mouse.row);
        }
        _ => {}
    }
}
