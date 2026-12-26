// SPDX-License-Identifier: MIT OR Apache-2.0
//! `persistant_relational::conformance::certify` against a real SQLite file: one row per leaf, in
//! `Leaf::ALL` order, each decided by running the leaf, its known-bad controls and (where it has one)
//! its unconstrained control. Written for the mutation run of `persistant-relational`, whose leaf
//! code was reached by no test (only by the matrix examples).
#![cfg(feature = "sqlite")]

use persistant_core::{Config, Reason};
use persistant_relational::conformance::{Leaf, certify};
use persistant_sqlx::SqliteBackend;

#[tokio::test]
async fn every_leaf_is_decided_on_sqlite() {
    let path = std::env::temp_dir().join(format!("persistant-relcert-{}.db", std::process::id()));
    let db = SqliteBackend::open(&path).await.expect("open");
    let rows = certify(&db, &Config::new(), &Config::new()).await;
    assert_eq!(rows.len(), Leaf::ALL.len());
    let ids: Vec<_> = rows.iter().map(|c| c.leaf.id()).collect();
    let want: Vec<_> = Leaf::ALL.iter().map(|l| l.id()).collect();
    assert_eq!(ids, want);
    const ON: [&str; 12] = [
        "rel.values",
        "rel.transaction",
        "rel.error.unique",
        "rel.foreign_key",
        "rel.check_constraint",
        "rel.isolation.no_dirty_read",
        "rel.savepoint",
        "rel.upsert_where",
        "rel.trigger",
        "rel.unique_index.partial",
        "rel.unique_index.expression",
        "rel.error.not_null",
    ];
    for c in &rows {
        let on = ON.contains(&c.leaf.id());
        assert_eq!(c.row.enabled, on, "{}: {}", c.leaf.id(), c.row.note);
        if on {
            assert_eq!(c.row.reason, None, "{}", c.leaf.id());
        } else {
            // SQLite lacks these (no row locks, JSON or array type, and so on): refused as missing.
            assert_eq!(c.row.reason, Some(Reason::Missing), "{}", c.leaf.id());
            assert!(
                c.row.note.starts_with("database does not support"),
                "{}",
                c.row.note
            );
        }
    }
    drop(db);
    for ext in ["", "-wal", "-shm"] {
        let mut p = path.as_os_str().to_owned();
        p.push(ext);
        let _ = std::fs::remove_file(p);
    }
}
