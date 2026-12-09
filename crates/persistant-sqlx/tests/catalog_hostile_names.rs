// SPDX-License-Identifier: MIT OR Apache-2.0
//! Hardening probe: the SQLite catalog reader puts table and index names into `PRAGMA` statements.
//! A table named with a quote and a statement must be read back as data, never run.
#![cfg(feature = "sqlite")]

use persistant_relational::RelationalBackend;
use persistant_relational::catalog::read_catalog;
use std::collections::BTreeMap;

const HOSTILE: &str = "a\" ); DROP TABLE victim; --";

#[tokio::test]
async fn a_table_and_an_index_named_like_sql_are_read_as_names() {
    let path = std::env::temp_dir().join(format!("persistant-hostile-{}.db", std::process::id()));
    // A run that failed leaves its file behind, and a later process can get the same id.
    for ext in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{ext}", path.display()));
    }
    let db = persistant_sqlx::SqliteBackend::open(&path).await.unwrap();
    let q = |n: &str| format!("\"{}\"", n.replace('"', "\"\""));
    for sql in [
        "CREATE TABLE victim (id INTEGER PRIMARY KEY)".to_string(),
        "INSERT INTO victim VALUES (1)".to_string(),
        format!(
            "CREATE TABLE {} (id INTEGER PRIMARY KEY, v TEXT)",
            q(HOSTILE)
        ),
        format!(
            "CREATE UNIQUE INDEX {} ON {} (v)",
            q("i\" ); DROP TABLE victim; --"),
            q(HOSTILE)
        ),
    ] {
        db.execute(&sql, &[]).await.unwrap();
    }

    let c = read_catalog(&db, BTreeMap::new()).await.unwrap();
    let t = c
        .schema
        .tables()
        .find(|t| t.name == [HOSTILE])
        .expect("the hostile table is read back under its own name");
    // Control that the PRAGMAs really ran against it: its columns were read.
    assert_eq!(t.columns.len(), 2, "{:?}", t.columns);
    let victim = db.query("SELECT COUNT(*) FROM victim", &[]).await.unwrap();
    assert_eq!(victim.len(), 1, "the victim table still exists");

    drop(db);
    for ext in ["", "-wal", "-shm"] {
        let mut p = path.as_os_str().to_owned();
        p.push(ext);
        let _ = std::fs::remove_file(p);
    }
}
