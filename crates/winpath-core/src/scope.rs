//! The two places Windows keeps a `PATH`.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Which registry branch a `PATH` list lives in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// `HKCU\Environment` — per-user, writable without elevation.
    #[default]
    User,
    /// `HKLM\...\Session Manager\Environment` — machine-wide, needs admin rights.
    #[serde(alias = "machine")]
    System,
}

impl Scope {
    pub const ALL: [Scope; 2] = [Scope::User, Scope::System];

    /// The opposite scope.
    pub fn other(self) -> Self {
        match self {
            Scope::User => Scope::System,
            Scope::System => Scope::User,
        }
    }

    /// Stable lowercase identifier (`"user"` / `"system"`).
    pub fn as_str(self) -> &'static str {
        match self {
            Scope::User => "user",
            Scope::System => "system",
        }
    }

    /// Registry hive shorthand, handy for UI labels.
    pub fn hive(self) -> &'static str {
        match self {
            Scope::User => "HKCU",
            Scope::System => "HKLM",
        }
    }

    /// Whether writing this scope needs an elevated process.
    pub fn requires_elevation(self) -> bool {
        self == Scope::System
    }

    /// Index usable for `[T; 2]` lookups.
    pub(crate) fn index(self) -> usize {
        self as usize
    }
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Error returned when parsing an unknown scope name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseScopeError(pub String);

impl fmt::Display for ParseScopeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown scope '{}' (expected 'user' or 'system')",
            self.0
        )
    }
}

impl std::error::Error for ParseScopeError {}

impl FromStr for Scope {
    type Err = ParseScopeError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "user" | "u" | "hkcu" => Ok(Scope::User),
            "system" | "sys" | "s" | "machine" | "hklm" => Ok(Scope::System),
            _ => Err(ParseScopeError(s.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_aliases() {
        assert_eq!("User".parse::<Scope>().unwrap(), Scope::User);
        assert_eq!("hklm".parse::<Scope>().unwrap(), Scope::System);
        assert_eq!(" machine ".parse::<Scope>().unwrap(), Scope::System);
        assert!("both".parse::<Scope>().is_err());
    }

    #[test]
    fn other_is_involution() {
        for s in Scope::ALL {
            assert_eq!(s.other().other(), s);
            assert_ne!(s.other(), s);
        }
    }

    #[test]
    fn serde_accepts_legacy_machine() {
        let s: Scope = serde_json::from_str("\"machine\"").unwrap();
        assert_eq!(s, Scope::System);
        assert_eq!(serde_json::to_string(&Scope::System).unwrap(), "\"system\"");
    }
}
