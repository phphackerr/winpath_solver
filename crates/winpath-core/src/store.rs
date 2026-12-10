//! Persistent storage of `PATH` lists.

use crate::scope::Scope;
use std::cell::RefCell;
use std::collections::HashSet;
use std::io;

/// Reads and writes the `PATH` list of a scope.
pub trait PathStore {
    fn read(&self, scope: Scope) -> io::Result<Vec<String>>;
    fn write(&self, scope: Scope, entries: &[String]) -> io::Result<()>;
}

/// In-memory [`PathStore`] for tests and dry runs.
#[derive(Debug, Default)]
pub struct MemoryStore {
    lists: RefCell<[Vec<String>; 2]>,
    read_only: HashSet<Scope>,
}

impl MemoryStore {
    pub fn new<S: Into<String>>(
        user: impl IntoIterator<Item = S>,
        system: impl IntoIterator<Item = S>,
    ) -> Self {
        Self {
            lists: RefCell::new([
                user.into_iter().map(Into::into).collect(),
                system.into_iter().map(Into::into).collect(),
            ]),
            read_only: HashSet::new(),
        }
    }

    /// Makes writes to `scope` fail with `PermissionDenied`, like an
    /// unelevated process writing `HKLM`.
    pub fn read_only(mut self, scope: Scope) -> Self {
        self.read_only.insert(scope);
        self
    }

    pub fn get(&self, scope: Scope) -> Vec<String> {
        self.lists.borrow()[scope.index()].clone()
    }
}

impl PathStore for MemoryStore {
    fn read(&self, scope: Scope) -> io::Result<Vec<String>> {
        Ok(self.get(scope))
    }

    fn write(&self, scope: Scope, entries: &[String]) -> io::Result<()> {
        if self.read_only.contains(&scope) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "access is denied",
            ));
        }
        self.lists.borrow_mut()[scope.index()] = entries.to_vec();
        Ok(())
    }
}
