// SPDX-License-Identifier: MIT OR Apache-2.0
//! The `fs-durable` registry id (ROADMAP row 33): offered at Machine for the blob and key-value
//! leaves, with the claim scoped to what the power-cut rows prove, and not offered where nothing backs it.
#![cfg(all(feature = "registry", any(unix, windows)))]

use persistant::blob::BlobBackend;
use persistant::capability::choose::Durability;
use persistant::capability::provider::ProviderNeeds;
use persistant::capability::{CapabilityId, Matrix};
use persistant::registry::{self, Endpoint, OpenOptions};

fn needs(ids: &[&str], min: Durability) -> ProviderNeeds {
    ProviderNeeds::new(
        ids.iter().map(|s| CapabilityId::new(*s).unwrap()).collect(),
        min,
    )
}

const BLOB: &[&str] = &[
    "blob.read",
    "blob.write",
    "blob.list",
    "blob.create_exclusive",
    "blob.delete",
];

fn ids(n: &ProviderNeeds) -> Vec<&'static str> {
    registry::providers(n)
        .map(|l| l.iter().map(|l| l.id).collect())
        .unwrap_or_default()
}

#[test]
fn only_fs_durable_is_offered_for_the_blob_leaves_at_machine() {
    let machine = ids(&needs(BLOB, Durability::Machine));
    assert_eq!(machine, ["fs-durable"], "{machine:?}");
    let append = ids(&needs(&["blob.append"], Durability::Machine));
    assert_eq!(append, ["fs-durable"], "{append:?}");
    // Controls: at Process `fs` is offered too; the key-value store is Machine over fs-durable
    // only, never over plain `fs`.
    let process = ids(&needs(BLOB, Durability::Process));
    assert!(
        process.contains(&"fs") && process.contains(&"fs-durable"),
        "{process:?}"
    );
    let kv = ids(&needs(
        &["kv.get", "kv.put", "kv.delete"],
        Durability::Machine,
    ));
    assert!(kv.contains(&"fs-durable") && !kv.contains(&"fs"), "{kv:?}");
}

#[test]
fn the_listing_states_the_scope_of_the_claim() {
    let list = registry::providers(&needs(BLOB, Durability::Machine)).unwrap();
    let text = list[0].why().join("\n");
    assert!(text.contains("durability: machine"), "{text}");
    assert!(text.contains("create_exclusive"), "{text}");
    assert!(text.contains("ext4"), "{text}");
    assert!(
        text.contains("replace_atomic") && text.contains("delete"),
        "{text}"
    );
    assert!(text.contains("opendal-fs-sync-append"), "{text}");
    assert!(text.contains("UNVERIFIED"), "{text}");
    assert!(text.contains("NTFS"), "{text}");
}

/// The claim rests on a recorded power-cut row for the same configuration, which held every cycle.
#[test]
fn the_claim_is_backed_by_the_recorded_power_cut_row() {
    // One file per guest operating system: the Linux rows (ext4) and the Windows rows (NTFS).
    for (file, fs, os) in [
        (
            include_str!("../matrix/opendal-machine.tsv"),
            "ext4",
            "linux",
        ),
        (
            include_str!("../matrix/opendal-machine-windows.tsv"),
            "ntfs",
            "windows",
        ),
    ] {
        backed_by_rows(file, fs, os);
    }
}

fn backed_by_rows(file: &str, fs: &str, os: &str) {
    let m = Matrix::parse(file).unwrap();
    for (backend, op) in [
        ("opendal-fs-create", "create_exclusive"),
        ("opendal-fs-sync-write", "write"),
        ("opendal-fs-sync-replace", "replace_atomic"),
        ("opendal-fs-sync-delete", "delete"),
        ("opendal-fs-sync-append", "append"),
        ("opendal-fs-sync-kv", "put"),
    ] {
        let row = m
            .rows()
            .iter()
            .find(|r| r.backend == backend)
            .unwrap_or_else(|| panic!("the {op} power-cut row on {fs}"));
        assert!(row.enabled, "{backend}");
        assert_eq!(row.metadata.get("fs"), Some(fs), "{backend}");
        assert_eq!(row.metadata.get("os"), Some(os), "{backend}");
        assert_eq!(row.config.get("sync_directories"), Some("on"), "{backend}");
        assert_eq!(row.config.get("op"), Some(op), "{backend}");
        assert_eq!(
            row.metadata.get("cycles"),
            row.metadata.get("held"),
            "{backend}"
        );
    }
    // Control: nothing is recorded for an operation that was not cut.
    assert!(
        m.rows()
            .iter()
            .all(|r| r.config.get("op") != Some("write_stream"))
    );
}

#[tokio::test]
async fn it_opens_and_keeps_what_it_is_given() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("store");
    let n = needs(BLOB, Durability::Machine);
    let h = registry::open_named("fs-durable", &Endpoint::path(&root), &n)
        .await
        .unwrap();
    let blob = h.blob().expect("a blob handle");
    assert!(blob.create_exclusive("a/b/c", b"v".to_vec()).await.unwrap());
    assert!(!blob.create_exclusive("a/b/c", b"w".to_vec()).await.unwrap());
    assert_eq!(blob.read("a/b/c").await.unwrap(), Some(b"v".to_vec()));
    // The handle reports the facts its rows are recorded under.
    assert_eq!(blob.config().get("sync_directories"), Some("on"));
    // Control: plain `fs` does not.
    let plain = registry::open_named("fs", &Endpoint::path(dir.path().join("plain")), &n).await;
    assert!(plain.is_err(), "fs is not offered at Machine");
    let plain = registry::open_named(
        "fs",
        &Endpoint::path(dir.path().join("plain")),
        &needs(BLOB, Durability::Process),
    )
    .await
    .unwrap();
    assert_eq!(plain.blob().unwrap().config().get("sync_directories"), None);
    // The owner-only option applies to it as to `fs`.
    registry::open_named_with(
        "fs-durable",
        &Endpoint::path(dir.path().join("private")),
        &n,
        &OpenOptions::new().with_owner_only(),
    )
    .await
    .unwrap();
}
