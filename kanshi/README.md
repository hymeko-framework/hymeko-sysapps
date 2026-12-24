# Kanshi

Kanshi is a portable Windows x64 process monitor with an on-demand HyMeKo
query panel. Run `Kanshi.exe` for Hungarian or `Kanshi.exe --en` for English.
The language button switches views at runtime. No installation, background
service or administrator prompt is required. The program does not change
Windows shortcuts or replace the system Task Manager executable.

## Find a busy process

1. Sort by CPU or click **Group by name** to see the total for all processes
   with the same executable name. Click a group to view its PIDs.
2. Select a row to inspect its parent, CPU time, core equivalents, memory,
   thread and handle counts, and executable location.
3. Switch to **Process tree** for observed ancestry. A parent created after
   its reported child cannot be that child's original parent. Such children
   appear as roots. Search returns a flat list.
4. Use **Performance** to compare logical processors over the last minute.
   The four charts at the top use the same history.
5. The interval button cycles between 1000, 500, 250 and 2000 ms. Space
   freezes the display when typing is inactive. F5 resumes and resamples.
   Ctrl+F focuses search in the process views. Escape clears a selection
   and filter.

**Request close** sends WM_CLOSE to visible top-level windows. An application
may ask to save or decline to close. **Force end task** can lose unsaved
work. Both actions require confirmation and check PID and creation time
against a fresh process handle. Critical processes, other sessions, session
zero and Kanshi itself are excluded. Windows permissions still apply.
New task opens an executable picker.

## Query a snapshot

The **HyMeKo** tab runs a pattern against the current snapshot when you
click **Run query**. Start with **CPU > ¼ core** or **Parent and child**.
The resulting graph and rows can be copied to the clipboard. Each query
runs locally in a separate worker. Use small patterns since the matcher
can enumerate a large number of results.

Each observation links a parent, a worker and the CPU in a signed hyperedge.
Process names are added to the result for display. Only synthetic identifiers
derived from PIDs, relation names and counter values enter the graph.
The sample has no application-level progress events. CPU use alone cannot
prove that a process has hung. See the [SysApps book](../book/src/evidence.md)
for a model with job-specific progress evidence.

## How to read the numbers

- CPU is the fraction of total logical processor time spent outside idle.
  Per-process CPU uses the same denominator. The inspector also shows the
  average number of occupied cores. A single busy thread on 24 logical
  processors accounts for roughly 4.17% of CPU time.
- Each process sample comes from a system-wide snapshot. A reused PID or a
  counter discontinuity breaks the delta chain. A dash means no valid rate.
- System memory reports physical usage. A process row shows resident working
  set. Group totals can count shared pages more than once.
- Process I/O is the change in read and write transfer counters per second.
  It includes cached and other I/O and does not measure physical disk bandwidth.
  Processes that start and exit between samples may be missed.
- The collector uses [Windows native system information](https://learn.microsoft.com/en-us/windows/win32/api/winternl/nf-winternl-ntquerysysteminformation).
  Microsoft may change that interface. The UI flags errors and stale samples.
  This version targets a single Windows processor group.

This first edition does not manage services, startup programs, users, GPU
engines or network interfaces.

## Build and test

On Windows with current stable Rust, Git and MSVC build tools, run these
commands in the `kanshi` directory. The desktop crate has its own lockfile
so building the book does not pull in the GUI.

```powershell
cargo build --release --locked
cargo test --release --locked
cargo clippy --release --locked --all-targets -- -D warnings
```

The optional interactive-session test starts a disposable test executable,
tries an incorrect creation time, then terminates that child and verifies
its exit status.

```powershell
cargo test --release --locked -- --ignored --exact platform::tests::guard_pid_reuse_before_ending_own_child
```
