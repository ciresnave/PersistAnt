// SPDX-License-Identifier: MIT OR Apache-2.0
//! `BlobError::io_kind`: a failed filesystem operation of the `fs` driver says which kind of I/O
//! error it was, whether the driver's own `std` call or OpenDAL met it.

use persistant_blob::{BlobBackend, BlobError};
use persistant_opendal::OpendalBlob;
use std::io::ErrorKind;

#[tokio::test]
async fn a_refused_permission_is_classified_on_both_routes() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("ro");
    std::fs::write(&path, b"x").unwrap();
    let mut p = std::fs::metadata(&path).unwrap().permissions();
    p.set_readonly(true);
    std::fs::set_permissions(&path, p).unwrap();
    // Root on Unix is not refused: there is nothing to classify then.
    if std::fs::OpenOptions::new().write(true).open(&path).is_ok() {
        eprintln!("SKIPPED: this user may write a read-only file");
        return;
    }
    let b = OpendalBlob::fs(root.path(), None).unwrap();
    // OpenDAL's route (an in-place write) and the driver's own `std` route.
    for e in [
        b.write("ro", b"y".to_vec()).await.unwrap_err(),
        b.delete_erased("ro").await.unwrap_err(),
    ] {
        assert_eq!(e.io_kind(), Some(ErrorKind::PermissionDenied), "{e:?}");
        assert!(e.to_string().starts_with("blob backend: "), "{e}");
    }
}

#[tokio::test]
async fn a_failed_staging_open_has_a_kind_and_a_refused_key_has_none() {
    let root = tempfile::tempdir().unwrap();
    let scratch = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("f"), b"x").unwrap();
    let b = OpendalBlob::fs(root.path(), Some(scratch.path())).unwrap();
    // The key's directory is a file.
    let e = b.write_stream("f/child").await.err().unwrap();
    assert!(matches!(e, BlobError::Io { .. }), "{e:?}");
    assert!(e.io_kind().is_some());
    // Not an I/O failure: no kind.
    let e = b.write_stream("../out").await.err().unwrap();
    assert_eq!(e.io_kind(), None, "{e:?}");
}

// Windows itself reports a read of a directory as a refused permission.
#[cfg(unix)]
#[tokio::test]
async fn a_directory_as_a_key_is_classified_as_one() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("d")).unwrap();
    let b = OpendalBlob::fs(root.path(), None).unwrap();
    let e = b.read("d").await.unwrap_err();
    assert_eq!(e.io_kind(), Some(ErrorKind::IsADirectory), "{e:?}");
}
