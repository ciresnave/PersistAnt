// SPDX-License-Identifier: MIT OR Apache-2.0
use persistant_core::atomic_file::{replace, replace_owner_only};
use std::path::{Path, PathBuf};

fn fresh_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pa-atomic-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn creates_then_replaces_and_leaves_only_the_target() {
    let dir = fresh_dir("replace");
    let target = dir.join("x.json");
    replace(&target, b"one, and longer than two").unwrap();
    replace(&target, b"two").unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"two");
    replace_owner_only(&target, b"three").unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"three");
    assert_eq!(names(&dir), ["x.json"]);
}

#[test]
fn a_failed_rename_removes_the_temporary_file() {
    let dir = fresh_dir("fail");
    let target = dir.join("is-a-directory");
    std::fs::create_dir(&target).unwrap();
    std::fs::write(target.join("kept"), b"kept").unwrap();
    assert!(replace(&target, b"new").is_err());
    assert!(replace_owner_only(&target, b"new").is_err());
    assert_eq!(names(&dir), ["is-a-directory"]);
    assert_eq!(std::fs::read(target.join("kept")).unwrap(), b"kept");
}

#[test]
fn concurrent_writers_leave_one_whole_value() {
    let dir = fresh_dir("concurrent");
    let target = dir.join("x");
    std::thread::scope(|s| {
        for byte in 0..8u8 {
            let target = &target;
            s.spawn(move || {
                for _ in 0..10 {
                    replace(target, &[byte; 4096]).unwrap();
                }
            });
        }
    });
    let got = std::fs::read(&target).unwrap();
    assert_eq!(got.len(), 4096);
    assert!(got.iter().all(|b| *b == got[0]));
    assert_eq!(names(&dir), ["x"]);
}

#[test]
fn a_missing_directory_keeps_the_error_kind() {
    let dir = fresh_dir("missing");
    let err = replace(&dir.join("no/x"), b"x").unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
}
