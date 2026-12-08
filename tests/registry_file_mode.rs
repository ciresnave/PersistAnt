// SPDX-License-Identifier: MIT OR Apache-2.0
//! `OpenOptions::owner_only` and `executable` through the blocking registry: `fs` applies them to
//! the files it writes, and every other id refuses them.

use persistant::blocking::registry;
use persistant::capability::{CapabilityId, choose::Durability, provider::ProviderNeeds};
use persistant::registry::{Endpoint, OpenError, OpenOptions};
use persistant_opendal::owner_only_reading;
use std::path::{Path, PathBuf};

fn needs() -> ProviderNeeds {
    ProviderNeeds::new(
        ["kv.get", "kv.put", "blob.read", "blob.write"]
            .iter()
            .map(|s| CapabilityId::new(*s).expect("a literal id"))
            .collect(),
        Durability::Volatile,
    )
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            files(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// Write one blob and one record through a handle opened with `options`; the files left behind.
fn written(options: &OpenOptions) -> (tempfile::TempDir, Vec<PathBuf>) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("s");
    let h = registry::open_named_with("fs", &Endpoint::path(&root), &needs(), options).unwrap();
    h.put("record", b"v".to_vec(), None).unwrap();
    let blob = h.blob().expect("the needs name the blob kind");
    blob.write("tool", b"v".to_vec()).unwrap();
    assert!(blob.create_exclusive("once", b"v".to_vec()).unwrap());
    let mut out = Vec::new();
    files(&root, &mut out);
    assert_eq!(out.len(), 3, "{out:?}");
    (dir, out)
}

#[test]
fn owner_only_covers_blob_and_key_value_files() {
    let (_dir, closed) = written(&OpenOptions::new().with_owner_only());
    for p in closed {
        assert!(owner_only_reading(&p).unwrap(), "{p:?}");
    }
}

#[cfg(unix)]
#[test]
fn executable_covers_blob_files_and_not_records() {
    use std::os::unix::fs::PermissionsExt;
    let options = OpenOptions::new().with_executable().with_owner_only();
    let (_dir, all) = written(&options);
    for p in all {
        let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        let blob = p.ends_with("tool") || p.ends_with("once");
        assert_eq!(mode, if blob { 0o700 } else { 0o600 }, "{p:?}");
    }
}

#[test]
fn an_id_with_no_files_of_its_own_refuses_both() {
    let open = |o: OpenOptions| {
        registry::open_named_with("memory", &Endpoint::None, &needs(), &o).unwrap_err()
    };
    let e = open(OpenOptions::new().with_owner_only());
    assert!(
        matches!(e, OpenError::OwnerOnlyUnsupported { id: "memory" }),
        "{e}"
    );
    let e = open(OpenOptions::new().with_executable());
    assert!(
        matches!(e, OpenError::ExecutableUnsupported { id: "memory" }),
        "{e}"
    );
}

#[test]
fn a_file_mode_need_is_met_only_with_owner_only() {
    let needs = ProviderNeeds::new(
        vec![CapabilityId::new("blob.file_mode").expect("a literal id")],
        Durability::Volatile,
    );
    let dir = tempfile::tempdir().unwrap();
    let at = Endpoint::path(dir.path().join("s"));
    let e = registry::open_named_with("fs", &at, &needs, &OpenOptions::new()).unwrap_err();
    assert!(matches!(e, OpenError::Unmet(_)), "{e}");
    registry::open_named_with("fs", &at, &needs, &OpenOptions::new().with_owner_only()).unwrap();
}
