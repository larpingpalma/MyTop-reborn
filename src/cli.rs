use clap::Parser;

use crate::app::{MAX_INTERVAL_MS, MIN_INTERVAL_MS, SortColumn};

/// mytop — a fast, modern, cross-platform TUI system & process monitor.
#[derive(Debug, Parser)]
#[command(name = "mytop", version, about)]
pub struct Cli {
    /// Refresh interval in milliseconds (250..10000).
    #[arg(short, long, default_value_t = 1500, value_parser = parse_interval)]
    pub interval: u64,

    /// Initial sort column.
    #[arg(short, long, value_enum, default_value_t = SortColumn::Cpu)]
    pub sort: SortColumn,

    /// Reverse the default sort order.
    #[arg(short, long, default_value_t = false)]
    pub reverse: bool,

    /// Start in hierarchical process tree mode.
    #[arg(short, long, default_value_t = false)]
    pub tree: bool,

    /// Initial search filter (matches process name, PID, user, or command line).
    #[arg(short, long, default_value = "")]
    pub filter: String,

    /// Disable mouse capture (useful if you prefer native terminal text selection).
    #[arg(long, default_value_t = false)]
    pub no_mouse: bool,
}

fn parse_interval(s: &str) -> Result<u64, String> {
    let val: u64 = s
        .parse()
        .map_err(|_| format!("'{s}' is not a valid positive integer"))?;
    if !(MIN_INTERVAL_MS..=MAX_INTERVAL_MS).contains(&val) {
        return Err(format!(
            "interval must be between {MIN_INTERVAL_MS} and {MAX_INTERVAL_MS} ms"
        ));
    }
    Ok(val)
}
