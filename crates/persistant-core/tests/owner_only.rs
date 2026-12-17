// SPDX-License-Identifier: MIT OR Apache-2.0
use persistant_core::owner_only;
use std::path::PathBuf;

fn fresh_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pa-owner-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn create_dir_all_makes_the_whole_chain_and_accepts_an_existing_one() {
    let dir = fresh_dir("dirs");
    let deep = dir.join("a").join("b");
    owner_only::create_dir_all(&deep).unwrap();
    assert!(deep.is_dir());
    owner_only::create_dir_all(&deep).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_new_file_refuses_to_overwrite_and_starts_empty() {
    let dir = fresh_dir("new");
    owner_only::create_dir_all(&dir).unwrap();
    let p = dir.join("f");
    let f = owner_only::create_new(&p).unwrap();
    assert_eq!(f.metadata().unwrap().len(), 0);
    let again = owner_only::create_new(&p).unwrap_err();
    assert_eq!(again.kind(), std::io::ErrorKind::AlreadyExists);
    drop(f);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn unix_modes_are_0600_and_0700() {
    use std::os::unix::fs::PermissionsExt;
    let dir = fresh_dir("modes");
    owner_only::create_dir_all(&dir).unwrap();
    let p = dir.join("f");
    drop(owner_only::create_new(&p).unwrap());
    let mode = |q: &std::path::Path| std::fs::metadata(q).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&p), 0o600);
    assert_eq!(mode(&dir), 0o700);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The ACL, as `icacls` prints it: one entry for the user, and nothing inherited from the
/// directory. The control: an ordinary file in the same directory carries several entries.
#[cfg(windows)]
#[test]
fn windows_file_has_one_protected_entry_and_an_ordinary_file_does_not() {
    fn icacls(p: &std::path::Path) -> String {
        let out = std::process::Command::new("icacls")
            .arg(p)
            .output()
            .unwrap();
        assert!(out.status.success(), "icacls failed: {out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }
    let dir = fresh_dir("acl");
    owner_only::create_dir_all(&dir).unwrap();

    let plain = dir.join("plain");
    std::fs::write(&plain, b"x").unwrap();
    let plain_acl = icacls(&plain);
    let entries = |acl: &str| acl.lines().filter(|l| l.contains(":(")).count();
    assert!(
        entries(&plain_acl) > 1,
        "control: an ordinary file carries its directory's several entries:\n{plain_acl}"
    );

    let mine = dir.join("mine");
    drop(owner_only::create_new(&mine).unwrap());
    let acl = icacls(&mine);
    assert!(!acl.contains("(I)"), "nothing is inherited:\n{acl}");
    assert_eq!(entries(&acl), 1, "exactly one entry:\n{acl}");
    assert!(acl.contains("(F)"), "full control:\n{acl}");
    std::fs::remove_dir_all(&dir).unwrap();
}
