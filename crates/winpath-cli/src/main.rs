//! `winpath` — inspect and fix the Windows PATH from the command line.

mod args;
mod commands;
mod style;

use args::Args;
use std::process::ExitCode;

const HELP: &str = "\
winpath — inspect and fix the Windows PATH (User and System scopes)

USAGE:
    winpath <COMMAND> [OPTIONS]

COMMANDS:
    list      [-s user|system|all] [--issues] [--json]
                  Show entries with their status
    check     [-s user|system|all]
                  Summary of problems; exit code 1 if any are found
    add       <DIR> [-s SCOPE] [--front]
                  Add a folder (to the end, or to the front with --front)
    remove    <ENTRY> [-s SCOPE]
                  Remove an entry
    move      <ENTRY> [-s SCOPE]
                  Move an entry from SCOPE to the other scope
    clean     [-s SCOPE] [--duplicates] [--shared] [--missing]
                  Remove problem entries (all three kinds if none is given)
    compress  [ENTRY...] [-s SCOPE] [--dir DIR] [--min-len N]
                  Replace long entries with short NTFS junctions
    expand    <ENTRY> [-s SCOPE] [--keep-link] [--force]
                  Replace a junction entry with the folder it points to
    backups   [list | restore [N|latest] -s SCOPE]
                  List snapshots or restore one scope from a snapshot
    raw       [-s SCOPE]
                  Print the raw PATH value as stored in the registry

ENTRY is a path or a 1-based position such as #3 (as shown by `list`).
SCOPE defaults to `user`. Writing `system` needs an elevated terminal.

OPTIONS:
    -n, --dry-run     Show what would change, write nothing
        --no-color    Disable coloured output
    -h, --help        Show this help
    -V, --version     Show the version

Every write is preceded by a JSON snapshot of both scopes in
%APPDATA%\\WinPathSolver\\backups.
";

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => return usage_error(&e.to_string()),
    };
    style::init(args.flag("no-color"));

    if args.flag("version") {
        println!("winpath {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if args.flag("help") || args.command.is_none() {
        print!("{HELP}");
        return ExitCode::SUCCESS;
    }

    match commands::run(&args) {
        Ok(code) => code,
        Err(commands::Error::Usage(msg)) => usage_error(&msg),
        Err(commands::Error::Failed(msg)) => {
            eprintln!("{} {msg}", style::red("error:"));
            ExitCode::from(3)
        }
    }
}

fn usage_error(msg: &str) -> ExitCode {
    eprintln!(
        "{} {msg}\nRun `winpath --help` for usage.",
        style::red("error:")
    );
    ExitCode::from(2)
}
