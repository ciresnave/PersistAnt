// SPDX-License-Identifier: MIT OR Apache-2.0
//! A write or replace that fails must not leave its staging file behind.
use persistant_blob::BlobBackend;
use persistant_opendal::OpendalBlob;

#[tokio::test]
async fn a_failed_write_or_replace_leaves_no_staging_file() {
    for replace in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let (root, scratch) = (dir.path().join("root"), dir.path().join("scratch"));
        let b = OpendalBlob::fs(&root, Some(&scratch)).unwrap();
        // A directory sits at the key, so the final rename cannot succeed.
        std::fs::create_dir_all(root.join("k").join("child")).unwrap();
        let r = if replace {
            b.replace_atomic("k", b"value".to_vec()).await
        } else {
            b.write("k", b"value".to_vec()).await
        };
        assert!(r.is_err(), "replace={replace}");
        let left = std::fs::read_dir(&scratch).unwrap().count();
        assert_eq!(left, 0, "replace={replace}: staging left behind");
    }
}
