# WinPath Solver

Inspect, clean up and shorten the Windows `PATH` — both the **User** (`HKCU`)
and the **System** (`HKLM`) scope. Ships as a desktop app and a command-line tool.

![All entries of the User PATH](images/winpath-gui_1.png)

## Features

- **Diagnostics** — finds folders that no longer exist, duplicates and entries
  that are already in the other scope. Paths are compared the way Windows
  resolves them: case-insensitively, ignoring trailing slashes and with
  `%VARIABLES%` expanded, so `%USERPROFILE%\go\bin` is recognised as a copy of
  `C:\Users\you\go\bin`.
- **Clean up** — remove all duplicates, shared or missing entries in one click
  or one command.
- **Reorder** — drag entries (Windows searches `PATH` from top to bottom) and
  move them between User and System.
- **Shorten** — replace long entries with NTFS junctions
  (`C:\Program Files\LLVM\bin` → `C:\bin\LLVM_bin`) to stay under the
  2047-character limit many tools still enforce, and expand them back.
- **Safe by default**
  - edits stay in memory with undo/redo until you press *Save*;
  - every write is preceded by a JSON snapshot of both scopes, which can be
    restored from the app or the CLI;
  - if `PATH` cannot be read, nothing is written — an unreadable value is never
    mistaken for an empty one;
  - only junctions the tool created itself are ever deleted (e.g. Scoop's
    `current` links are left alone).
- **Native & small** — plain Win32 API, no runtime to install; the GUI is a
  single ~7 MB executable with its fonts embedded, the CLI ~400 KB.
- English and Russian interface, picked from the Windows display language.

![Issues filter with problem labels](images/winpath-gui_2.png)

## Download

Ready-to-run executables are attached to every
[release](https://github.com/phphackerr/winpath_solver/releases/latest), for
64-bit (`x64`) and 32-bit (`x86`) Windows:

| File | What |
| --- | --- |
| `winpath-gui-x64.exe`, `winpath-gui-x86.exe` | Desktop app |
| `winpath-x64.exe`, `winpath-x86.exe` | Command-line tool |
| `winpath-solver-vX.Y.Z-windows-x64.zip`, `…-x86.zip` | Both tools (as `winpath-gui.exe` and `winpath.exe`), plus README and LICENSE |
| `SHA256SUMS.txt` | Checksums of the files above |

No installer is needed — put the executables anywhere (for the CLI, a folder
on your `PATH`). Windows 10 or 11 is required; on 64-bit Windows prefer the
`x64` build.

## Building

### Requirements

- **Windows 10 or 11**, x64 or x86. The tool is Windows-only.
- **Rust 1.88 or newer** with the MSVC toolchain — install via
  [rustup](https://rustup.rs) (`stable-x86_64-pc-windows-msvc` is the default
  on Windows).
- **Microsoft C++ Build Tools** for the linker: install
  [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
  (or Visual Studio) with the *Desktop development with C++* workload, which
  includes the Windows SDK. `rustup` offers to do this on first install.

Nothing else is needed: there are no C dependencies, and the GUI's fonts are
compiled into the executable.

### Build

```powershell
git clone https://github.com/phphackerr/winpath_solver
cd winpath_solver
cargo build --release
```

This produces two self-contained executables:

| File | What |
| --- | --- |
| `target\release\winpath-gui.exe` | Desktop app |
| `target\release\winpath.exe` | Command-line tool |

Copy them anywhere; they need no installer. To build only one of them, add
`-p winpath-gui` or `-p winpath-cli`.

For 32-bit Windows, add the target once and build for it; the executables
end up in `target\i686-pc-windows-msvc\release`:

```powershell
rustup target add i686-pc-windows-msvc
cargo build --release --target i686-pc-windows-msvc
```

### Install with Cargo

Alternatively, build and put the executables into `%USERPROFILE%\.cargo\bin`:

```powershell
cargo install --git https://github.com/phphackerr/winpath_solver winpath-gui
cargo install --git https://github.com/phphackerr/winpath_solver winpath-cli
```

### Tests

```powershell
cargo test --workspace
```

The tests read (but never write) the real registry, and the junction tests
create and remove links in `%TEMP%`, which must be on an NTFS drive.

### Releasing

Every push and pull request runs formatting, Clippy and the tests for both
x64 and x86 on GitHub Actions ([`ci.yml`](.github/workflows/ci.yml)). To publish a release:

1. Bump `version` under `[workspace.package]` in `Cargo.toml` and commit.
2. Tag the commit with the same version and push the tag:

   ```powershell
   git tag v0.2.0
   git push origin v0.2.0
   ```

[`release.yml`](.github/workflows/release.yml) then checks that the tag
matches the version, runs the tests, builds the x64 and x86 binaries and creates
a GitHub release with the files listed under [Download](#download) and
auto-generated notes. Tags with a suffix (`v0.3.0-beta.1`) become
pre-releases.

### Permissions

Editing the System `PATH` requires administrator rights. Without them the app
shows the System list read-only and offers to restart elevated; for the CLI,
use an elevated terminal.

## Desktop app

Run `winpath-gui`. Switch between the **User** and **System** tabs, use the
filter chips to focus on problems and the **Clean up** menu for bulk fixes.
Right-click an entry for more actions (open in Explorer, copy, move to
top/bottom, …).

| Shortcut | Action |
| --- | --- |
| `Ctrl+S` | Save all changed scopes |
| `Ctrl+Z` / `Ctrl+Y` | Undo / redo |
| `Ctrl+F` | Search |
| `F5` | Reload from the registry |
| drag & drop | Drop folders onto the window to add them |

## Command line

```text
winpath list     [-s user|system|all] [--issues] [--json]
winpath check    [-s user|system|all]
winpath add      <DIR> [-s SCOPE] [--front]
winpath remove   <ENTRY> [-s SCOPE]
winpath move     <ENTRY> [-s SCOPE]
winpath clean    [-s SCOPE] [--duplicates] [--shared] [--missing]
winpath compress [ENTRY...] [-s SCOPE] [--dir DIR] [--min-len N]
winpath expand   <ENTRY> [-s SCOPE] [--keep-link] [--force]
winpath backups  [list | restore [N|latest] -s SCOPE]
winpath raw      [-s SCOPE]
```

`ENTRY` is a path or a position such as `#3` (as shown by `list`). `SCOPE`
defaults to `user`. Add `-n` / `--dry-run` to any command to see the diff
without writing anything.

```powershell
winpath check                      # summary; exit code 1 if problems were found
winpath list --issues              # only the problematic entries
winpath clean -n                   # preview removing duplicates, shared and missing entries
winpath move "#4"                  # move entry 4 from User to System (elevated)
winpath backups restore latest -s user
winpath list --json | ConvertFrom-Json
```

Exit codes: `0` success, `1` problems found (`check`), `2` usage error,
`3` operation failed.

## Files

| Path | Contents |
| --- | --- |
| `%APPDATA%\WinPathSolver\config.json` | Settings: junction folder, minimum length to shorten, language, window size |
| `%APPDATA%\WinPathSolver\backups\` | Snapshots taken before each write (the newest 50 are kept) |

## Project layout

| Crate | Description |
| --- | --- |
| [`winpath-core`](crates/winpath-core) | Library: parsing, analysis, the undoable `Workspace`, backups, configuration and safe Win32 wrappers (registry, junctions, elevation). No GUI dependencies. |
| [`winpath-cli`](crates/winpath-cli) | The `winpath` command-line tool. |
| [`winpath-gui`](crates/winpath-gui) | The `winpath-gui` desktop app, built with [egui](https://github.com/emilk/egui). |

Registry and file-system access go through the `PathStore` and `Probe`
traits, so the core logic is unit-tested against in-memory fakes; the
junction code is tested against a real NTFS folder.

## License

[MIT](LICENSE)
