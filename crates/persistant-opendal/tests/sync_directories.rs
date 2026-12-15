// SPDX-License-Identifier: MIT OR Apache-2.0
//! `OpendalBlob::sync_directories`: every change still behaves, and a directory that cannot be
//! synced is an error. Unix and Windows (it is a no-op elsewhere). What the sync buys on power loss
//! is not shown here: that needs the machine test.
#![cfg(any(unix, windows))]

use persistant_blob::BlobBackend;
use persistant_opendal::OpendalBlob;

fn store(dir: &std::path::Path) -> OpendalBlob {
    let root = dir.join("root");
    std::fs::create_dir_all(&root).unwrap();
    OpendalBlob::fs(&root, Some(&dir.join("scratch")))
        .unwrap()
        .sync_directories()
}

#[tokio::test]
async fn every_change_still_behaves_under_nested_directories() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(dir.path());
    assert!(s.create_exclusive("a/b/c", b"one".to_vec()).await.unwrap());
    assert!(!s.create_exclusive("a/b/c", b"two".to_vec()).await.unwrap());
    assert_eq!(s.read("a/b/c").await.unwrap().unwrap(), b"one");
    s.write("a/b/c", b"two".to_vec()).await.unwrap();
    s.replace_atomic("d/e", b"three".to_vec()).await.unwrap();
    let mut sink = s.write_stream("f/g").await.unwrap();
    sink.write(b"four").await.unwrap();
    sink.finish().await.unwrap();
    assert_eq!(s.read("a/b/c").await.unwrap().unwrap(), b"two");
    assert_eq!(s.read("d/e").await.unwrap().unwrap(), b"three");
    assert_eq!(s.read("f/g").await.unwrap().unwrap(), b"four");
    s.delete("a/b/c").await.unwrap();
    assert_eq!(s.read("a/b/c").await.unwrap(), None);
    // A key whose directory never existed.
    s.delete("never/was").await.unwrap();
}

/// The control that the sync happens at all: a root that can be written and searched but not read
/// cannot be opened to be synced. Skipped when the process can open it anyway (root).
#[cfg(unix)]
#[tokio::test]
async fn a_directory_that_cannot_be_synced_is_an_error() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let s = store(dir.path());
    let root = dir.path().join("root");
    let plain = OpendalBlob::fs(&root, Some(&dir.path().join("scratch"))).unwrap();
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o300)).unwrap();
    if std::fs::File::open(&root).is_ok() {
        eprintln!("skipped: this user can open a directory without read permission");
    } else {
        assert!(
            plain
                .create_exclusive("plain", b"x".to_vec())
                .await
                .unwrap()
        );
        let e = s
            .create_exclusive("synced", b"x".to_vec())
            .await
            .unwrap_err();
        assert_eq!(
            e.io_kind(),
            Some(std::io::ErrorKind::PermissionDenied),
            "{e:?}"
        );
        let e = s
            .replace_atomic("replaced", b"x".to_vec())
            .await
            .unwrap_err();
        assert_eq!(
            e.io_kind(),
            Some(std::io::ErrorKind::PermissionDenied),
            "{e:?}"
        );
        let e = s.delete("plain").await.unwrap_err();
        assert_eq!(
            e.io_kind(),
            Some(std::io::ErrorKind::PermissionDenied),
            "{e:?}"
        );
    }
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
}

/// The same control on Windows: the user is denied `WD` (add a file) on the root, so the root cannot
/// be opened for writing, which `FlushFileBuffers` needs. Removing a file that is already there is
/// still allowed, so the store without the sync deletes it and the store with it reports the error.
#[cfg(windows)]
#[tokio::test]
async fn a_directory_that_cannot_be_flushed_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(dir.path());
    let root = dir.path().join("root");
    let plain = OpendalBlob::fs(&root, Some(&dir.path().join("scratch"))).unwrap();
    s.write("one", b"x".to_vec()).await.unwrap();
    s.write("two", b"x".to_vec()).await.unwrap();
    let user = std::env::var("USERNAME").unwrap();
    let icacls = |args: &[&str]| {
        let out = std::process::Command::new("icacls")
            .arg(&root)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    };
    icacls(&["/deny", &format!("{user}:(WD)")]);
    let unsynced = plain.delete("one").await;
    let synced = s.delete("two").await;
    icacls(&["/remove:d", &user]);
    unsynced.unwrap();
    let e = synced.unwrap_err();
    assert_eq!(
        e.io_kind(),
        Some(std::io::ErrorKind::PermissionDenied),
        "{e:?}"
    );
}
