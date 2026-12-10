//! Creates and removes real junctions inside the temp folder.
#![cfg(windows)]

use std::fs;
use std::path::PathBuf;
use winpath_core::junction;
use winpath_core::sys::junction as sys;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("winpath-it-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn compress_reuse_and_expand() {
    let tmp = TempDir::new("compress");
    if !sys::supports_junctions(&tmp.0) {
        eprintln!("temp dir is not on NTFS, skipping");
        return;
    }
    let target = tmp.0.join("Some Vendor").join("Long Tool").join("bin");
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join("tool.txt"), "hi").unwrap();
    let links = tmp.0.join("links");
    let target_s = target.to_string_lossy().into_owned();
    let links_s = links.to_string_lossy().into_owned();

    let short = junction::compress(&target_s, &links_s).unwrap();
    assert!(short.ends_with("Long_Tool_bin"), "{short}");
    assert!(sys::is_junction(short.as_ref()));
    assert_eq!(
        fs::read_to_string(PathBuf::from(&short).join("tool.txt")).unwrap(),
        "hi"
    );

    // Same target → same link; different target with the same name → suffix.
    assert_eq!(junction::compress(&target_s, &links_s).unwrap(), short);
    let other = tmp.0.join("Other").join("Long Tool").join("bin");
    fs::create_dir_all(&other).unwrap();
    let short2 = junction::compress(&other.to_string_lossy(), &links_s).unwrap();
    assert!(short2.ends_with("Long_Tool_bin_1"), "{short2}");

    // Expanding outside the managed dir never deletes the link.
    let kept = junction::expand(&short, &tmp.0.join("elsewhere").to_string_lossy(), true).unwrap();
    assert!(!kept.link_removed);
    assert_eq!(
        winpath_core::pathlist::normalize(&kept.target),
        winpath_core::pathlist::normalize(&target_s)
    );
    assert!(sys::is_junction(short.as_ref()));

    // Inside the managed dir it is removed — and the target survives.
    let removed = junction::expand(&short, &links_s, true).unwrap();
    assert!(removed.link_removed);
    assert!(fs::symlink_metadata(&short).is_err());
    assert!(target.join("tool.txt").exists());
}

#[test]
fn plain_dirs_are_not_junctions() {
    let tmp = TempDir::new("plain");
    assert!(!sys::is_junction(&tmp.0));
    assert!(sys::target(&tmp.0).is_err());
    assert!(!sys::is_junction(&tmp.0.join("missing")));
}

#[test]
fn compress_rejects_missing_target() {
    let tmp = TempDir::new("missing");
    let err = junction::compress(
        &tmp.0.join("nope").to_string_lossy(),
        &tmp.0.to_string_lossy(),
    )
    .unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
}
