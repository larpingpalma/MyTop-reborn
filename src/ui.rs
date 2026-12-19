use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Cell, Clear, Gauge, Paragraph, Row, Scrollbar,
    ScrollbarOrientation, ScrollbarState, Sparkline, Table, Wrap,
};

use crate::app::{App, InputMode, SortColumn};
use crate::format::{format_bytes, format_duration, truncate_str};
use crate::theme::Theme;

pub fn render(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    let theme = app.theme();

    if area.width < 20 || area.height < 6 {
        let msg = Paragraph::new("Terminal too small\nResize to view mytop")
            .alignment(Alignment::Center)
            .style(Style::default().fg(theme.warn));
        frame.render_widget(msg, area);
        return;
    }

    let show_dashboard = area.height >= 13;
    let dash_height = if area.height >= 18 { 7 } else { 5 };
    let show_filter_bar = app.mode == InputMode::Search || !app.filter.is_empty();

    let mut constraints = vec![Constraint::Length(1)];
    if show_dashboard {
        constraints.push(Constraint::Length(dash_height));
    }
    if show_filter_bar {
        constraints.push(Constraint::Length(1));
    }
    constraints.push(Constraint::Min(4));
    constraints.push(Constraint::Length(1));

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(area);

    let mut idx = 0;
    render_top_bar(frame, chunks[idx], app, theme);
    idx += 1;

    if show_dashboard {
        render_dashboard(frame, chunks[idx], app, theme);
        idx += 1;
    }

    if show_filter_bar {
        render_filter_bar(frame, chunks[idx], app, theme);
        idx += 1;
    }

    render_process_table(frame, chunks[idx], app, theme);
    idx += 1;

    render_footer(frame, chunks[idx], app, theme);

    match app.mode {
        InputMode::ConfirmKill => render_kill_modal(frame, area, app, theme),
        InputMode::Details => render_details_modal(frame, area, app, theme),
        InputMode::Help => render_help_modal(frame, area, theme),
        InputMode::Normal | InputMode::Search => {}
    }
}

fn render_top_bar(frame: &mut Frame, area: Rect, app: &App, theme: Theme) {
    let snap = &app.snapshot;
    let mut left_spans = vec![
        Span::styled(
            " MYTOP ",
            Style::default()
                .fg(theme.header_fg)
                .bg(theme.header_bg)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
        Span::styled(
            &snap.hostname,
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(" · ", Style::default().fg(theme.muted)),
        Span::styled(
            truncate_str(&snap.os_name, 26),
            Style::default().fg(theme.text),
        ),
        Span::styled(" · up ", Style::default().fg(theme.muted)),
        Span::styled(
            format_duration(snap.uptime_secs),
            Style::default().fg(theme.text),
        ),
    ];

    if let Some((l1, l5, l15)) = snap.load_avg
        && area.width >= 82
    {
        left_spans.push(Span::styled(" · load ", Style::default().fg(theme.muted)));
        left_spans.push(Span::styled(
            format!("{l1:.2} {l5:.2} {l15:.2}"),
            Style::default().fg(theme.text),
        ));
    }

    let mut right_spans: Vec<Span> = Vec::new();
    if app.paused {
        right_spans.push(Span::styled(
            " PAUSED ",
            Style::default()
                .fg(Color::Black)
                .bg(theme.warn)
                .add_modifier(Modifier::BOLD),
        ));
        right_spans.push(Span::raw(" "));
    }
    if app.tree_view {
        right_spans.push(Span::styled(
            "[TREE] ",
            Style::default()
                .fg(theme.accent_secondary)
                .add_modifier(Modifier::BOLD),
        ));
    }
    if !app.monitor.normalize_cpu() {
        right_spans.push(Span::styled(
            "[IRIX] ",
            Style::default()
                .fg(theme.warn)
                .add_modifier(Modifier::BOLD),
        ));
    }
    right_spans.push(Span::styled(
        format!(
            "Tasks: {} ({} run) · {:.1}s ",
            snap.total_processes,
            snap.running_processes,
            app.refresh_interval.as_secs_f64()
        ),
        Style::default().fg(theme.muted),
    ));

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(20), Constraint::Length(right_width(&right_spans))])
        .split(area);

    frame.render_widget(Paragraph::new(Line::from(left_spans)), cols[0]);
    frame.render_widget(
        Paragraph::new(Line::from(right_spans)).alignment(Alignment::Right),
        cols[1],
    );
}

fn right_width(spans: &[Span]) -> u16 {
    spans
        .iter()
        .map(|s| s.content.chars().count() as u16)
        .sum::<u16>()
}

fn render_dashboard(frame: &mut Frame, area: Rect, app: &App, theme: Theme) {
    let snap = &app.snapshot;
    let panels = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(area);

    // --- Left panel: CPU ---
    let cpu_title = format!(
        " CPU ({} cores · {:.1}%) ",
        snap.per_core_cpu.len(),
        snap.global_cpu
    );
    let cpu_block = Block::default()
        .title(Span::styled(
            cpu_title,
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.border));
    let cpu_inner = cpu_block.inner(panels[0]);
    frame.render_widget(cpu_block, panels[0]);

    if cpu_inner.height >= 4 {
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1),
                Constraint::Min(1),
                Constraint::Length(1),
            ])
            .split(cpu_inner);

        let cpu_gauge = Gauge::default()
            .gauge_style(
                Style::default()
                    .fg(theme.load_color(snap.global_cpu))
                    .bg(Color::DarkGray),
            )
            .ratio((snap.global_cpu as f64 / 100.0).clamp(0.0, 1.0))
            .label(format!("{:.1}%", snap.global_cpu));
        frame.render_widget(cpu_gauge, rows[0]);

        let spark = Sparkline::default()
            .data(&snap.cpu_history)
            .max(100)
            .style(Style::default().fg(theme.cpu_spark));
        frame.render_widget(spark, rows[1]);

        let core_line = build_core_meter_line(&snap.per_core_cpu, rows[2].width as usize, theme);
        frame.render_widget(Paragraph::new(core_line), rows[2]);
    } else if cpu_inner.height >= 2 {
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(1), Constraint::Min(1)])
            .split(cpu_inner);

        let cpu_gauge = Gauge::default()
            .gauge_style(
                Style::default()
                    .fg(theme.load_color(snap.global_cpu))
                    .bg(Color::DarkGray),
            )
            .ratio((snap.global_cpu as f64 / 100.0).clamp(0.0, 1.0))
            .label(format!("{:.1}%", snap.global_cpu));
        frame.render_widget(cpu_gauge, rows[0]);

        let spark = Sparkline::default()
            .data(&snap.cpu_history)
            .max(100)
            .style(Style::default().fg(theme.cpu_spark));
        frame.render_widget(spark, rows[1]);
    }

    // --- Right panel: Memory & Swap ---
    let mem_pct = if snap.mem_total > 0 {
        (snap.mem_used as f64 / snap.mem_total as f64 * 100.0) as f32
    } else {
        0.0
    };
    let mem_title = format!(
        " Memory ({} / {} · {:.1}%) ",
        format_bytes(snap.mem_used),
        format_bytes(snap.mem_total),
        mem_pct
    );
    let mem_block = Block::default()
        .title(Span::styled(
            mem_title,
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.border));
    let mem_inner = mem_block.inner(panels[1]);
    frame.render_widget(mem_block, panels[1]);

    if mem_inner.height >= 4 {
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1),
                Constraint::Min(1),
                Constraint::Length(1),
            ])
            .split(mem_inner);

        let ram_gauge = Gauge::default()
            .gauge_style(
                Style::default()
                    .fg(theme.load_color(mem_pct))
                    .bg(Color::DarkGray),
            )
            .ratio((mem_pct as f64 / 100.0).clamp(0.0, 1.0))
            .label(format!(
                "RAM {:.1}% (avail {})",
                mem_pct,
                format_bytes(snap.mem_available)
            ));
        frame.render_widget(ram_gauge, rows[0]);

        let spark = Sparkline::default()
            .data(&snap.mem_history)
            .max(100)
            .style(Style::default().fg(theme.mem_spark));
        frame.render_widget(spark, rows[1]);

        let (swap_ratio, swap_label) = if snap.swap_total > 0 {
            let pct = snap.swap_used as f64 / snap.swap_total as f64;
            (
                pct.clamp(0.0, 1.0),
                format!(
                    "Swap {} / {} ({:.0}%)",
                    format_bytes(snap.swap_used),
                    format_bytes(snap.swap_total),
                    pct * 100.0
                ),
            )
        } else {
            (0.0, "Swap: disabled".to_string())
        };
        let swap_gauge = Gauge::default()
            .gauge_style(Style::default().fg(theme.swap_bar).bg(Color::DarkGray))
            .ratio(swap_ratio)
            .label(swap_label);
        frame.render_widget(swap_gauge, rows[2]);
    } else if mem_inner.height >= 2 {
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(1), Constraint::Min(1)])
            .split(mem_inner);

        let ram_gauge = Gauge::default()
            .gauge_style(
                Style::default()
                    .fg(theme.load_color(mem_pct))
                    .bg(Color::DarkGray),
            )
            .ratio((mem_pct as f64 / 100.0).clamp(0.0, 1.0))
            .label(format!("{:.1}%", mem_pct));
        frame.render_widget(ram_gauge, rows[0]);

        let spark = Sparkline::default()
            .data(&snap.mem_history)
            .max(100)
            .style(Style::default().fg(theme.mem_spark));
        frame.render_widget(spark, rows[1]);
    }
}

fn build_core_meter_line(cores: &[f32], max_width: usize, theme: Theme) -> Line<'static> {
    const BLOCKS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let mut spans = vec![Span::styled("Cores: ", Style::default().fg(theme.muted))];
    let used = 7;
    let available = max_width.saturating_sub(used);

    for (i, &usage) in cores.iter().enumerate() {
        if i >= available {
            break;
        }
        let level = ((usage / 100.0) * 7.0).round().clamp(0.0, 7.0) as usize;
        spans.push(Span::styled(
            BLOCKS[level].to_string(),
            Style::default().fg(theme.load_color(usage)),
        ));
    }

    if cores.len() > available && available > 0 {
        spans.pop();
        spans.push(Span::styled("…", Style::default().fg(theme.muted)));
    }

    Line::from(spans)
}

fn render_filter_bar(frame: &mut Frame, area: Rect, app: &App, theme: Theme) {
    let active = app.mode == InputMode::Search;
    let cursor = if active { "█" } else { "" };
    let hint = if active {
        "  [Enter: apply | Esc: clear]"
    } else {
        "  [/ edit | Esc clear]"
    };

    let line = Line::from(vec![
        Span::styled(
            " Filter: ",
            Style::default()
                .fg(if active { theme.header_fg } else { theme.accent })
                .bg(if active { theme.accent } else { Color::Reset })
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
        Span::styled(
            format!("{}{cursor}", app.filter),
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("  ({}/{})", app.rows.len(), app.snapshot.total_processes),
            Style::default().fg(theme.accent_secondary),
        ),
        Span::styled(hint, Style::default().fg(theme.muted)),
    ]);

    frame.render_widget(Paragraph::new(line), area);
}

#[derive(Clone, Copy)]
struct ColSpec {
    label: &'static str,
    sort: Option<SortColumn>,
    constraint: Constraint,
    right_align: bool,
}

fn render_process_table(frame: &mut Frame, area: Rect, app: &mut App, theme: Theme) {
    let sort_arrow = if app.sort_desc { "▼" } else { "▲" };
    let title = format!(
        " Processes ({}/{}) · Sort: {} {sort_arrow} ",
        app.rows.len(),
        app.snapshot.total_processes,
        app.sort_by.label(),
    );

    let block = Block::default()
        .title(Span::styled(
            title,
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(if app.mode == InputMode::Normal {
            theme.border_active
        } else {
            theme.border
        }));

    let inner = block.inner(area);
    let width = inner.width;

    let show_mem_bytes = width >= 64;
    let show_user = width >= 76;
    let show_state = width >= 88;
    let show_time = width >= 102;

    let mut cols: Vec<ColSpec> = vec![
        ColSpec {
            label: "PID",
            sort: Some(SortColumn::Pid),
            constraint: Constraint::Length(8),
            right_align: true,
        },
        ColSpec {
            label: if app.tree_view { "Process Tree" } else { "Name" },
            sort: Some(SortColumn::Name),
            constraint: Constraint::Min(18),
            right_align: false,
        },
    ];

    if show_user {
        cols.push(ColSpec {
            label: "User",
            sort: Some(SortColumn::User),
            constraint: Constraint::Length(14),
            right_align: false,
        });
    }
    if show_state {
        cols.push(ColSpec {
            label: "State",
            sort: None,
            constraint: Constraint::Length(7),
            right_align: false,
        });
    }
    cols.push(ColSpec {
        label: "CPU%",
        sort: Some(SortColumn::Cpu),
        constraint: Constraint::Length(8),
        right_align: true,
    });
    cols.push(ColSpec {
        label: "MEM%",
        sort: Some(SortColumn::Mem),
        constraint: Constraint::Length(8),
        right_align: true,
    });
    if show_mem_bytes {
        cols.push(ColSpec {
            label: "Memory",
            sort: Some(SortColumn::Mem),
            constraint: Constraint::Length(11),
            right_align: true,
        });
    }
    if show_time {
        cols.push(ColSpec {
            label: "Time",
            sort: Some(SortColumn::Time),
            constraint: Constraint::Length(11),
            right_align: true,
        });
    }

    let constraints: Vec<Constraint> = cols.iter().map(|c| c.constraint).collect();

    // Record accurate hitboxes for mouse click sorting and row selection.
    let col_rects = Layout::default()
        .direction(Direction::Horizontal)
        .spacing(1)
        .constraints(constraints.clone())
        .split(Rect::new(inner.x, inner.y, inner.width, 1));

    app.geometry.table_header_area = Rect::new(inner.x, inner.y, inner.width, 1);
    app.geometry.table_body_area = Rect::new(
        inner.x,
        inner.y.saturating_add(1),
        inner.width,
        inner.height.saturating_sub(1),
    );
    app.geometry.column_hitboxes = cols
        .iter()
        .zip(col_rects.iter())
        .filter_map(|(spec, rect)| spec.sort.map(|s| (rect.x, rect.x + rect.width, s)))
        .collect();

    let name_col_width = col_rects.get(1).map(|r| r.width as usize).unwrap_or(24);

    let header_cells: Vec<Cell> = cols
        .iter()
        .map(|spec| {
            let is_sorted = spec.sort == Some(app.sort_by) && spec.label != "Memory";
            let label = if is_sorted {
                format!("{} {sort_arrow}", spec.label)
            } else {
                spec.label.to_string()
            };
            let style = if is_sorted {
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
            } else {
                Style::default()
                    .fg(theme.accent_secondary)
                    .add_modifier(Modifier::BOLD)
            };
            let line = if spec.right_align {
                Line::from(label).alignment(Alignment::Right)
            } else {
                Line::from(label)
            };
            Cell::from(line).style(style)
        })
        .collect();

    let header = Row::new(header_cells).height(1);

    let rows: Vec<Row> = app
        .rows
        .iter()
        .map(|entry| {
            let p = &entry.process;
            let dim = entry.is_filter_ancestor;
            let base_fg = if dim { theme.muted } else { theme.text };

            let mut cells: Vec<Cell> = Vec::with_capacity(cols.len());
            cells.push(
                Cell::from(Line::from(p.pid.to_string()).alignment(Alignment::Right))
                    .style(Style::default().fg(if dim { theme.muted } else { theme.accent_secondary })),
            );

            let display_name = if entry.tree_prefix.is_empty() {
                truncate_str(&p.name, name_col_width)
            } else {
                truncate_str(&format!("{}{}", entry.tree_prefix, p.name), name_col_width)
            };
            cells.push(Cell::from(display_name).style(Style::default().fg(base_fg)));

            if show_user {
                cells.push(
                    Cell::from(truncate_str(&p.user, 14)).style(Style::default().fg(theme.muted)),
                );
            }
            if show_state {
                let state_color = match p.status.as_str() {
                    "Run" => theme.ok,
                    "Zombie" | "Dead" => theme.danger,
                    "Stop" => theme.warn,
                    _ => theme.muted,
                };
                cells.push(Cell::from(p.status.as_str()).style(Style::default().fg(state_color)));
            }

            let cpu_color = if dim {
                theme.muted
            } else if p.cpu_usage >= 50.0 {
                theme.danger
            } else if p.cpu_usage >= 15.0 {
                theme.warn
            } else if p.cpu_usage >= 1.0 {
                theme.ok
            } else {
                theme.muted
            };
            cells.push(
                Cell::from(Line::from(format!("{:.1}%", p.cpu_usage)).alignment(Alignment::Right))
                    .style(Style::default().fg(cpu_color)),
            );

            let mem_color = if dim {
                theme.muted
            } else if p.memory_percent >= 25.0 {
                theme.danger
            } else if p.memory_percent >= 10.0 {
                theme.warn
            } else {
                base_fg
            };
            cells.push(
                Cell::from(
                    Line::from(format!("{:.1}%", p.memory_percent)).alignment(Alignment::Right),
                )
                .style(Style::default().fg(mem_color)),
            );

            if show_mem_bytes {
                cells.push(
                    Cell::from(
                        Line::from(format_bytes(p.memory_bytes)).alignment(Alignment::Right),
                    )
                    .style(Style::default().fg(base_fg)),
                );
            }

            if show_time {
                cells.push(
                    Cell::from(
                        Line::from(format_duration(p.run_time_secs)).alignment(Alignment::Right),
                    )
                    .style(Style::default().fg(theme.muted)),
                );
            }

            Row::new(cells).height(1)
        })
        .collect();

    let table = Table::new(rows, constraints)
        .header(header)
        .block(block)
        .column_spacing(1)
        .row_highlight_style(
            Style::default()
                .bg(theme.row_highlight_bg)
                .fg(theme.row_highlight_fg)
                .add_modifier(Modifier::BOLD),
        );

    frame.render_stateful_widget(table, area, &mut app.table_state);

    // Render vertical scrollbar along the right border.
    if app.rows.len() > app.geometry.table_body_area.height as usize {
        let mut scrollbar_state = ScrollbarState::new(app.rows.len())
            .position(app.table_state.selected().unwrap_or(0));
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("▲"))
            .end_symbol(Some("▼"))
            .thumb_style(Style::default().fg(theme.accent))
            .track_style(Style::default().fg(theme.border));
        frame.render_stateful_widget(
            scrollbar,
            area.inner(Margin {
                vertical: 1,
                horizontal: 0,
            }),
            &mut scrollbar_state,
        );
    }
}

fn render_footer(frame: &mut Frame, area: Rect, app: &App, theme: Theme) {
    if let Some(status) = app.active_status() {
        let bg = if status.is_error {
            theme.danger
        } else {
            theme.ok
        };
        let badge = if status.is_error { " ERR " } else { " OK " };
        let line = Line::from(vec![
            Span::styled(
                badge,
                Style::default()
                    .fg(Color::Black)
                    .bg(bg)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(" "),
            Span::styled(&status.text, Style::default().fg(bg).add_modifier(Modifier::BOLD)),
        ]);
        frame.render_widget(Paragraph::new(line), area);
        return;
    }

    let items: &[(&str, &str)] = &[
        ("↑↓/jk", "Nav"),
        ("/", "Filter"),
        ("Enter", "Info"),
        ("x/F9", "Kill"),
        ("X", "Force"),
        ("t", "Tree"),
        ("s", "Sort"),
        ("r", "Rev"),
        ("Space", "Pause"),
        ("c", "Theme"),
        ("?", "Help"),
        ("q", "Quit"),
    ];

    let mut spans = Vec::with_capacity(items.len() * 3);
    for (key, desc) in items {
        spans.push(Span::styled(
            format!(" {key} "),
            Style::default()
                .fg(theme.header_fg)
                .bg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(
            format!(" {desc} "),
            Style::default().fg(theme.text),
        ));
    }

    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_kill_modal(frame: &mut Frame, area: Rect, app: &App, theme: Theme) {
    let Some(target) = &app.kill_target else {
        return;
    };

    let popup = centered_rect(58, 11, area);
    frame.render_widget(Clear, popup);

    let signal_label = if target.is_self {
        "Exit mytop"
    } else if target.force {
        if cfg!(windows) {
            "TerminateProcess (Force)"
        } else {
            "SIGKILL (Force)"
        }
    } else if cfg!(windows) {
        "TerminateProcess"
    } else {
        "SIGTERM (Graceful)"
    };

    let accent = if target.force || target.is_self {
        theme.danger
    } else {
        theme.warn
    };

    let mut lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("  Process: ", Style::default().fg(theme.muted)),
            Span::styled(
                &target.name,
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!(" (PID {})", target.pid), Style::default().fg(theme.accent)),
        ]),
        Line::from(vec![
            Span::styled("  User:    ", Style::default().fg(theme.muted)),
            Span::raw(&target.user),
        ]),
        Line::from(vec![
            Span::styled("  Signal:  ", Style::default().fg(theme.muted)),
            Span::styled(
                signal_label,
                Style::default().fg(accent).add_modifier(Modifier::BOLD),
            ),
        ]),
    ];

    if target.is_self {
        lines.push(Line::from(Span::styled(
            "  Note: This is mytop itself — confirming will quit cleanly.",
            Style::default().fg(theme.warn),
        )));
    } else {
        lines.push(Line::from(""));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::raw("  "),
        Span::styled(
            " y / Enter ",
            Style::default()
                .fg(Color::Black)
                .bg(accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" Confirm   "),
        Span::styled(
            " f ",
            Style::default()
                .fg(Color::Black)
                .bg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" Toggle Force   "),
        Span::styled(
            " n / Esc ",
            Style::default()
                .fg(Color::Black)
                .bg(Color::Gray)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" Cancel"),
    ]));

    let block = Block::default()
        .title(Span::styled(
            " Confirm Process Termination ",
            Style::default().fg(accent).add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(accent));

    let para = Paragraph::new(lines)
        .block(block)
        .wrap(Wrap { trim: false });
    frame.render_widget(para, popup);
}

fn render_details_modal(frame: &mut Frame, area: Rect, app: &App, theme: Theme) {
    let popup = centered_rect(76, 19, area);
    frame.render_widget(Clear, popup);

    let block = Block::default()
        .title(Span::styled(
            " Process Inspector ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.accent));

    let Some(p) = app.inspected_process() else {
        let para = Paragraph::new("\n  Process has exited.\n\n  Press Esc or Enter to close.")
            .block(block)
            .style(Style::default().fg(theme.warn));
        frame.render_widget(para, popup);
        return;
    };

    let children = app.child_count(p.pid);
    let ppid_str = p
        .parent_pid
        .map(|id| id.to_string())
        .unwrap_or_else(|| "-".to_string());

    let kv = |k: &'static str, v: String, val_color: Color| -> Line<'static> {
        Line::from(vec![
            Span::styled(format!("  {k:<14}"), Style::default().fg(theme.muted)),
            Span::styled(v, Style::default().fg(val_color)),
        ])
    };

    let lines = vec![
        kv("Name:", p.name.clone(), Color::White),
        kv(
            "PID / PPID:",
            format!("{} / {}  (children: {children})", p.pid, ppid_str),
            theme.accent,
        ),
        kv(
            "User / State:",
            format!("{}  ·  {}", p.user, p.status),
            theme.text,
        ),
        kv(
            "CPU / Uptime:",
            format!("{:.2}%  ·  {}", p.cpu_usage, format_duration(p.run_time_secs)),
            theme.load_color(p.cpu_usage),
        ),
        kv(
            "Memory (RSS):",
            format!(
                "{} ({:.2}%)   Virtual: {}",
                format_bytes(p.memory_bytes),
                p.memory_percent,
                format_bytes(p.virtual_memory_bytes)
            ),
            theme.load_color(p.memory_percent),
        ),
        kv(
            "Disk I/O:",
            format!(
                "Read {}   Written {}",
                format_bytes(p.disk_read_bytes),
                format_bytes(p.disk_written_bytes)
            ),
            theme.text,
        ),
        kv("Executable:", p.exe.clone(), theme.accent_secondary),
        kv("Working Dir:", p.cwd.clone(), theme.text),
        Line::from(""),
        Line::from(Span::styled(
            "  Command Line:",
            Style::default().fg(theme.muted).add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            format!("  {}", p.cmd),
            Style::default().fg(Color::White),
        )),
        Line::from(""),
        Line::from(vec![
            Span::raw("  "),
            Span::styled(
                " x ",
                Style::default()
                    .fg(Color::Black)
                    .bg(theme.warn)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(" Terminate   "),
            Span::styled(
                " X ",
                Style::default()
                    .fg(Color::Black)
                    .bg(theme.danger)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(" Force Kill   "),
            Span::styled(
                " Esc / Enter ",
                Style::default()
                    .fg(Color::Black)
                    .bg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(" Close"),
        ]),
    ];

    let para = Paragraph::new(lines)
        .block(block)
        .wrap(Wrap { trim: false });
    frame.render_widget(para, popup);
}

fn render_help_modal(frame: &mut Frame, area: Rect, theme: Theme) {
    let popup = centered_rect(66, 22, area);
    frame.render_widget(Clear, popup);

    let row = |k: &'static str, d: &'static str| -> Line<'static> {
        Line::from(vec![
            Span::styled(
                format!("  {k:<18}"),
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(d, Style::default().fg(theme.text)),
        ])
    };

    let lines = vec![
        row("↑/↓, j/k", "Move selection up / down"),
        row("PgUp/Dn, ^U/^D", "Scroll by page"),
        row("Home/End, g/G", "Jump to top / bottom"),
        row("Enter / i", "Inspect selected process details"),
        row("/", "Filter by name, PID, user, or command"),
        row("Esc", "Clear filter / close popup"),
        row("x / F9 / Del", "Terminate process (graceful)"),
        row("X", "Force kill process"),
        row("t", "Toggle process tree view"),
        row("s / r", "Cycle sort column / Reverse sort order"),
        row("1..6", "Sort by PID, Name, User, CPU%, MEM%, Time"),
        row("Space / p", "Pause / resume live updates"),
        row("I", "Toggle CPU% normalized vs per-core (Irix)"),
        row("+ / -", "Slow down / speed up refresh interval"),
        row("F5 / R", "Refresh immediately"),
        row("c", "Cycle color theme"),
        row("Mouse", "Scroll, click row, double-click info, click header sort"),
        row("q / Ctrl+C", "Quit mytop"),
        Line::from(""),
        Line::from(Span::styled(
            "  Press Esc, ?, or Enter to close",
            Style::default().fg(theme.muted),
        )),
    ];

    let block = Block::default()
        .title(Span::styled(
            " mytop Help & Shortcuts ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.accent));

    frame.render_widget(Paragraph::new(lines).block(block), popup);
}

fn centered_rect(max_w: u16, max_h: u16, area: Rect) -> Rect {
    let w = max_w.min(area.width.saturating_sub(2)).max(10);
    let h = max_h.min(area.height.saturating_sub(2)).max(5);
    let x = area.x + area.width.saturating_sub(w) / 2;
    let y = area.y + area.height.saturating_sub(h) / 2;
    Rect::new(x, y, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    #[test]
    fn renders_cleanly_across_sizes_and_modals() {
        let mut app = App::new(1500, SortColumn::Cpu, false, false, String::new());

        for (w, h) in [(10, 4), (40, 12), (80, 24), (140, 40)] {
            let backend = TestBackend::new(w, h);
            let mut terminal = Terminal::new(backend).unwrap();
            terminal.draw(|f| render(f, &mut app)).unwrap();
        }

        let backend = TestBackend::new(120, 36);
        let mut terminal = Terminal::new(backend).unwrap();

        app.tree_view = true;
        app.rebuild_rows();
        terminal.draw(|f| render(f, &mut app)).unwrap();

        app.mode = InputMode::Search;
        app.filter = "a".to_string();
        app.rebuild_rows();
        terminal.draw(|f| render(f, &mut app)).unwrap();

        app.mode = InputMode::Help;
        terminal.draw(|f| render(f, &mut app)).unwrap();

        app.open_details();
        terminal.draw(|f| render(f, &mut app)).unwrap();

        app.open_kill_modal(false);
        terminal.draw(|f| render(f, &mut app)).unwrap();
    }
}
