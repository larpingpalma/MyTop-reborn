use std::cmp::Ordering;
use std::collections::HashSet;
use std::time::{Duration, Instant};

use clap::ValueEnum;
use ratatui::layout::Rect;
use ratatui::widgets::TableState;

use crate::monitor::{KillOutcome, ProcessInfo, SystemMonitor, SystemSnapshot};
use crate::theme::{THEMES, Theme};
use crate::tree::{DisplayRow, build_process_tree};

pub const MIN_INTERVAL_MS: u64 = 250;
pub const MAX_INTERVAL_MS: u64 = 10_000;
const STATUS_TTL: Duration = Duration::from_secs(4);

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SortColumn {
    Pid,
    Name,
    User,
    Cpu,
    Mem,
    Time,
}

impl SortColumn {
    pub fn next(self) -> Self {
        match self {
            Self::Cpu => Self::Mem,
            Self::Mem => Self::Pid,
            Self::Pid => Self::Name,
            Self::Name => Self::User,
            Self::User => Self::Time,
            Self::Time => Self::Cpu,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pid => "PID",
            Self::Name => "Name",
            Self::User => "User",
            Self::Cpu => "CPU%",
            Self::Mem => "MEM%",
            Self::Time => "Time",
        }
    }

    pub fn default_descending(self) -> bool {
        matches!(self, Self::Cpu | Self::Mem | Self::Time)
    }
}

#[derive(Debug, Clone)]
pub struct KillTarget {
    pub pid: u32,
    pub name: String,
    pub user: String,
    pub force: bool,
    pub is_self: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputMode {
    Normal,
    Search,
    ConfirmKill,
    Details,
    Help,
}

#[derive(Debug, Clone)]
pub struct StatusNotice {
    pub text: String,
    pub is_error: bool,
    pub created_at: Instant,
}

/// Interactive column hitboxes recorded during render so mouse clicks sort the exact clicked column.
#[derive(Debug, Clone, Default)]
pub struct LayoutGeometry {
    pub table_header_area: Rect,
    pub table_body_area: Rect,
    pub column_hitboxes: Vec<(u16, u16, SortColumn)>,
}

pub struct App {
    pub monitor: SystemMonitor,
    pub snapshot: SystemSnapshot,
    pub rows: Vec<DisplayRow>,
    pub table_state: TableState,
    pub selected_pid: Option<u32>,

    pub sort_by: SortColumn,
    pub sort_desc: bool,
    pub tree_view: bool,
    pub paused: bool,

    pub filter: String,
    pub mode: InputMode,
    pub kill_target: Option<KillTarget>,
    pub detail_pid: Option<u32>,
    pub status: Option<StatusNotice>,

    pub refresh_interval: Duration,
    pub last_refresh: Instant,
    pub theme_idx: usize,
    pub should_quit: bool,
    pub geometry: LayoutGeometry,
    pub last_click: Option<(Instant, u32)>,
}

impl App {
    pub fn new(
        interval_ms: u64,
        sort_by: SortColumn,
        reverse_sort: bool,
        tree_view: bool,
        initial_filter: String,
    ) -> Self {
        let mut monitor = SystemMonitor::new();
        let snapshot = monitor.refresh();
        let sort_desc = if reverse_sort {
            !sort_by.default_descending()
        } else {
            sort_by.default_descending()
        };

        let mut app = Self {
            monitor,
            snapshot,
            rows: Vec::new(),
            table_state: TableState::default(),
            selected_pid: None,
            sort_by,
            sort_desc,
            tree_view,
            paused: false,
            filter: initial_filter,
            mode: InputMode::Normal,
            kill_target: None,
            detail_pid: None,
            status: None,
            refresh_interval: Duration::from_millis(
                interval_ms.clamp(MIN_INTERVAL_MS, MAX_INTERVAL_MS),
            ),
            last_refresh: Instant::now(),
            theme_idx: 0,
            should_quit: false,
            geometry: LayoutGeometry::default(),
            last_click: None,
        };

        app.rebuild_rows();
        app
    }

    pub fn theme(&self) -> Theme {
        THEMES[self.theme_idx % THEMES.len()]
    }

    pub fn cycle_theme(&mut self) {
        self.theme_idx = (self.theme_idx + 1) % THEMES.len();
        let name = self.theme().name;
        self.set_status(format!("Theme: {name}"), false);
    }

    pub fn set_status(&mut self, text: impl Into<String>, is_error: bool) {
        self.status = Some(StatusNotice {
            text: text.into(),
            is_error,
            created_at: Instant::now(),
        });
    }

    pub fn active_status(&self) -> Option<&StatusNotice> {
        self.status
            .as_ref()
            .filter(|s| s.created_at.elapsed() < STATUS_TTL)
    }

    pub fn refresh_now(&mut self) {
        self.snapshot = self.monitor.refresh();
        self.last_refresh = Instant::now();
        self.rebuild_rows();
    }

    pub fn maybe_refresh(&mut self) {
        if !self.paused && self.last_refresh.elapsed() >= self.refresh_interval {
            self.refresh_now();
        }
    }

    pub fn rebuild_rows(&mut self) {
        let query = self.filter.trim().to_lowercase();
        let sort_by = self.sort_by;
        let sort_desc = self.sort_desc;

        let cmp = |a: &ProcessInfo, b: &ProcessInfo| compare_processes(a, b, sort_by, sort_desc);

        if self.tree_view {
            let matched_pids: Option<HashSet<u32>> = if query.is_empty() {
                None
            } else {
                Some(
                    self.snapshot
                        .processes
                        .iter()
                        .filter(|p| matches_filter(p, &query))
                        .map(|p| p.pid)
                        .collect(),
                )
            };
            self.rows = build_process_tree(&self.snapshot.processes, matched_pids.as_ref(), cmp);
        } else {
            let mut filtered: Vec<&ProcessInfo> = self
                .snapshot
                .processes
                .iter()
                .filter(|p| query.is_empty() || matches_filter(p, &query))
                .collect();
            filtered.sort_by(|a, b| cmp(a, b));
            self.rows = filtered
                .into_iter()
                .map(|p| DisplayRow {
                    process: p.clone(),
                    tree_prefix: String::new(),
                    is_filter_ancestor: false,
                })
                .collect();
        }

        // Preserve PID-sticky selection across refreshes and re-sorts.
        if self.rows.is_empty() {
            self.table_state.select(None);
            self.selected_pid = None;
        } else if let Some(target_pid) = self.selected_pid
            && let Some(idx) = self.rows.iter().position(|r| r.process.pid == target_pid)
        {
            self.table_state.select(Some(idx));
        } else {
            let fallback = self
                .table_state
                .selected()
                .unwrap_or(0)
                .min(self.rows.len() - 1);
            self.table_state.select(Some(fallback));
            self.selected_pid = Some(self.rows[fallback].process.pid);
        }
    }

    pub fn selected_process(&self) -> Option<&ProcessInfo> {
        let idx = self.table_state.selected()?;
        self.rows.get(idx).map(|r| &r.process)
    }

    pub fn inspected_process(&self) -> Option<&ProcessInfo> {
        let pid = self.detail_pid.or(self.selected_pid)?;
        self.snapshot.processes.iter().find(|p| p.pid == pid)
    }

    pub fn child_count(&self, pid: u32) -> usize {
        self.snapshot
            .processes
            .iter()
            .filter(|p| p.parent_pid == Some(pid))
            .count()
    }

    pub fn select_index(&mut self, idx: usize) {
        if self.rows.is_empty() {
            self.table_state.select(None);
            self.selected_pid = None;
            return;
        }
        let clamped = idx.min(self.rows.len() - 1);
        self.table_state.select(Some(clamped));
        self.selected_pid = Some(self.rows[clamped].process.pid);
    }

    pub fn move_selection(&mut self, delta: isize) {
        if self.rows.is_empty() {
            return;
        }
        let current = self.table_state.selected().unwrap_or(0) as isize;
        let next = (current + delta).clamp(0, self.rows.len() as isize - 1) as usize;
        self.select_index(next);
    }

    pub fn select_first(&mut self) {
        self.select_index(0);
    }

    pub fn select_last(&mut self) {
        if !self.rows.is_empty() {
            self.select_index(self.rows.len() - 1);
        }
    }

    pub fn page_size(&self) -> isize {
        self.geometry.table_body_area.height.saturating_sub(1).max(1) as isize
    }

    pub fn set_sort(&mut self, col: SortColumn) {
        if self.sort_by == col {
            self.sort_desc = !self.sort_desc;
        } else {
            self.sort_by = col;
            self.sort_desc = col.default_descending();
        }
        self.rebuild_rows();
    }

    pub fn cycle_sort(&mut self) {
        let next = self.sort_by.next();
        self.sort_by = next;
        self.sort_desc = next.default_descending();
        self.rebuild_rows();
    }

    pub fn reverse_sort(&mut self) {
        self.sort_desc = !self.sort_desc;
        self.rebuild_rows();
    }

    pub fn toggle_tree(&mut self) {
        self.tree_view = !self.tree_view;
        self.rebuild_rows();
        self.set_status(
            if self.tree_view {
                "Tree view enabled"
            } else {
                "Flat list view enabled"
            },
            false,
        );
    }

    pub fn toggle_pause(&mut self) {
        self.paused = !self.paused;
        self.set_status(
            if self.paused {
                "Updates paused (Space/p to resume)"
            } else {
                "Updates resumed"
            },
            false,
        );
        if !self.paused {
            self.refresh_now();
        }
    }

    pub fn toggle_cpu_mode(&mut self) {
        self.monitor.toggle_normalize_cpu();
        let msg = if self.monitor.normalize_cpu() {
            "CPU% mode: Normalized (0-100% total)"
        } else {
            "CPU% mode: Irix (per-core, can exceed 100%)"
        };
        self.refresh_now();
        self.set_status(msg, false);
    }

    pub fn adjust_interval(&mut self, delta_ms: i64) {
        let current = self.refresh_interval.as_millis() as i64;
        let next = (current + delta_ms).clamp(MIN_INTERVAL_MS as i64, MAX_INTERVAL_MS as i64) as u64;
        self.refresh_interval = Duration::from_millis(next);
        self.set_status(format!("Refresh interval: {:.2}s", next as f64 / 1000.0), false);
    }

    pub fn open_kill_modal(&mut self, force: bool) {
        let Some(proc_) = self.selected_process().cloned() else {
            return;
        };
        let is_self = proc_.pid == std::process::id();
        self.kill_target = Some(KillTarget {
            pid: proc_.pid,
            name: proc_.name,
            user: proc_.user,
            force,
            is_self,
        });
        self.mode = InputMode::ConfirmKill;
    }

    pub fn confirm_kill(&mut self) {
        let Some(target) = self.kill_target.take() else {
            self.mode = InputMode::Normal;
            return;
        };
        self.mode = InputMode::Normal;

        if target.is_self {
            self.should_quit = true;
            return;
        }

        let (outcome, msg) = self.monitor.kill_process(target.pid, target.force);
        let is_error = matches!(outcome, KillOutcome::AccessDenied | KillOutcome::NotFound);
        self.set_status(msg, is_error);
        if !is_error && !self.paused {
            self.refresh_now();
        }
    }

    pub fn open_details(&mut self) {
        if let Some(proc_) = self.selected_process() {
            self.detail_pid = Some(proc_.pid);
            self.mode = InputMode::Details;
        }
    }

    pub fn handle_mouse_click(&mut self, col: u16, row: u16) {
        if self.mode != InputMode::Normal {
            // Clicking outside a modal dismisses Help or Details cleanly.
            if matches!(self.mode, InputMode::Help | InputMode::Details) {
                self.mode = InputMode::Normal;
            }
            return;
        }

        // Column header click -> sort / reverse.
        let hdr = self.geometry.table_header_area;
        if row >= hdr.y && row < hdr.y + hdr.height && col >= hdr.x && col < hdr.x + hdr.width {
            for &(x0, x1, sort_col) in &self.geometry.column_hitboxes {
                if col >= x0 && col < x1 {
                    self.set_sort(sort_col);
                    return;
                }
            }
        }

        // Table body click -> select row (double-click opens details).
        let body = self.geometry.table_body_area;
        if row >= body.y && row < body.y + body.height && col >= body.x && col < body.x + body.width
        {
            let relative = (row - body.y) as usize;
            let idx = self.table_state.offset() + relative;
            if idx < self.rows.len() {
                let clicked_pid = self.rows[idx].process.pid;
                self.select_index(idx);

                let now = Instant::now();
                if let Some((prev_time, prev_pid)) = self.last_click
                    && prev_pid == clicked_pid
                    && now.duration_since(prev_time) < Duration::from_millis(400)
                {
                    self.last_click = None;
                    self.open_details();
                    return;
                }
                self.last_click = Some((now, clicked_pid));
            }
        }
    }
}

pub fn matches_filter(proc_: &ProcessInfo, query_lower: &str) -> bool {
    proc_.name.to_lowercase().contains(query_lower)
        || proc_.user.to_lowercase().contains(query_lower)
        || proc_.cmd.to_lowercase().contains(query_lower)
        || proc_.pid.to_string().contains(query_lower)
}

pub fn compare_processes(
    a: &ProcessInfo,
    b: &ProcessInfo,
    sort_by: SortColumn,
    desc: bool,
) -> Ordering {
    let ord = match sort_by {
        SortColumn::Pid => a.pid.cmp(&b.pid),
        SortColumn::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        SortColumn::User => a.user.to_lowercase().cmp(&b.user.to_lowercase()),
        SortColumn::Cpu => a
            .cpu_usage
            .partial_cmp(&b.cpu_usage)
            .unwrap_or(Ordering::Equal),
        SortColumn::Mem => a.memory_bytes.cmp(&b.memory_bytes),
        SortColumn::Time => a.run_time_secs.cmp(&b.run_time_secs),
    };

    let primary = if desc { ord.reverse() } else { ord };
    primary.then_with(|| a.pid.cmp(&b.pid))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_proc(pid: u32, name: &str, user: &str, cpu: f32, mem: u64) -> ProcessInfo {
        ProcessInfo {
            pid,
            parent_pid: None,
            name: name.to_string(),
            user: user.to_string(),
            status: "Run".to_string(),
            cpu_usage: cpu,
            memory_bytes: mem,
            memory_percent: 1.0,
            virtual_memory_bytes: mem * 2,
            run_time_secs: 42,
            cmd: format!("/usr/bin/{name} --flag"),
            exe: format!("/usr/bin/{name}"),
            cwd: "/".to_string(),
            disk_read_bytes: 0,
            disk_written_bytes: 0,
        }
    }

    #[test]
    fn filter_matches_name_user_pid_and_cmd() {
        let p = sample_proc(4242, "firefox", "alice", 12.5, 500_000);
        assert!(matches_filter(&p, "fire"));
        assert!(matches_filter(&p, "alice"));
        assert!(matches_filter(&p, "4242"));
        assert!(matches_filter(&p, "--flag"));
        assert!(!matches_filter(&p, "chrome"));
    }

    #[test]
    fn sort_orders_with_deterministic_pid_tiebreaker() {
        let a = sample_proc(10, "beta", "root", 10.0, 200);
        let b = sample_proc(5, "alpha", "root", 10.0, 400);

        // Equal CPU -> lower PID first as deterministic tiebreaker.
        assert_eq!(
            compare_processes(&a, &b, SortColumn::Cpu, true),
            Ordering::Greater
        );
        assert_eq!(
            compare_processes(&a, &b, SortColumn::Mem, true),
            Ordering::Greater
        );
        assert_eq!(
            compare_processes(&a, &b, SortColumn::Name, false),
            Ordering::Greater
        );
    }
}
