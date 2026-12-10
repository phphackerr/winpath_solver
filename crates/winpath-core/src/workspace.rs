//! Editable, undoable copy of both `PATH` lists.
//!
//! All edits happen in memory; nothing reaches the registry until
//! [`Workspace::save`] is called for a scope. Keeping both scopes in one
//! place makes moving entries between them a plain, undoable edit.

use crate::analysis::entry_key;
use crate::backup::BackupStore;
use crate::pathlist;
use crate::probe::Probe;
use crate::scope::Scope;
use crate::store::PathStore;
use std::collections::HashSet;
use std::fmt;
use std::io;
use std::path::PathBuf;

const HISTORY_LIMIT: usize = 200;

/// Where [`Workspace::add`] inserts a new entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Position {
    Front,
    #[default]
    Back,
    At(usize),
}

/// Why an entry could not be added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddError {
    Empty,
    /// The list already contains the folder at this index.
    Duplicate(usize),
}

impl fmt::Display for AddError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AddError::Empty => f.write_str("path is empty"),
            AddError::Duplicate(i) => write!(f, "already present at position {}", i + 1),
        }
    }
}

impl std::error::Error for AddError {}

/// Outcome of [`Workspace::transfer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transfer {
    /// Removed from the source and appended to the target.
    Moved,
    /// The target already had it; only removed from the source.
    AlreadyPresent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Snapshot([Vec<String>; 2]);

#[derive(Debug, Default)]
struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// Consecutive text edits of the same entry form one undo step.
    coalesce: Option<(Scope, usize)>,
}

/// Both `PATH` lists plus their last saved state and undo history.
#[derive(Debug)]
pub struct Workspace {
    lists: [Vec<String>; 2],
    saved: [Vec<String>; 2],
    history: History,
}

impl Workspace {
    /// Builds a workspace from already loaded lists.
    pub fn new(user: Vec<String>, system: Vec<String>) -> Self {
        let lists = [user, system];
        Self {
            saved: lists.clone(),
            lists,
            history: History::default(),
        }
    }

    /// Loads both scopes from `store`.
    pub fn load(store: &dyn PathStore) -> io::Result<Self> {
        Ok(Self::new(
            store.read(Scope::User)?,
            store.read(Scope::System)?,
        ))
    }

    /// Re-reads one scope, discarding its unsaved edits.
    pub fn reload(&mut self, scope: Scope, store: &dyn PathStore) -> io::Result<()> {
        let fresh = store.read(scope)?;
        self.saved[scope.index()] = fresh.clone();
        if self.lists[scope.index()] != fresh {
            self.record();
            self.lists[scope.index()] = fresh;
        }
        Ok(())
    }

    pub fn entries(&self, scope: Scope) -> &[String] {
        &self.lists[scope.index()]
    }

    pub fn saved_entries(&self, scope: Scope) -> &[String] {
        &self.saved[scope.index()]
    }

    pub fn is_dirty(&self, scope: Scope) -> bool {
        self.lists[scope.index()] != self.saved[scope.index()]
    }

    pub fn any_dirty(&self) -> bool {
        Scope::ALL.iter().any(|&s| self.is_dirty(s))
    }

    // ---- history -------------------------------------------------------

    fn snapshot(&self) -> Snapshot {
        Snapshot(self.lists.clone())
    }

    fn record(&mut self) {
        let snap = self.snapshot();
        let h = &mut self.history;
        h.coalesce = None;
        h.redo.clear();
        if h.undo.last() != Some(&snap) {
            h.undo.push(snap);
            if h.undo.len() > HISTORY_LIMIT {
                h.undo.remove(0);
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.history.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.history.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.history.undo.pop() else {
            return false;
        };
        let current = self.snapshot();
        self.history.redo.push(current);
        self.history.coalesce = None;
        self.lists = prev.0;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.history.redo.pop() else {
            return false;
        };
        let current = self.snapshot();
        self.history.undo.push(current);
        self.history.coalesce = None;
        self.lists = next.0;
        true
    }

    // ---- edits ---------------------------------------------------------

    fn list_mut(&mut self, scope: Scope) -> &mut Vec<String> {
        &mut self.lists[scope.index()]
    }

    /// Adds a folder. Rejects empty input and folders already in the list.
    pub fn add(
        &mut self,
        scope: Scope,
        path: &str,
        at: Position,
        probe: &dyn Probe,
    ) -> Result<usize, AddError> {
        let path = pathlist::clean(path);
        if path.is_empty() {
            return Err(AddError::Empty);
        }
        let key = entry_key(&path, probe);
        if let Some(i) = self
            .entries(scope)
            .iter()
            .position(|e| entry_key(e, probe) == key)
        {
            return Err(AddError::Duplicate(i));
        }
        self.record();
        let list = self.list_mut(scope);
        let idx = match at {
            Position::Front => 0,
            Position::Back => list.len(),
            Position::At(i) => i.min(list.len()),
        };
        list.insert(idx, path);
        Ok(idx)
    }

    pub fn remove(&mut self, scope: Scope, idx: usize) -> Option<String> {
        if idx >= self.entries(scope).len() {
            return None;
        }
        self.record();
        Some(self.list_mut(scope).remove(idx))
    }

    /// Text edit of one entry; consecutive edits of the same entry are a
    /// single undo step.
    pub fn edit(&mut self, scope: Scope, idx: usize, value: String) {
        if self.entries(scope).get(idx) == Some(&value) || idx >= self.entries(scope).len() {
            return;
        }
        if self.history.coalesce != Some((scope, idx)) {
            self.record();
            self.history.coalesce = Some((scope, idx));
        }
        self.list_mut(scope)[idx] = value;
    }

    /// Ends the current text-edit undo group (e.g. when a field loses focus).
    pub fn end_edit(&mut self) {
        self.history.coalesce = None;
    }

    /// Replaces an entry as one undo step (used by compress/expand).
    pub fn replace(&mut self, scope: Scope, idx: usize, value: String) -> bool {
        if idx >= self.entries(scope).len() || self.entries(scope)[idx] == value {
            return false;
        }
        self.record();
        self.list_mut(scope)[idx] = value;
        true
    }

    /// Moves an entry within its list. Order matters: Windows searches
    /// `PATH` front to back.
    pub fn reorder(&mut self, scope: Scope, from: usize, to: usize) -> bool {
        let len = self.entries(scope).len();
        if from >= len || to >= len || from == to {
            return false;
        }
        self.record();
        let list = self.list_mut(scope);
        let item = list.remove(from);
        list.insert(to, item);
        true
    }

    /// Moves an entry to the other scope (appended at the end).
    pub fn transfer(&mut self, from: Scope, idx: usize, probe: &dyn Probe) -> Option<Transfer> {
        let path = self.entries(from).get(idx)?.clone();
        let key = entry_key(&path, probe);
        let to = from.other();
        let present = self.entries(to).iter().any(|e| entry_key(e, probe) == key);
        self.record();
        self.list_mut(from).remove(idx);
        if present {
            Some(Transfer::AlreadyPresent)
        } else {
            self.list_mut(to).push(path);
            Some(Transfer::Moved)
        }
    }

    /// Removes entries for which `pred(index, entry)` is true; one undo step.
    pub fn remove_where(
        &mut self,
        scope: Scope,
        mut pred: impl FnMut(usize, &str) -> bool,
    ) -> usize {
        let keep: Vec<bool> = self
            .entries(scope)
            .iter()
            .enumerate()
            .map(|(i, e)| !pred(i, e))
            .collect();
        let removed = keep.iter().filter(|k| !**k).count();
        if removed > 0 {
            self.record();
            let mut it = keep.into_iter();
            self.list_mut(scope).retain(|_| it.next().unwrap_or(true));
        }
        removed
    }

    /// Removes later occurrences of the same folder (keeps the first, which
    /// is the one Windows actually uses).
    pub fn remove_duplicates(&mut self, scope: Scope, probe: &dyn Probe) -> usize {
        let mut seen = HashSet::new();
        self.remove_where(scope, |_, e| !seen.insert(entry_key(e, probe)))
    }

    /// Removes entries already present in the other scope.
    pub fn remove_shared(&mut self, scope: Scope, probe: &dyn Probe) -> usize {
        let other: HashSet<String> = self
            .entries(scope.other())
            .iter()
            .map(|e| entry_key(e, probe))
            .collect();
        self.remove_where(scope, |_, e| other.contains(&entry_key(e, probe)))
    }

    /// Removes entries whose folder does not exist.
    pub fn remove_missing(&mut self, scope: Scope, probe: &dyn Probe) -> usize {
        self.remove_where(scope, |_, e| {
            let expanded = probe.expand(e.trim());
            pathlist::clean(&expanded).is_empty() || !probe.is_dir(&expanded)
        })
    }

    /// Replaces the whole list (e.g. from a backup) as one undo step.
    pub fn set_entries(&mut self, scope: Scope, entries: Vec<String>) {
        if self.entries(scope) != entries.as_slice() {
            self.record();
            *self.list_mut(scope) = entries;
        }
    }

    /// Throws away unsaved edits of a scope (undoable).
    pub fn discard(&mut self, scope: Scope) {
        let saved = self.saved[scope.index()].clone();
        self.set_entries(scope, saved);
    }

    /// Writes a scope to `store`, creating a backup of the current stored
    /// state first. Entries are cleaned (trimmed, empties dropped) on the way.
    /// Returns the backup file, if one was made.
    pub fn save(
        &mut self,
        scope: Scope,
        store: &dyn PathStore,
        backups: Option<&BackupStore>,
    ) -> io::Result<Option<PathBuf>> {
        let cleaned: Vec<String> = self
            .entries(scope)
            .iter()
            .map(|e| pathlist::clean(e))
            .filter(|e| !e.is_empty())
            .collect();
        let len = pathlist::joined_len(&cleaned);
        if len > pathlist::MAX_LEN {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "PATH would be {len} characters, the limit is {}",
                    pathlist::MAX_LEN
                ),
            ));
        }
        let backup = backups.map(|b| b.create(store, scope)).transpose()?;
        store.write(scope, &cleaned)?;
        if self.entries(scope) != cleaned.as_slice() {
            // Cleaning is not an undoable user action: rewrite in place.
            *self.list_mut(scope) = cleaned.clone();
        }
        self.saved[scope.index()] = cleaned;
        Ok(backup)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probe::FakeProbe;
    use crate::store::MemoryStore;

    fn probe() -> FakeProbe {
        FakeProbe::new()
            .with_var("SystemRoot", r"C:\Windows")
            .with_dirs([r"C:\a", r"C:\b", r"C:\c", r"C:\Windows\system32"])
    }

    fn ws() -> Workspace {
        Workspace::new(
            vec![r"C:\a".into(), r"C:\b".into()],
            vec![r"%SystemRoot%\system32".into(), r"C:\c".into()],
        )
    }

    #[test]
    fn add_rejects_empty_and_duplicates() {
        let mut w = ws();
        let p = probe();
        assert_eq!(
            w.add(Scope::User, "  ", Position::Back, &p),
            Err(AddError::Empty)
        );
        assert_eq!(
            w.add(Scope::User, r"c:\A\", Position::Back, &p),
            Err(AddError::Duplicate(0))
        );
        assert_eq!(w.add(Scope::User, r#""C:\c""#, Position::Front, &p), Ok(0));
        assert_eq!(w.entries(Scope::User)[0], r"C:\c");
        assert!(w.is_dirty(Scope::User));
        assert!(!w.is_dirty(Scope::System));
    }

    #[test]
    fn undo_redo_roundtrip() {
        let mut w = ws();
        let original = w.entries(Scope::User).to_vec();
        w.remove(Scope::User, 0);
        w.reorder(Scope::System, 0, 1);
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(w.entries(Scope::User), original.as_slice());
        assert!(!w.undo());
        assert!(w.redo());
        assert_eq!(w.entries(Scope::User), &[r"C:\b".to_string()]);
        // A new edit clears redo.
        w.remove(Scope::User, 0);
        assert!(!w.can_redo());
    }

    #[test]
    fn text_edits_coalesce_per_entry() {
        let mut w = ws();
        w.edit(Scope::User, 0, r"C:\a1".into());
        w.edit(Scope::User, 0, r"C:\a12".into());
        w.edit(Scope::User, 1, r"C:\b1".into());
        assert!(w.undo());
        assert_eq!(
            w.entries(Scope::User),
            &[r"C:\a12".to_string(), r"C:\b".into()]
        );
        assert!(w.undo());
        assert_eq!(
            w.entries(Scope::User),
            &[r"C:\a".to_string(), r"C:\b".into()]
        );
        assert!(!w.undo());
    }

    #[test]
    fn transfer_moves_or_dedups() {
        let mut w = ws();
        let p = probe();
        assert_eq!(w.transfer(Scope::User, 1, &p), Some(Transfer::Moved));
        assert_eq!(w.entries(Scope::User), &[r"C:\a".to_string()]);
        assert_eq!(w.entries(Scope::System).last().unwrap(), r"C:\b");

        let mut w = Workspace::new(
            vec![r"C:\Windows\System32\".into()],
            vec![r"%SystemRoot%\system32".into()],
        );
        assert_eq!(
            w.transfer(Scope::User, 0, &p),
            Some(Transfer::AlreadyPresent)
        );
        assert!(w.entries(Scope::User).is_empty());
        assert_eq!(w.entries(Scope::System).len(), 1);
        assert_eq!(w.transfer(Scope::User, 5, &p), None);
        // One undo restores both lists.
        assert!(w.undo());
        assert_eq!(w.entries(Scope::User).len(), 1);
    }

    #[test]
    fn cleanups() {
        let p = probe();
        let mut w = Workspace::new(
            vec![
                r"C:\a".into(),
                r"c:\A\".into(),
                r"C:\missing".into(),
                r"C:\c".into(),
                "".into(),
            ],
            vec![r"C:\c".into()],
        );
        assert_eq!(w.remove_duplicates(Scope::User, &p), 1);
        assert_eq!(w.remove_shared(Scope::User, &p), 1);
        assert_eq!(w.remove_missing(Scope::User, &p), 2);
        assert_eq!(w.entries(Scope::User), &[r"C:\a".to_string()]);
        assert_eq!(w.remove_missing(Scope::User, &p), 0);
        // Nothing removed → no history entry.
        assert!(w.undo());
        assert_eq!(w.entries(Scope::User).len(), 3);
    }

    #[test]
    fn save_writes_cleans_and_resets_dirty() {
        let store = MemoryStore::new([r"C:\a"], [r"C:\c"]);
        let mut w = Workspace::load(&store).unwrap();
        w.edit(Scope::User, 0, r"  C:\a2  ".into());
        w.add(Scope::User, r"C:\b", Position::Back, &probe())
            .unwrap();
        assert!(w.is_dirty(Scope::User));
        w.save(Scope::User, &store, None).unwrap();
        assert_eq!(store.get(Scope::User), vec![r"C:\a2", r"C:\b"]);
        assert!(!w.is_dirty(Scope::User));
        assert_eq!(w.entries(Scope::User)[0], r"C:\a2");
    }

    #[test]
    fn failed_save_keeps_dirty_state() {
        let store = MemoryStore::new([r"C:\a"], [r"C:\c"]).read_only(Scope::System);
        let mut w = Workspace::load(&store).unwrap();
        w.remove(Scope::System, 0);
        let err = w.save(Scope::System, &store, None).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        assert!(w.is_dirty(Scope::System));
        assert_eq!(store.get(Scope::System), vec![r"C:\c"]);
    }

    #[test]
    fn save_rejects_oversized_path() {
        let store = MemoryStore::new(Vec::<String>::new(), Vec::new());
        let mut w = Workspace::load(&store).unwrap();
        w.set_entries(Scope::User, vec!["x".repeat(pathlist::MAX_LEN + 1)]);
        assert_eq!(
            w.save(Scope::User, &store, None).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
    }

    #[test]
    fn discard_and_reload() {
        let store = MemoryStore::new([r"C:\a"], [r"C:\c"]);
        let mut w = Workspace::load(&store).unwrap();
        w.remove(Scope::User, 0);
        w.discard(Scope::User);
        assert!(!w.is_dirty(Scope::User));
        store.write(Scope::User, &[r"C:\z".into()]).unwrap();
        w.reload(Scope::User, &store).unwrap();
        assert_eq!(w.entries(Scope::User), &[r"C:\z".to_string()]);
        assert!(!w.is_dirty(Scope::User));
    }
}
