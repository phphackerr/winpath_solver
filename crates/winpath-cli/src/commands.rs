//! Implementation of the CLI commands on top of `winpath-core`.

use crate::args::{Args, UsageError};
use crate::style::{bold, cyan, dim, green, red, yellow};
use std::collections::HashMap;
use std::io;
use std::process::ExitCode;
use winpath_core::analysis::{Counts, entry_key};
use winpath_core::pathlist::{self, LEGACY_LIMIT};
use winpath_core::sys::{self, junction as sys_junction};
use winpath_core::{
    Analysis, AppPaths, BackupStore, CompressPolicy, Config, Position, Probe, RegistryStore, Scope,
    Status, SystemProbe, Transfer, Workspace, analyze, junction,
};

#[derive(Debug)]
pub enum Error {
    Usage(String),
    Failed(String),
}

impl From<UsageError> for Error {
    fn from(e: UsageError) -> Self {
        Error::Usage(e.0)
    }
}

type Result<T> = std::result::Result<T, Error>;

fn failed(context: &str, e: io::Error) -> Error {
    let hint = if e.kind() == io::ErrorKind::PermissionDenied {
        "\n  hint: writing the System PATH requires an elevated (Administrator) terminal"
    } else {
        ""
    };
    Error::Failed(format!("{context}: {e}{hint}"))
}

/// Shared state of one invocation.
struct Ctx {
    store: RegistryStore,
    probe: SystemProbe,
    config: Config,
    paths: Option<AppPaths>,
    dry_run: bool,
}

impl Ctx {
    fn new(args: &Args) -> Self {
        let paths = AppPaths::from_env();
        let config = paths
            .as_ref()
            .map(|p| Config::load(&p.config_file()))
            .unwrap_or_default();
        Self {
            store: RegistryStore,
            probe: SystemProbe,
            config,
            paths,
            dry_run: args.flag("dry-run"),
        }
    }

    fn backups(&self) -> Option<BackupStore> {
        self.paths
            .as_ref()
            .map(|p| BackupStore::new(p.backups_dir()).keep(self.config.backups_keep))
    }

    fn policy(&self, args: &Args) -> Result<CompressPolicy> {
        let dir = args
            .value("dir")
            .unwrap_or(&self.config.junction_dir)
            .to_string();
        let min_len = match args.value("min-len") {
            Some(v) => v
                .parse()
                .map_err(|_| Error::Usage(format!("invalid --min-len '{v}'")))?,
            None => self.config.min_compress_len,
        };
        Ok(CompressPolicy::new(dir, min_len))
    }

    fn load(&self) -> Result<Workspace> {
        Workspace::load(&self.store).map_err(|e| failed("cannot read PATH from the registry", e))
    }

    fn analyze(&self, ws: &Workspace, scope: Scope, policy: &CompressPolicy) -> Analysis {
        analyze(
            ws.entries(scope),
            ws.entries(scope.other()),
            &self.probe,
            policy,
        )
    }

    /// Prints the pending changes of `scopes` and writes them (unless dry run).
    /// Scopes are written in the given order.
    fn commit(&self, ws: &mut Workspace, scopes: &[Scope]) -> Result<()> {
        let dirty: Vec<Scope> = scopes.iter().copied().filter(|&s| ws.is_dirty(s)).collect();
        if dirty.is_empty() {
            println!("{}", dim("Nothing to change."));
            return Ok(());
        }
        for &scope in &dirty {
            print_diff(scope, ws.saved_entries(scope), ws.entries(scope));
        }
        if self.dry_run {
            println!("{}", yellow("Dry run: nothing was written."));
            return Ok(());
        }
        let backups = self.backups();
        for scope in dirty {
            let backup = ws
                .save(scope, &self.store, backups.as_ref())
                .map_err(|e| failed(&format!("cannot write the {scope} PATH"), e))?;
            let note = backup
                .map(|b| format!(" (backup: {})", b.display()))
                .unwrap_or_default();
            println!("{} {} PATH saved{}", green("✓"), scope, dim(&note));
        }
        Ok(())
    }
}

fn scope_arg(args: &Args) -> Result<Scope> {
    match args.value("scope") {
        Some(s) => s
            .parse()
            .map_err(|e: winpath_core::scope::ParseScopeError| Error::Usage(e.to_string())),
        None => Ok(Scope::User),
    }
}

fn scopes_arg(args: &Args) -> Result<Vec<Scope>> {
    match args.value("scope") {
        None | Some("all") | Some("both") => Ok(Scope::ALL.to_vec()),
        Some(_) => Ok(vec![scope_arg(args)?]),
    }
}

/// Resolves `#3` / `3` / a path to an index in `scope`.
fn resolve(ws: &Workspace, scope: Scope, reference: &str, probe: &dyn Probe) -> Result<usize> {
    let entries = ws.entries(scope);
    let number = reference.strip_prefix('#').unwrap_or(reference);
    if let Ok(n) = number.parse::<usize>() {
        return match n.checked_sub(1).filter(|&i| i < entries.len()) {
            Some(i) => Ok(i),
            None => Err(Error::Usage(format!(
                "no entry #{n} in the {scope} PATH ({} entries)",
                entries.len()
            ))),
        };
    }
    let key = entry_key(reference, probe);
    entries
        .iter()
        .position(|e| entry_key(e, probe) == key)
        .ok_or_else(|| Error::Usage(format!("'{reference}' is not in the {scope} PATH")))
}

pub fn run(args: &Args) -> Result<ExitCode> {
    let ctx = Ctx::new(args);
    let command = args.command.as_deref().unwrap_or_default();
    match command {
        "list" | "ls" => list(&ctx, args),
        "check" => check(&ctx, args),
        "add" => add(&ctx, args),
        "remove" | "rm" => remove(&ctx, args),
        "move" | "mv" => move_entry(&ctx, args),
        "clean" => clean(&ctx, args),
        "compress" => compress(&ctx, args),
        "expand" => expand(&ctx, args),
        "backups" | "backup" => backups(&ctx, args),
        "raw" => raw(args),
        other => Err(Error::Usage(format!("unknown command '{other}'"))),
    }
}

// ---- read-only commands ----------------------------------------------------

fn status_label(status: Status) -> String {
    match status {
        Status::Ok => green("ok       "),
        Status::Missing => red("missing  "),
        Status::Duplicate => yellow("duplicate"),
        Status::Shared => cyan("shared   "),
    }
}

fn list(ctx: &Ctx, args: &Args) -> Result<ExitCode> {
    args.expect_options(&["scope", "issues", "json", "dir", "min-len"])?;
    args.expect_positionals(0, 0)?;
    let ws = ctx.load()?;
    let policy = ctx.policy(args)?;
    let only_issues = args.flag("issues");

    if args.flag("json") {
        let mut items = Vec::new();
        for scope in scopes_arg(args)? {
            let a = ctx.analyze(&ws, scope, &policy);
            for (i, (raw, info)) in ws.entries(scope).iter().zip(&a.entries).enumerate() {
                if only_issues && !info.status().is_issue() {
                    continue;
                }
                items.push(serde_json::json!({
                    "scope": scope.as_str(),
                    "index": i + 1,
                    "path": raw,
                    "expanded": info.expanded,
                    "status": format!("{:?}", info.status()).to_lowercase(),
                    "exists": info.exists,
                    "junction": info.is_junction,
                    "duplicate_of": info.duplicate_of.map(|d| d + 1),
                    "shared": info.in_other_scope,
                    "compressible": info.compressible,
                }));
            }
        }
        println!(
            "{}",
            serde_json::to_string_pretty(&items).unwrap_or_default()
        );
        return Ok(ExitCode::SUCCESS);
    }

    for scope in scopes_arg(args)? {
        let a = ctx.analyze(&ws, scope, &policy);
        print_header(scope, &a);
        let width = ws.entries(scope).len().to_string().len();
        for (i, (raw, info)) in ws.entries(scope).iter().zip(&a.entries).enumerate() {
            if only_issues && !info.status().is_issue() {
                continue;
            }
            let mut notes = Vec::new();
            if let Some(d) = info.duplicate_of {
                notes.push(format!("same as #{}", d + 1));
            }
            if info.in_other_scope && info.status() != Status::Shared {
                notes.push(format!("also in {}", scope.other()));
            }
            if info.expandable {
                notes.push("junction".into());
            } else if info.is_junction {
                notes.push("external junction".into());
            }
            if info.compressible {
                notes.push("long".into());
            }
            if info.has_vars && info.expanded != *raw {
                notes.push(format!("→ {}", info.expanded));
            }
            let notes = if notes.is_empty() {
                String::new()
            } else {
                format!("  {}", dim(&format!("[{}]", notes.join(", "))))
            };
            println!(
                "  {:>width$}  {}  {raw}{notes}",
                i + 1,
                status_label(info.status())
            );
        }
        println!();
    }
    Ok(ExitCode::SUCCESS)
}

fn print_header(scope: Scope, a: &Analysis) {
    let len = if a.over_legacy_limit() {
        red(&format!("{} chars", a.length))
    } else {
        format!("{} chars", a.length)
    };
    println!(
        "{} {}  {}",
        bold(&format!("{} PATH", scope.as_str().to_uppercase())),
        dim(&format!("({})", scope.hive())),
        dim(&format!("{} entries, {len}", a.entries.len()))
    );
}

fn check(ctx: &Ctx, args: &Args) -> Result<ExitCode> {
    args.expect_options(&["scope", "dir", "min-len"])?;
    args.expect_positionals(0, 0)?;
    let ws = ctx.load()?;
    let policy = ctx.policy(args)?;
    let mut problems = 0;
    for scope in scopes_arg(args)? {
        let a = ctx.analyze(&ws, scope, &policy);
        let c: Counts = a.counts();
        print_header(scope, &a);
        let line = |n: usize, one: &str, many: &str, fix: &str| {
            if n > 0 {
                let what = if n == 1 { one } else { many };
                println!("  {} {n} {what} {}", yellow("•"), dim(fix));
            }
        };
        line(
            c.missing,
            "missing folder",
            "missing folders",
            "→ winpath clean --missing",
        );
        line(
            c.duplicates,
            "duplicate",
            "duplicates",
            "→ winpath clean --duplicates",
        );
        let (one, many) = (
            format!("entry also in {}", scope.other()),
            format!("entries also in {}", scope.other()),
        );
        line(c.shared, &one, &many, "→ winpath clean --shared");
        if a.over_legacy_limit() {
            println!(
                "  {} longer than {LEGACY_LIMIT} characters; some tools will truncate it",
                red("•")
            );
        }
        if c.issues == 0 && !a.over_legacy_limit() {
            println!("  {} no problems", green("✓"));
        }
        if c.compressible > 0 {
            println!(
                "  {}",
                dim(&format!(
                    "tip: {} long entries can be shortened with junctions → winpath compress",
                    c.compressible
                ))
            );
        }
        problems += c.issues + usize::from(a.over_legacy_limit());
        println!();
    }
    Ok(if problems > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

fn raw(args: &Args) -> Result<ExitCode> {
    args.expect_options(&["scope"])?;
    args.expect_positionals(0, 0)?;
    let value =
        RegistryStore::read_raw(scope_arg(args)?).map_err(|e| failed("cannot read PATH", e))?;
    println!("{value}");
    Ok(ExitCode::SUCCESS)
}

// ---- editing commands ------------------------------------------------------

fn add(ctx: &Ctx, args: &Args) -> Result<ExitCode> {
    args.expect_options(&["scope", "front"])?;
    args.expect_positionals(1, 1)?;
    let scope = scope_arg(args)?;
    let mut ws = ctx.load()?;
    let path = &args.positionals[0];
    let at = if args.flag("front") {
        Position::Front
    } else {
        Position::Back
    };
    ws.add(scope, path, at, &ctx.probe)
        .map_err(|e| Error::Failed(format!("cannot add '{path}': {e}")))?;
    if !ctx.probe.is_dir(&ctx.probe.expand(path)) {
        eprintln!(
            "{} '{path}' does not exist (added anyway)",
            yellow("warning:")
        );
    }
    ctx.commit(&mut ws, &[scope])?;
    Ok(ExitCode::SUCCESS)
}

fn remove(ctx: &Ctx, args: &Args) -> Result<ExitCode> {
    args.expect_options(&["scope"])?;
    args.expect_positionals(1, 1)?;
    let scope = scope_arg(args)?;
    let mut ws = ctx.load()?;
    let idx = resolve(&ws, scope, &args.positionals[0], &ctx.probe)?;
    ws.remove(scope, idx);
    ctx.commit(&mut ws, &[scope])?;
    Ok(ExitCode::SUCCESS)
}

fn move_entry(ctx: &Ctx, args: &Args) -> Result<ExitCode> {
    args.expect_options(&["scope"])?;
    args.expect_positionals(1, 1)?;
    let from = scope_arg(args)?;
    let mut ws = ctx.load()?;
    let idx = resolve(&ws, from, &args.positionals[0], &ctx.probe)?;
    if ws.transfer(from, idx, &ctx.probe) == Some(Transfer::AlreadyPresent) {
        println!(
            "{}",
            dim(&format!(
                "Already in {}; removing it from {from} only.",
                from.other()
            ))
        );
    }
    // Write the target first: if the second write fails the entry is in
    // both scopes rather than in neither.
    ctx.commit(&mut ws, &[from.other(), from])?;
    Ok(ExitCode::SUCCESS)
}

fn clean(ctx: &Ctx, args: &Args) -> Result<ExitCode> {
    args.expect_options(&["scope", "duplicates", "shared", "missing"])?;
    args.expect_positionals(0, 0)?;
    let scope = scope_arg(args)?;
    let any = ["duplicates", "shared", "missing"]
        .iter()
        .any(|f| args.flag(f));
    let want = |f: &str| !any || args.flag(f);
    let mut ws = ctx.load()?;
    if want("duplicates") {
        ws.remove_duplicates(scope, &ctx.probe);
    }
    if want("shared") {
        ws.remove_shared(scope, &ctx.probe);
    }
    if want("missing") {
        ws.remove_missing(scope, &ctx.probe);
    }
    ctx.commit(&mut ws, &[scope])?;
    Ok(ExitCode::SUCCESS)
}

fn compress(ctx: &Ctx, args: &Args) -> Result<ExitCode> {
    args.expect_options(&["scope", "dir", "min-len"])?;
    let scope = scope_arg(args)?;
    let policy = ctx.policy(args)?;
    let mut ws = ctx.load()?;
    let a = ctx.analyze(&ws, scope, &policy);

    let targets: Vec<usize> = if args.positionals.is_empty() {
        (0..a.entries.len())
            .filter(|&i| a.entries[i].compressible)
            .collect()
    } else {
        let mut v = Vec::new();
        for r in &args.positionals {
            let i = resolve(&ws, scope, r, &ctx.probe)?;
            if !a.entries[i].compressible {
                return Err(Error::Failed(format!(
                    "'{}' cannot be compressed (missing, too short, already a junction or uses %VARS%)",
                    ws.entries(scope)[i]
                )));
            }
            v.push(i);
        }
        v
    };
    if targets.is_empty() {
        println!("{}", dim("No long entries to compress."));
        return Ok(ExitCode::SUCCESS);
    }
    if !ctx.dry_run && !sys_junction::supports_junctions(policy.junction_dir.as_ref()) {
        return Err(Error::Failed(format!(
            "the drive of '{}' does not support NTFS junctions; choose another --dir",
            policy.junction_dir
        )));
    }
    for i in targets {
        let target = a.entries[i].expanded.clone();
        if ctx.dry_run {
            let link =
                std::path::Path::new(&policy.junction_dir).join(junction::link_name(&target));
            ws.replace(scope, i, link.to_string_lossy().into_owned());
            continue;
        }
        match junction::compress(&target, &policy.junction_dir) {
            Ok(short) => {
                ws.replace(scope, i, short);
            }
            Err(e) => eprintln!("{} {target}: {e}", yellow("skipped:")),
        }
    }
    ctx.commit(&mut ws, &[scope])?;
    Ok(ExitCode::SUCCESS)
}

fn expand(ctx: &Ctx, args: &Args) -> Result<ExitCode> {
    args.expect_options(&["scope", "keep-link", "dir", "force"])?;
    args.expect_positionals(1, 1)?;
    let scope = scope_arg(args)?;
    let managed_dir = args
        .value("dir")
        .unwrap_or(&ctx.config.junction_dir)
        .to_string();
    let mut ws = ctx.load()?;
    let idx = resolve(&ws, scope, &args.positionals[0], &ctx.probe)?;
    let link = ctx.probe.expand(&ws.entries(scope)[idx]);
    if !pathlist::is_within(&link, &ctx.probe.expand(&managed_dir)) && !args.flag("force") {
        return Err(Error::Failed(format!(
            "'{link}' was not created by winpath (it is outside {managed_dir}) and is \
             probably managed by other software; use --force to expand it anyway"
        )));
    }
    let target = sys_junction::target(link.as_ref())
        .map_err(|e| Error::Failed(format!("'{link}' is not a junction: {e}")))?;
    ws.replace(scope, idx, target.to_string_lossy().into_owned());
    ctx.commit(&mut ws, &[scope])?;

    // Delete our own link only after PATH no longer references it anywhere.
    let key = entry_key(&link, &ctx.probe);
    let still_used = Scope::ALL.iter().any(|&s| {
        ws.entries(s)
            .iter()
            .any(|e| entry_key(e, &ctx.probe) == key)
    });
    if !ctx.dry_run && !args.flag("keep-link") && !still_used {
        match junction::expand(&link, &managed_dir, true) {
            Ok(r) if r.link_removed => println!("{}", dim(&format!("Removed junction {link}"))),
            Ok(_) => println!("{}", dim(&format!("Kept {link} (not created by winpath)"))),
            Err(e) => eprintln!("{} could not remove {link}: {e}", yellow("warning:")),
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn backups(ctx: &Ctx, args: &Args) -> Result<ExitCode> {
    args.expect_options(&["scope"])?;
    args.expect_positionals(0, 2)?;
    let store = ctx
        .backups()
        .ok_or_else(|| Error::Failed("APPDATA is not set; backups are unavailable".into()))?;
    let list = store.list().map_err(|e| failed("cannot list backups", e))?;
    match args.positionals.first().map(String::as_str) {
        None | Some("list") => {
            args.expect_positionals(0, 1)?;
            if list.is_empty() {
                println!(
                    "{}",
                    dim(&format!("No backups in {}", store.dir().display()))
                );
            }
            for (i, info) in list.iter().enumerate() {
                let detail = match store.load(&info.path) {
                    Ok(b) => format!(
                        "user {:>3}, system {:>3} entries",
                        b.user_path.len(),
                        b.system_path.len()
                    ),
                    Err(e) => red(&format!("unreadable: {e}")),
                };
                let trigger = info
                    .trigger_scope
                    .map(|s| format!("before {s} save"))
                    .unwrap_or_default();
                println!(
                    "  #{:<3} {}  {:<20} {}",
                    i + 1,
                    sys::time::format_local(info.timestamp_ms),
                    trigger,
                    dim(&detail)
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Some("restore") => {
            if args.value("scope").is_none() {
                return Err(Error::Usage("restore needs --scope user|system".into()));
            }
            let scope = scope_arg(args)?;
            let which = args
                .positionals
                .get(1)
                .map(String::as_str)
                .unwrap_or("latest");
            let n: usize = if which == "latest" {
                1
            } else {
                which
                    .trim_start_matches('#')
                    .parse()
                    .map_err(|_| Error::Usage(format!("invalid backup number '{which}'")))?
            };
            let info = n
                .checked_sub(1)
                .and_then(|i| list.get(i))
                .ok_or_else(|| Error::Failed(format!("no backup #{n}")))?;
            let backup = store
                .load(&info.path)
                .map_err(|e| failed("cannot read backup", e))?;
            let mut ws = ctx.load()?;
            ws.set_entries(scope, backup.entries(scope).to_vec());
            ctx.commit(&mut ws, &[scope])?;
            Ok(ExitCode::SUCCESS)
        }
        Some(other) => Err(Error::Usage(format!("unknown backups action '{other}'"))),
    }
}

// ---- output helpers -------------------------------------------------------

/// Prints removed (`-`) and added (`+`) entries, or a note on reordering.
fn print_diff(scope: Scope, before: &[String], after: &[String]) {
    println!(
        "{}",
        bold(&format!("{} PATH:", scope.as_str().to_uppercase()))
    );
    let mut changed = false;
    for e in unmatched(before, after) {
        println!("  {} {e}", red("-"));
        changed = true;
    }
    for e in unmatched(after, before) {
        println!("  {} {e}", green("+"));
        changed = true;
    }
    if !changed {
        println!("  {}", dim("entries reordered or reformatted"));
    }
    let (old, new) = (pathlist::joined_len(before), pathlist::joined_len(after));
    println!("  {}", dim(&format!("length {old} → {new} chars")));
}

/// Entries of `a` without a counterpart in `b`, counting repeats (so removing
/// one of two copies of a folder is reported). Exact matches are paired
/// first, then matches that differ only in case or trailing slashes.
fn unmatched<'a>(a: &'a [String], b: &[String]) -> Vec<&'a String> {
    let mut exact: HashMap<&str, usize> = HashMap::new();
    for e in b {
        *exact.entry(e.as_str()).or_default() += 1;
    }
    let mut rest = Vec::new();
    for e in a {
        match exact.get_mut(e.as_str()) {
            Some(n) if *n > 0 => *n -= 1,
            _ => rest.push(e),
        }
    }
    let mut loose: HashMap<String, usize> = HashMap::new();
    for (e, n) in exact {
        *loose.entry(pathlist::normalize(e)).or_default() += n;
    }
    rest.into_iter()
        .filter(|e| match loose.get_mut(&pathlist::normalize(e)) {
            Some(n) if *n > 0 => {
                *n -= 1;
                false
            }
            _ => true,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::unmatched;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn diff_reports_removed_duplicates() {
        let before = v(&[r"C:\a", r"C:\b", r"C:\a\", r"c:\B"]);
        let after = v(&[r"C:\a", r"C:\b"]);
        // The exact copies are kept; the reformatted duplicates are reported.
        assert_eq!(unmatched(&before, &after), vec![r"C:\a\", r"c:\B"]);
        assert!(unmatched(&after, &before).is_empty());
    }

    #[test]
    fn diff_ignores_reordering_and_reformatting() {
        let before = v(&[r"C:\a", r"C:\b\"]);
        let after = v(&[r"C:\B", r"C:\a"]);
        assert!(unmatched(&before, &after).is_empty());
        assert!(unmatched(&after, &before).is_empty());
    }
}
