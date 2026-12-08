// SPDX-License-Identifier: MIT OR Apache-2.0
//! A replace that fails must not leave its staging file behind.
use persistant::{Config, Need, Needs, blocking::Store};

#[test]
fn a_failed_replace_leaves_no_staging_file() {
    let dir = tempfile::tempdir().unwrap();
    let (root, scratch) = (dir.path().join("root"), dir.path().join("scratch"));
    let config = Config::Fs {
        root: root.clone(),
        atomic_write_dir: Some(scratch.clone()),
    };
    let needs = Needs::new().with(Need::Write).with(Need::AtomicReplace);
    let store = Store::open(config, needs).unwrap();
    // A directory sits at the key, so the final rename cannot succeed.
    std::fs::create_dir_all(root.join("k").join("child")).unwrap();
    assert!(store.replace("k", b"value".to_vec()).is_err());
    let left: Vec<_> = std::fs::read_dir(&scratch)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert!(left.is_empty(), "staging left behind: {left:?}");
}
