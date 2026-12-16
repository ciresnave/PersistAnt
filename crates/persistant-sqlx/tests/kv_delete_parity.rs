// SPDX-License-Identifier: MIT OR Apache-2.0
//! Parity for `KvOnRelational::delete` on SQLite (ROADMAP row 59 follow-up): the translated statement and an
//! independent hand-written one, run on identical tables, leave the same rows, for a present key, an absent key,
//! an empty key and a binary key. Test only: nothing public changes.
//!
//! Mutation: change `k = ?1` to `k <> ?1` in `REFERENCE` and `translated_delete_matches_the_reference` fails.
#![cfg(feature = "sqlite")]

use persistant_kv::{KvBackend, KvOnRelational};
use persistant_relational::{RelationalBackend, Value};
use persistant_sqlx::SqliteBackend;

const REFERENCE: &str = "DELETE FROM persistant_kv WHERE k = ?1";
const KEYS: [&str; 4] = ["present", "", "bin\u{0}ary", "other"];

fn fresh_path(tag: &str) -> std::path::PathBuf {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("persistant-del{tag}-{}-{n}.db", std::process::id()))
}

fn cleanup(path: &std::path::Path) {
    for ext in ["", "-wal", "-shm"] {
        let mut p = path.as_os_str().to_owned();
        p.push(ext);
        let _ = std::fs::remove_file(p);
    }
}

async fn keys_left(db: &SqliteBackend) -> Vec<Vec<u8>> {
    let rows = db
        .query("SELECT k FROM persistant_kv ORDER BY k", &[])
        .await
        .unwrap();
    rows.iter().map(|r| r.bytes(0).unwrap().to_vec()).collect()
}

#[tokio::test]
async fn translated_delete_matches_the_reference() {
    // Two identical databases: one is emptied by `KvOnRelational::delete`, the other by the reference statement.
    let (pa, pb) = (fresh_path("a"), fresh_path("b"));
    let raw_a = SqliteBackend::open(&pa).await.unwrap();
    let kv = KvOnRelational::open(SqliteBackend::open(&pa).await.unwrap())
        .await
        .unwrap();
    let raw_b = SqliteBackend::open(&pb).await.unwrap();
    let _make_table = KvOnRelational::open(SqliteBackend::open(&pb).await.unwrap())
        .await
        .unwrap();
    for k in KEYS {
        kv.put(k, k.as_bytes().to_vec(), None).await.unwrap();
        raw_b
            .execute(
                "INSERT INTO persistant_kv (k, v, expires_ms) VALUES (?1, ?1, NULL)",
                &[Value::Bytes(k.as_bytes().to_vec())],
            )
            .await
            .unwrap();
    }
    assert_eq!(
        keys_left(&raw_a).await,
        keys_left(&raw_b).await,
        "same start"
    );
    let start = keys_left(&raw_a).await.len();
    assert_eq!(start, 4);
    // Present, absent, empty and binary keys; deleting twice and deleting what was never there both succeed.
    for k in ["present", "absent", "", "bin\u{0}ary", "present"] {
        kv.delete(k).await.unwrap();
        raw_b
            .execute(REFERENCE, &[Value::Bytes(k.as_bytes().to_vec())])
            .await
            .unwrap();
        assert_eq!(
            keys_left(&raw_a).await,
            keys_left(&raw_b).await,
            "after deleting {k:?}"
        );
    }
    // Control: three keys went and one stayed, so the comparison is not two empty tables agreeing.
    assert_eq!(keys_left(&raw_a).await, vec![b"other".to_vec()]);
    cleanup(&pa);
    cleanup(&pb);
}
