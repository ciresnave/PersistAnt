// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tests for survivors of a `cargo mutants` run on this crate (see `docs/MUTATION.md`). They run
//! on every platform; the file-mode tests elsewhere are Unix-only.
use persistant_blob::BlobBackend;
use persistant_opendal::OpendalBlob;

#[test]
fn sync_directories_is_recorded_only_with_a_scratch_directory() {
    let dir = tempfile::tempdir().unwrap();
    let scratch = dir.path().join("scratch");
    let with = OpendalBlob::fs(&dir.path().join("a"), Some(&scratch))
        .unwrap()
        .sync_directories();
    assert_eq!(with.config().get("sync_directories"), Some("on"));
    // Without a scratch directory the value is written in place: the request is a no-op.
    let without = OpendalBlob::fs(&dir.path().join("b"), None)
        .unwrap()
        .sync_directories();
    assert_eq!(without.config().get("sync_directories"), None);
    // Nor does the memory service take it.
    assert_eq!(
        OpendalBlob::memory()
            .unwrap()
            .sync_directories()
            .config()
            .get("sync_directories"),
        None
    );
}

#[tokio::test]
async fn create_exclusive_in_place_creates_once_and_reports_the_second_attempt() {
    // `owner_only` makes the driver create its files itself; no scratch directory means in place.
    let dir = tempfile::tempdir().unwrap();
    let b = OpendalBlob::fs(dir.path(), None).unwrap().owner_only();
    assert!(b.create_exclusive("k", b"first".to_vec()).await.unwrap());
    assert!(!b.create_exclusive("k", b"second".to_vec()).await.unwrap());
    assert_eq!(b.read("k").await.unwrap(), Some(b"first".to_vec()));
    // Another key is unaffected, in a directory that does not exist yet.
    assert!(b.create_exclusive("d/e/k2", b"x".to_vec()).await.unwrap());
}

#[tokio::test]
async fn a_write_to_an_existing_key_keeps_working_on_a_driver_that_makes_its_own_files() {
    let dir = tempfile::tempdir().unwrap();
    let b = OpendalBlob::fs(dir.path(), None).unwrap().owner_only();
    b.write("k", b"one".to_vec()).await.unwrap();
    b.write("k", b"two".to_vec()).await.unwrap();
    b.append("k", b"+".to_vec()).await.unwrap();
    assert_eq!(b.read("k").await.unwrap(), Some(b"two+".to_vec()));
}

/// A directory sits where the key's file would be. Windows refuses to create a file there with
/// "access denied", which is not "already exists": the driver must report it, not say the key exists
/// (`create_exclusive`) or carry on to a write that fails some other way (`write`).
#[cfg(windows)]
#[tokio::test]
async fn a_directory_at_the_key_is_an_error_not_an_existing_key() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("k")).unwrap();
    let b = OpendalBlob::fs(dir.path(), None).unwrap().owner_only();
    let e = b.create_exclusive("k", b"x".to_vec()).await.unwrap_err();
    assert!(e.to_string().contains("create the file"), "{e}");
    let e = b.write("k", b"x".to_vec()).await.unwrap_err();
    assert!(e.to_string().contains("create the file"), "{e}");
}
