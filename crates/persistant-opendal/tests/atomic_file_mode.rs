// SPDX-License-Identifier: MIT OR Apache-2.0
//! `persistant_core::atomic_file` read back with this crate's cross-platform permission reader.
use persistant_core::atomic_file::{replace, replace_owner_only};
use persistant_opendal::owner_only_reading;

#[test]
fn replace_owner_only_closes_a_file_that_was_open() {
    let dir = std::env::temp_dir().join(format!("pa-atomic-mode-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let target = dir.join("secret");
    // Control: the reader must be able to say "not owner-only" about the plain call.
    replace(&target, b"open").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o644)).unwrap();
    }
    assert!(!owner_only_reading(&target).unwrap());
    replace_owner_only(&target, b"closed").unwrap();
    assert!(owner_only_reading(&target).unwrap());
}
