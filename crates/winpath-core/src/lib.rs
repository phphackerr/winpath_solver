//! Core of WinPath Solver: everything needed to inspect, clean up and shorten
//! the Windows `PATH` variable in both the *User* (`HKCU`) and *System*
//! (`HKLM`) scopes.
//!
//! The crate is split into a platform-independent part (parsing, analysis,
//! the editable [`Workspace`], backups, configuration) and the [`sys`] module
//! with thin, safe wrappers over the Win32 API. Everything that touches the
//! operating system goes through the [`PathStore`] and [`Probe`] traits, so
//! the logic can be unit-tested with in-memory fakes.

pub mod analysis;
pub mod backup;
pub mod config;
pub mod junction;
pub mod pathlist;
pub mod probe;
pub mod scope;
pub mod store;
pub mod workspace;

#[cfg(windows)]
pub mod sys;

pub use analysis::{Analysis, CompressPolicy, EntryInfo, Status, analyze};
pub use backup::{Backup, BackupInfo, BackupStore};
pub use config::{AppPaths, Config};
pub use probe::{FakeProbe, Probe};
pub use scope::Scope;
pub use store::{MemoryStore, PathStore};
pub use workspace::{AddError, Position, Transfer, Workspace};

#[cfg(windows)]
pub use probe::SystemProbe;
#[cfg(windows)]
pub use sys::registry::RegistryStore;
