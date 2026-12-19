use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use crate::monitor::ProcessInfo;

#[derive(Debug, Clone)]
pub struct DisplayRow {
    pub process: ProcessInfo,
    pub tree_prefix: String,
    pub is_filter_ancestor: bool,
}

/// Build an indented parent-child process tree while respecting the active sort comparator.
///
/// If `matched_pids` is `Some(set)`, only matching processes and their ancestor chain are kept
/// so the hierarchy remains legible while filtering.
pub fn build_process_tree<F>(
    processes: &[ProcessInfo],
    matched_pids: Option<&HashSet<u32>>,
    compare: F,
) -> Vec<DisplayRow>
where
    F: Fn(&ProcessInfo, &ProcessInfo) -> Ordering,
{
    let by_pid: HashMap<u32, &ProcessInfo> = processes.iter().map(|p| (p.pid, p)).collect();

    // Determine which PIDs should be included when filtering in tree mode.
    let included: Option<HashSet<u32>> = matched_pids.map(|matches| {
        let mut keep = HashSet::with_capacity(matches.len() * 2);
        for &pid in matches {
            let mut cur = Some(pid);
            let mut guard = 0usize;
            while let Some(id) = cur {
                if !keep.insert(id) || guard > 256 {
                    break;
                }
                guard += 1;
                cur = by_pid
                    .get(&id)
                    .and_then(|p| p.parent_pid)
                    .filter(|ppid| *ppid != id && by_pid.contains_key(ppid));
            }
        }
        keep
    });

    let mut children: HashMap<u32, Vec<&ProcessInfo>> = HashMap::new();
    let mut roots: Vec<&ProcessInfo> = Vec::new();

    for proc_ in processes {
        if let Some(ref keep) = included
            && !keep.contains(&proc_.pid)
        {
            continue;
        }

        let valid_parent = proc_.parent_pid.filter(|ppid| {
            *ppid != proc_.pid
                && by_pid.contains_key(ppid)
                && included.as_ref().is_none_or(|k| k.contains(ppid))
        });

        match valid_parent {
            Some(ppid) => children.entry(ppid).or_default().push(proc_),
            None => roots.push(proc_),
        }
    }

    roots.sort_by(|a, b| compare(a, b));
    for list in children.values_mut() {
        list.sort_by(|a, b| compare(a, b));
    }

    let mut rows = Vec::with_capacity(processes.len());
    let mut visited = HashSet::with_capacity(processes.len());

    fn dfs(
        proc_: &ProcessInfo,
        children: &HashMap<u32, Vec<&ProcessInfo>>,
        matched_pids: Option<&HashSet<u32>>,
        prefix: String,
        child_indent: String,
        visited: &mut HashSet<u32>,
        rows: &mut Vec<DisplayRow>,
    ) {
        if !visited.insert(proc_.pid) {
            return;
        }
        let is_filter_ancestor = matched_pids.is_some_and(|m| !m.contains(&proc_.pid));
        rows.push(DisplayRow {
            process: proc_.clone(),
            tree_prefix: prefix,
            is_filter_ancestor,
        });

        if let Some(kids) = children.get(&proc_.pid) {
            let last_idx = kids.len().saturating_sub(1);
            for (i, kid) in kids.iter().enumerate() {
                let is_last = i == last_idx;
                let branch = if is_last { "└─ " } else { "├─ " };
                let next_indent = if is_last { "   " } else { "│  " };
                dfs(
                    kid,
                    children,
                    matched_pids,
                    format!("{child_indent}{branch}"),
                    format!("{child_indent}{next_indent}"),
                    visited,
                    rows,
                );
            }
        }
    }

    for root in roots {
        dfs(
            root,
            &children,
            matched_pids,
            String::new(),
            String::new(),
            &mut visited,
            &mut rows,
        );
    }

    // Safety net for any disconnected cycle among processes.
    for proc_ in processes {
        if let Some(ref keep) = included
            && !keep.contains(&proc_.pid)
        {
            continue;
        }
        if !visited.contains(&proc_.pid) {
            dfs(
                proc_,
                &children,
                matched_pids,
                String::new(),
                String::new(),
                &mut visited,
                &mut rows,
            );
        }
    }

    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_proc(pid: u32, ppid: Option<u32>, name: &str, cpu: f32) -> ProcessInfo {
        ProcessInfo {
            pid,
            parent_pid: ppid,
            name: name.to_string(),
            user: "user".to_string(),
            status: "Run".to_string(),
            cpu_usage: cpu,
            memory_bytes: 1024,
            memory_percent: 0.1,
            virtual_memory_bytes: 2048,
            run_time_secs: 10,
            cmd: name.to_string(),
            exe: "-".to_string(),
            cwd: "-".to_string(),
            disk_read_bytes: 0,
            disk_written_bytes: 0,
        }
    }

    #[test]
    fn builds_hierarchy_and_sorts_siblings() {
        let procs = vec![
            fake_proc(1, None, "init", 1.0),
            fake_proc(10, Some(1), "low", 2.0),
            fake_proc(20, Some(1), "high", 25.0),
            fake_proc(30, Some(20), "child", 5.0),
        ];

        let rows = build_process_tree(&procs, None, |a, b| {
            b.cpu_usage
                .partial_cmp(&a.cpu_usage)
                .unwrap_or(Ordering::Equal)
        });

        let summary: Vec<(u32, &str)> = rows
            .iter()
            .map(|r| (r.process.pid, r.tree_prefix.as_str()))
            .collect();

        assert_eq!(
            summary,
            vec![
                (1, ""),
                (20, "├─ "),
                (30, "│  └─ "),
                (10, "└─ "),
            ]
        );
    }

    #[test]
    fn preserves_ancestors_when_filtering() {
        let procs = vec![
            fake_proc(1, None, "init", 0.0),
            fake_proc(2, Some(1), "shell", 0.0),
            fake_proc(3, Some(2), "rust-analyzer", 12.0),
            fake_proc(4, Some(1), "unrelated", 5.0),
        ];

        let matches: HashSet<u32> = [3].into_iter().collect();
        let rows = build_process_tree(&procs, Some(&matches), |a, b| a.pid.cmp(&b.pid));

        let pids: Vec<(u32, bool)> = rows
            .iter()
            .map(|r| (r.process.pid, r.is_filter_ancestor))
            .collect();
        assert_eq!(pids, vec![(1, true), (2, true), (3, false)]);
    }

    #[test]
    fn handles_cycles_without_infinite_recursion() {
        let procs = vec![
            fake_proc(1, Some(2), "a", 1.0),
            fake_proc(2, Some(1), "b", 2.0),
        ];

        let rows = build_process_tree(&procs, None, |a, b| a.pid.cmp(&b.pid));
        assert_eq!(rows.len(), 2);
    }
}
