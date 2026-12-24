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

## Additional views

**Units** shows a horizontal bar and a radial sector for every logical CPU.
Equal angles represent the individual units. Radial length encodes each
unit's own utilization from 0 to 100%. Hovering links the two views. The
centre gives overall CPU utilization or the busiest engine on a GPU.

On Windows with WDDM counters, choose an adapter to inspect its GPU engines.
Kanshi groups process counters by adapter LUID, physical device and engine
ID. These counters describe [scheduled GPU engines](https://devblogs.microsoft.com/directx/gpus-in-the-task-manager/).
They cannot distinguish individual shader or CUDA cores. Leaving Units
releases the GPU sampler. The original Performance history remains available.

**System** reads the OS build, firmware and board description, processor
topology, installed RAM, graphics memory and fixed drive capacities locally.
Use Refresh to read hardware and free space again.

**App info** displays the selected executable's version resource when
available. Mark local development tools and edit their descriptions here.
The per-user catalog in `%LOCALAPPDATA%\HyMeKo\Kanshi\local-apps.tsv` is
keyed by executable path. Automatic project-path hints and local entries
disable web lookup. Mark any other private tools before using external lookup.

Only **Look up descriptions** requests a public catalog entry. It sends
the displayed executable basename in HTTPS requests to
[File.net](https://www.file.net/) and [Neuber](https://www.neuber.com/taskmanager/process/).
The requests omit local paths, command lines, notes and file contents.
The sites receive normal connection metadata, including your IP address.
The sources may be unavailable or describe a different file of the same name.
An excerpt or version resource does not verify a signature or establish safety.

Use the tabs within a single running instance to switch views. For a direct
start, use one of `--cores`, `--gpu 0`, `--info` or `--system` as the first argument.
Service management, startup programs and network interfaces are outside this edition.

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

The other opt-in tests require GPU counters or network access. The live
catalog test uses the fixed public filename `dwm.exe`. No local process
list is sent.
