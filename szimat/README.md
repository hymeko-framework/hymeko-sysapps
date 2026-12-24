# Szimat

Szimat is a read-only disk usage explorer for Windows x64. Its dachshund
mascot and Windows icons use the same generated image of a black and tan
dachshund. The executable embeds the image at build time.
The interface is in Hungarian.

## Explore a drive

Select a fixed drive, pick a folder or drag a folder onto the window.
You can also pass a directory as the first argument. The scan runs on a
worker thread and can be cancelled. No elevation or network service is required.

| Control | Action |
| --- | --- |
| Mappafa | Single-click a folder to preview its contents in the treemap while preserving the tree. The arrow expands the row. Double-click to enter the folder. |
| Területtérkép | Click a rectangle to enter a folder or select a file. Small entries share a tile. **Alapnézet** returns the map to the current tree root. |
| Nagy fájlok | List up to 1000 of the largest files below the current directory. |
| Ctrl+F, Enter | Search filenames throughout the current branch. Show up to 1000 results, largest first. |
| Kihagyott | Inspect skipped links and inaccessible folders. |
| Vissza / Esc | Leave a result list or return to an earlier folder. Escape also cancels a scan. |
| Szülő | Move to the parent within the scan. |
| F5 | Scan the original root again. |
| Intéző | Reveal the selected item in Explorer. |

## Storage accounting

The scanner requests directory metadata in batches. It reads no file contents.
Child ranges are contiguous. Each directory's totals are computed in reverse
insertion order after enumeration. The number of stored nodes grows with the
number of directory entries. Results remain local and in memory.

- **Foglalt hely** counts the allocation size of each file ID once, at its
  first observed path. A hard link points back to the original counted
  entry. Double-click a link to select that entry. A file with remaining
  hard links can still occupy space after one name is removed.
- **Fájlméret** sums logical lengths across paths, including additional
  names for a hard-linked file. Sparse files and compression can make the
  two views differ.
- The scanner skips reparse points, including directory junctions and some
  cloud placeholders. A warning count propagates up to the root. When a
  filesystem does not support the extended directory information class,
  fallback enumeration uses logical lengths and cannot deduplicate file IDs.
  The footer reports the number of estimated entries.
- Directory totals are a snapshot of accessible entries. System metadata,
  inaccessible files, alternate streams, concurrent writes and filesystem
  accounting can make these totals differ from the drive's reported usage.

## Build and check

From this directory on Windows with the MSVC Rust toolchain and Windows SDK,
run the following commands. Use the same executable for each view.

```powershell
cargo test --release --locked
cargo clippy --release --locked --all-targets -- -D warnings
cargo build --release --locked
.\target\release\szimat.exe
```

The example test tree under `target` requires a local filesystem that
supports hard links. The command-line argument is optional.
