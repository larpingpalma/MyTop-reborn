use std::collections::VecDeque;
use sysinfo::{
    CpuRefreshKind, MemoryRefreshKind, Pid, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate,
    RefreshKind, Signal, System, UpdateKind, Users,
};

const HISTORY_LEN: usize = 60;

#[derive(Debug, Clone)]
pub struct ProcessInfo {
    pub pid: u32,
    pub parent_pid: Option<u32>,
    pub name: String,
    pub user: String,
    pub status: String,
    pub cpu_usage: f32,
    pub memory_bytes: u64,
    pub memory_percent: f32,
    pub virtual_memory_bytes: u64,
    pub run_time_secs: u64,
    pub cmd: String,
    pub exe: String,
    pub cwd: String,
    pub disk_read_bytes: u64,
    pub disk_written_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct SystemSnapshot {
    pub hostname: String,
    pub os_name: String,
    pub uptime_secs: u64,
    pub load_avg: Option<(f64, f64, f64)>,
    pub global_cpu: f32,
    pub per_core_cpu: Vec<f32>,
    pub cpu_history: Vec<u64>,
    pub mem_used: u64,
    pub mem_total: u64,
    pub mem_available: u64,
    pub mem_history: Vec<u64>,
    pub swap_used: u64,
    pub swap_total: u64,
    pub total_processes: usize,
    pub running_processes: usize,
    pub processes: Vec<ProcessInfo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KillOutcome {
    Terminated,
    ForceKilled,
    NotFound,
    AccessDenied,
}

pub struct SystemMonitor {
    system: System,
    users: Users,
    cpu_history: VecDeque<u64>,
    mem_history: VecDeque<u64>,
    hostname: String,
    os_name: String,
    normalize_cpu: bool,
}

impl SystemMonitor {
    pub fn new() -> Self {
        let refresh = RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::everything())
            .with_memory(MemoryRefreshKind::everything())
            .with_processes(process_refresh_kind());

        let mut system = System::new_with_specifics(refresh);
        let users = Users::new_with_refreshed_list();

        // Prime CPU counters so the first real UI sample has meaningful deltas.
        system.refresh_cpu_usage();
        system.refresh_processes_specifics(ProcessesToUpdate::All, true, process_refresh_kind());

        let hostname = System::host_name().unwrap_or_else(|| "localhost".to_string());
        let os_name = System::long_os_version()
            .or_else(System::name)
            .unwrap_or_else(|| std::env::consts::OS.to_string());

        Self {
            system,
            users,
            cpu_history: VecDeque::from(vec![0; HISTORY_LEN]),
            mem_history: VecDeque::from(vec![0; HISTORY_LEN]),
            hostname,
            os_name,
            normalize_cpu: true,
        }
    }

    pub fn normalize_cpu(&self) -> bool {
        self.normalize_cpu
    }

    pub fn toggle_normalize_cpu(&mut self) {
        self.normalize_cpu = !self.normalize_cpu;
    }

    pub fn refresh(&mut self) -> SystemSnapshot {
        self.system.refresh_cpu_usage();
        self.system.refresh_memory();
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            process_refresh_kind(),
        );

        let global_cpu = self.system.global_cpu_usage().clamp(0.0, 100.0);
        let per_core_cpu: Vec<f32> = self
            .system
            .cpus()
            .iter()
            .map(|c| c.cpu_usage().clamp(0.0, 100.0))
            .collect();
        let cpu_divisor = if self.normalize_cpu {
            per_core_cpu.len().max(1) as f32
        } else {
            1.0
        };

        let mem_total = self.system.total_memory();
        let mem_used = self.system.used_memory();
        let mem_available = self.system.available_memory();
        let swap_total = self.system.total_swap();
        let swap_used = self.system.used_swap();

        let mem_pct = if mem_total > 0 {
            ((mem_used as f64 / mem_total as f64) * 100.0).round() as u64
        } else {
            0
        };

        push_history(&mut self.cpu_history, global_cpu.round() as u64);
        push_history(&mut self.mem_history, mem_pct.min(100));

        let mut running_processes = 0usize;
        let mut processes = Vec::with_capacity(self.system.processes().len());

        for (pid, proc_) in self.system.processes() {
            let status = proc_.status();
            if matches!(status, ProcessStatus::Run) {
                running_processes += 1;
            }

            let memory_bytes = proc_.memory();
            let memory_percent = if mem_total > 0 {
                (memory_bytes as f64 / mem_total as f64 * 100.0) as f32
            } else {
                0.0
            };

            let user = proc_
                .user_id()
                .and_then(|uid| {
                    self.users
                        .get_user_by_id(uid)
                        .map(|u| u.name().to_string())
                        .or_else(|| Some(uid.to_string()))
                })
                .unwrap_or_else(|| "-".to_string());

            let name = proc_.name().to_string_lossy().into_owned();
            let cmd = if proc_.cmd().is_empty() {
                name.clone()
            } else {
                proc_
                    .cmd()
                    .iter()
                    .map(|part| part.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join(" ")
            };

            let exe = proc_
                .exe()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "-".to_string());
            let cwd = proc_
                .cwd()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "-".to_string());

            let disk = proc_.disk_usage();

            processes.push(ProcessInfo {
                pid: pid.as_u32(),
                parent_pid: proc_.parent().map(|p| p.as_u32()),
                name,
                user,
                status: short_status(status).to_string(),
                cpu_usage: proc_.cpu_usage() / cpu_divisor,
                memory_bytes,
                memory_percent,
                virtual_memory_bytes: proc_.virtual_memory(),
                run_time_secs: proc_.run_time(),
                cmd,
                exe,
                cwd,
                disk_read_bytes: disk.total_read_bytes,
                disk_written_bytes: disk.total_written_bytes,
            });
        }

        let load = System::load_average();
        let load_avg = if cfg!(windows) && load.one == 0.0 && load.five == 0.0 && load.fifteen == 0.0
        {
            None
        } else {
            Some((load.one, load.five, load.fifteen))
        };

        SystemSnapshot {
            hostname: self.hostname.clone(),
            os_name: self.os_name.clone(),
            uptime_secs: System::uptime(),
            load_avg,
            global_cpu,
            per_core_cpu,
            cpu_history: self.cpu_history.iter().copied().collect(),
            mem_used,
            mem_total,
            mem_available,
            mem_history: self.mem_history.iter().copied().collect(),
            swap_used,
            swap_total,
            total_processes: processes.len(),
            running_processes,
            processes,
        }
    }

    /// Terminate (`force = false`) or forcefully kill (`force = true`) a process cross-platform.
    ///
    /// On Unix, graceful kill sends `SIGTERM` and force kill sends `SIGKILL`.
    /// On Windows, where POSIX `SIGTERM` is unavailable, both fall back cleanly to `TerminateProcess`.
    pub fn kill_process(&mut self, pid_u32: u32, force: bool) -> (KillOutcome, String) {
        let pid = Pid::from_u32(pid_u32);
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            true,
            ProcessRefreshKind::nothing(),
        );

        let Some(proc_) = self.system.process(pid) else {
            return (
                KillOutcome::NotFound,
                format!("Process {pid_u32} no longer exists"),
            );
        };

        let proc_name = proc_.name().to_string_lossy().into_owned();

        if force {
            if proc_.kill_with(Signal::Kill).unwrap_or_else(|| proc_.kill()) {
                return (
                    KillOutcome::ForceKilled,
                    format!("Force-killed {proc_name} (PID {pid_u32})"),
                );
            }
            return (
                KillOutcome::AccessDenied,
                format!("Access denied killing {proc_name} (PID {pid_u32})"),
            );
        }

        match proc_.kill_with(Signal::Term) {
            Some(true) => (
                KillOutcome::Terminated,
                format!("Sent SIGTERM to {proc_name} (PID {pid_u32})"),
            ),
            Some(false) => (
                KillOutcome::AccessDenied,
                format!("Access denied terminating {proc_name} (PID {pid_u32})"),
            ),
            None => {
                // Platform without POSIX SIGTERM (e.g. Windows): use native process termination.
                if proc_.kill() {
                    (
                        KillOutcome::Terminated,
                        format!("Terminated {proc_name} (PID {pid_u32})"),
                    )
                } else {
                    (
                        KillOutcome::AccessDenied,
                        format!("Access denied terminating {proc_name} (PID {pid_u32})"),
                    )
                }
            }
        }
    }
}

fn process_refresh_kind() -> ProcessRefreshKind {
    ProcessRefreshKind::nothing()
        .with_cpu()
        .with_memory()
        .with_disk_usage()
        .with_user(UpdateKind::OnlyIfNotSet)
        .with_cmd(UpdateKind::OnlyIfNotSet)
        .with_exe(UpdateKind::OnlyIfNotSet)
        .with_cwd(UpdateKind::OnlyIfNotSet)
}

fn push_history(buf: &mut VecDeque<u64>, val: u64) {
    if buf.len() >= HISTORY_LEN {
        buf.pop_front();
    }
    buf.push_back(val);
}

fn short_status(status: ProcessStatus) -> &'static str {
    match status {
        ProcessStatus::Run => "Run",
        ProcessStatus::Sleep => "Sleep",
        ProcessStatus::Idle => "Idle",
        ProcessStatus::Stop => "Stop",
        ProcessStatus::Zombie => "Zombie",
        ProcessStatus::Dead => "Dead",
        ProcessStatus::UninterruptibleDiskSleep => "Disk",
        ProcessStatus::Parked => "Parked",
        ProcessStatus::Tracing => "Trace",
        ProcessStatus::Wakekill => "Wake",
        ProcessStatus::Waking => "Waking",
        ProcessStatus::LockBlocked => "Lock",
        _ => "Other",
    }
}
