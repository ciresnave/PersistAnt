// SPDX-License-Identifier: MIT OR Apache-2.0
//! `kv.in_relational_transaction` over a real SQLite file.
#![cfg(feature = "sqlite")]

use persistant_core::Config;
use persistant_kv::{KvBackend, KvOnRelational, tx_conformance};
use persistant_relational::{Isolation, RelationalBackend, RelationalTx, Value};
use persistant_sqlx::SqliteBackend;

async fn open(tag: &str) -> (KvOnRelational<SqliteBackend>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("persistant-intx-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create dir");
    let db = SqliteBackend::open(dir.join("kv.sqlite"))
        .await
        .expect("open");
    (KvOnRelational::open(db).await.expect("open kv"), dir)
}

#[tokio::test]
async fn the_leaf_is_on() {
    let (kv, dir) = open("leaf").await;
    let row = tx_conformance::certify(&kv, &Config::new(), &Config::new()).await;
    assert!(row.enabled, "{:?} {}", row.reason, row.note);
    drop(kv);
    let _ = std::fs::remove_dir_all(dir);
}

/// The need the capability is for: the program's own row and a key commit, or not, together.
#[tokio::test]
async fn a_key_and_the_programs_own_row_commit_or_roll_back_together() {
    let (kv, dir) = open("row").await;
    let db = kv.backend_handle();
    db.execute("CREATE TABLE tokens (id INTEGER PRIMARY KEY)", &[])
        .await
        .expect("create");
    for (id, commit) in [(1, false), (2, true)] {
        let mut tx = db.begin(Isolation::ReadCommitted).await.expect("begin");
        tx.execute("INSERT INTO tokens VALUES (?1)", &[Value::Int(id)])
            .await
            .expect("insert");
        kv.put_in(&mut tx, "token", vec![b'a'], None)
            .await
            .expect("put_in");
        if commit {
            tx.commit().await.expect("commit");
        } else {
            tx.rollback().await.expect("rollback");
        }
        let rows = db.query("SELECT id FROM tokens", &[]).await.expect("query");
        assert_eq!(rows.len(), usize::from(commit));
        assert_eq!(kv.get("token").await.expect("get").is_some(), commit);
    }
    drop(kv);
    let _ = std::fs::remove_dir_all(dir);
}
