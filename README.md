# MyTop

[![Rust](https://img.shields.io/badge/Rust-2024-DEA584?logo=rust&logoColor=white)](https://www.rust-lang.org/)
![Platform](https://img.shields.io/badge/Platform-Linux%20%7C%20Windows%20%7C%20macOS-FCC624?logo=linux&logoColor=black)
![Interface](https://img.shields.io/badge/Interface-terminal-2E7D32)
![License: GPL-3.0](https://img.shields.io/badge/License-GPL--3.0-blue)

**A fast, modern, cross-platform terminal task manager in Rust — live system telemetry, process tree, instant search and safe process control in one clean TUI.**

Reborn from an earlier Python + `curses` task manager, MyTop is rewritten from scratch in
Rust to run natively across Linux, Windows and macOS with no runtime dependencies. It pairs
a live CPU, memory and swap dashboard (with per-core activity meters and rolling sparklines)
with a responsive, PID-sticky process table that keeps your selection locked onto the exact
process you picked even as usage shifts beneath it.

> **Built with AI assistance.** This project was "vibecoded": designed, implemented and
> iterated through a conversation with Antigravity. It is a real, tested Rust CLI tool,
> but it is also an experiment in what can be built that way — so read the code with that
> in mind, and please open an issue if you find something odd.

## Features

- **Live system dashboard.** Displays global CPU load, compact per-core activity meters
  (`▁▂▃▄▅▆▇█`), RAM and swap gauges, and 60-sample rolling sparklines for both CPU and
  memory — automatically collapsing on short terminals so the process list always stays
  usable.
- **PID-sticky selection.** Tracks the selected process by PID across every refresh and
  re-sort so the highlight never silently jumps to another process right before you hit
  terminate.
- **Process tree view.** Toggle a cycle-safe parent-child hierarchy (`t`) with Unicode
  branch lines, sibling sorting and ancestor preservation while filtering.
- **Instant search & filter.** Press `/` to filter live by process name, PID, username or
  full command line (case-insensitive) without interrupting sampling.
- **Process inspector.** Open a detailed card (`Enter` or double-click) showing PPID,
  child count, user, state, RSS & virtual memory, disk read/write totals, executable path,
  working directory and full command line.
- **Safe cross-platform termination.** Locks onto the target PID and name in a confirmation
  modal before sending `SIGTERM` / `SIGKILL` on Linux and macOS (or native
  `TerminateProcess` on Windows), without blocking the UI loop.
- **Full keyboard and mouse support.** Vim (`j`/`k`/`g`/`G`/`Ctrl+u`/`Ctrl+d`) and arrow
  navigation, scroll wheel, click-to-select, double-click-to-inspect, and click any column
  header to sort or reverse.
- **Tunable on the fly.** Pause updates (`Space`), switch between normalized (0–100%) and
  Irix per-core CPU% (`I`), adjust the refresh interval live (`+`/`-`) and cycle between
  4 built-in color themes (`Ocean`, `Emerald`, `Amber`, `High Contrast`).

## What it shows

| Panel / Field | Details |
|---|---|
| Top bar | Hostname, OS version, system uptime, load averages (Unix), total/running tasks, refresh rate and active mode badges |
| CPU dashboard | Global CPU gauge, 60-sample CPU sparkline and per-core activity bar (`▁`–`█`) |
| Memory dashboard | RAM gauge with available memory, 60-sample RAM sparkline and swap usage gauge |
| Process table | PID, Name / Process Tree, User, State, CPU%, MEM%, Memory (RSS) and Run Time (columns adapt to terminal width) |
| Process inspector | Full command line, executable path, working directory, PPID, child count, RSS/virtual memory and total disk I/O |

## Requirements

- **Rust 1.85 or newer** (edition 2024 — `cargo` + `rustc`) to build from source
- Any modern terminal emulator on **Linux**, **Windows** (Windows Terminal / PowerShell /
  ConHost) or **macOS**

## Install

```bash
git clone https://github.com/larpingpalma/MyTop-reborn.git
cd MyTop-reborn
cargo build --release
```

The stripped release binary is written to `target/release/mytop` (`target\release\mytop.exe`
on Windows). Put it on your `PATH`:

```bash
# Linux / macOS
sudo cp target/release/mytop /usr/local/bin/

# Or install directly via Cargo on any OS
cargo install --path .
```

## Usage

```bash
# Default: 1.5s refresh, sorted by CPU% descending
mytop

# Faster 500ms refresh sorted by memory usage
mytop -i 500 -s mem

# Start directly in hierarchical process tree view
mytop --tree

# Launch pre-filtered for a specific app or user
mytop -f rust

# Disable mouse capture (for native terminal text selection)
mytop --no-mouse
```

## Controls

| Key | Action |
|---|---|
| `↑` / `↓`, `j` / `k` | Move selection up / down |
| `PgUp` / `PgDn`, `Ctrl+u` / `Ctrl+d` | Scroll by page / half-page |
| `Home` / `End`, `g` / `G` | Jump to top / bottom |
| `Enter` / `i` | Open Process Inspector for the selected process |
| `/` | Filter by name, PID, user or command line |
| `Esc` | Clear active filter or close modal |
| `x` / `F9` / `Del` | Terminate process (graceful, with confirmation) |
| `X` | Force kill process (with confirmation) |
| `t` | Toggle process tree view |
| `s` / `r` | Cycle sort column / reverse sort order |
| `1` – `6` | Sort by PID, Name, User, CPU%, MEM% or Time |
| `Space` / `p` | Pause / resume live updates |
| `I` | Toggle normalized (0–100%) vs. Irix per-core CPU% |
| `+` / `-` | Increase / decrease refresh interval (250ms–10s) |
| `F5` / `R` | Refresh immediately |
| `c` | Cycle color theme (`Ocean`, `Emerald`, `Amber`, `High Contrast`) |
| `?` / `h` | Open help overlay |
| `q` / `Ctrl+c` | Quit (cleanly restores terminal state) |

**Mouse:** scroll wheel navigates the list, single-click selects a row, double-click opens
the Process Inspector, and clicking any column header sorts (or reverses) by that column.

## Run the tests

```bash
cargo test
```

The test suite verifies byte/duration/Unicode formatting, multi-field search filtering,
deterministic sorting with PID tiebreakers, cycle-safe process tree construction with
ancestor preservation, and full `ratatui` UI rendering across terminal sizes (from tiny
`10×4` panes up to `140×40`) and all modal states.

## Project layout

```text
.
├── Cargo.toml                  Dependencies, metadata and stripped LTO release profile
├── LICENSE                     GNU General Public License v3.0
└── src/
    ├── main.rs                 Terminal guard, panic hook, event loop and input dispatch
    ├── cli.rs                  Clap CLI flags and interval validation
    ├── monitor.rs              Cross-platform sysinfo collector, history rings and process kill
    ├── app.rs                  Application state, PID-sticky selection, sorting, filter and mouse hits
    ├── tree.rs                 Cycle-safe parent-child process tree builder
    ├── ui.rs                   Responsive ratatui dashboard, table, scrollbar and modals
    ├── theme.rs                4 built-in color palettes and load-level color helpers
    └── format.rs               Human-readable byte, duration and UTF-8-safe truncation helpers
```

## License

This project is licensed under the **GNU General Public License v3.0**. You may use, modify
and distribute it under the terms of that license; derivative works must also be released
under GPL-3.0. See [LICENSE](LICENSE) for the full text.
