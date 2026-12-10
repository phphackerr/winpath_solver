//! Minimal, dependency-free command-line parser.

use std::collections::HashMap;
use std::fmt;

/// Options that take a value (`--scope user`, `-s=user`).
const VALUE_OPTIONS: &[&str] = &["scope", "dir", "min-len", "from"];

/// Short aliases.
fn long_name(short: char) -> Option<&'static str> {
    Some(match short {
        's' => "scope",
        'n' => "dry-run",
        'h' => "help",
        'V' => "version",
        'f' => "front",
        _ => return None,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageError(pub String);

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for UsageError {}

/// Parsed command line: a command, positionals and `--options`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Args {
    pub command: Option<String>,
    pub positionals: Vec<String>,
    options: HashMap<String, Option<String>>,
}

impl Args {
    pub fn parse<I: IntoIterator<Item = String>>(argv: I) -> Result<Self, UsageError> {
        let mut args = Args::default();
        let mut iter = argv.into_iter();
        let mut only_positionals = false;
        while let Some(arg) = iter.next() {
            if only_positionals || arg == "-" || !arg.starts_with('-') {
                if args.command.is_none() {
                    args.command = Some(arg);
                } else {
                    args.positionals.push(arg);
                }
                continue;
            }
            if arg == "--" {
                only_positionals = true;
                continue;
            }
            let (name, inline) = if let Some(long) = arg.strip_prefix("--") {
                match long.split_once('=') {
                    Some((n, v)) => (n.to_string(), Some(v.to_string())),
                    None => (long.to_string(), None),
                }
            } else {
                let body = &arg[1..];
                let mut chars = body.chars();
                let c = chars.next().unwrap_or('-');
                let name =
                    long_name(c).ok_or_else(|| UsageError(format!("unknown option '-{c}'")))?;
                let rest: String = chars.collect();
                let inline = rest
                    .strip_prefix('=')
                    .map(str::to_string)
                    .or((!rest.is_empty()).then_some(rest));
                (name.to_string(), inline)
            };
            let value =
                if VALUE_OPTIONS.contains(&name.as_str()) {
                    match inline {
                        Some(v) => Some(v),
                        None => Some(iter.next().ok_or_else(|| {
                            UsageError(format!("option '--{name}' needs a value"))
                        })?),
                    }
                } else if inline.is_some() {
                    return Err(UsageError(format!(
                        "option '--{name}' does not take a value"
                    )));
                } else {
                    None
                };
            args.options.insert(name, value);
        }
        Ok(args)
    }

    pub fn flag(&self, name: &str) -> bool {
        self.options.contains_key(name)
    }

    pub fn value(&self, name: &str) -> Option<&str> {
        self.options.get(name).and_then(|v| v.as_deref())
    }

    /// Fails if any option is not in `allowed` (global options are always allowed).
    pub fn expect_options(&self, allowed: &[&str]) -> Result<(), UsageError> {
        const GLOBAL: &[&str] = &["help", "version", "dry-run", "no-color"];
        match self
            .options
            .keys()
            .find(|k| !allowed.contains(&k.as_str()) && !GLOBAL.contains(&k.as_str()))
        {
            Some(k) => Err(UsageError(format!("option '--{k}' is not valid here"))),
            None => Ok(()),
        }
    }

    /// Fails unless the number of positionals is within `min..=max`.
    pub fn expect_positionals(&self, min: usize, max: usize) -> Result<(), UsageError> {
        let n = self.positionals.len();
        if n < min {
            Err(UsageError("missing argument".into()))
        } else if n > max {
            Err(UsageError(format!(
                "unexpected argument '{}'",
                self.positionals[max]
            )))
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &[&str]) -> Result<Args, UsageError> {
        Args::parse(s.iter().map(|s| s.to_string()))
    }

    #[test]
    fn command_positionals_and_options() {
        let a = parse(&["add", r"C:\x", "-s", "system", "--front", "-n"]).unwrap();
        assert_eq!(a.command.as_deref(), Some("add"));
        assert_eq!(a.positionals, vec![r"C:\x"]);
        assert_eq!(a.value("scope"), Some("system"));
        assert!(a.flag("front") && a.flag("dry-run"));
        assert!(!a.flag("json"));
    }

    #[test]
    fn inline_values() {
        let a = parse(&["list", "--scope=all", "-ssystem"]).unwrap();
        assert_eq!(a.value("scope"), Some("system"));
        let a = parse(&["compress", "-s=user", "--min-len", "40"]).unwrap();
        assert_eq!(a.value("scope"), Some("user"));
        assert_eq!(a.value("min-len"), Some("40"));
    }

    #[test]
    fn errors() {
        assert!(parse(&["list", "--scope"]).is_err());
        assert!(parse(&["list", "-x"]).is_err());
        assert!(parse(&["list", "--json=1"]).is_err());
        let a = parse(&["list", "--bogus"]).unwrap();
        assert!(a.expect_options(&["json"]).is_err());
        assert!(
            parse(&["list", "--json"])
                .unwrap()
                .expect_options(&["json"])
                .is_ok()
        );
    }

    #[test]
    fn double_dash_and_positional_counts() {
        let a = parse(&["remove", "--", "-weird-dir"]).unwrap();
        assert_eq!(a.positionals, vec!["-weird-dir"]);
        assert!(a.expect_positionals(1, 1).is_ok());
        assert!(a.expect_positionals(2, 2).is_err());
        assert!(a.expect_positionals(0, 0).is_err());
    }
}
