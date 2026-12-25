// SPDX-License-Identifier: MIT OR Apache-2.0
//! `TextIndex::remove_prefix_erased` over a real SQLite file: it removes every document under a
//! prefix in rounds of 100 and returns how many, leaving the others; and a repeat after a held
//! reader kept the log from being truncated finishes the erasure (the term is in none of the files).
#![cfg(feature = "sqlite")]

use persistant_kv::text::TextIndex;
use persistant_kv::{KvError, KvOnRelational};
use persistant_sqlx::SqliteBackend;

const CANARY: &str = "zzcanaryprefix9d27a1";

fn holds(d: &std::path::Path) -> bool {
    std::fs::read_dir(d).unwrap().any(|e| {
        std::fs::read(e.unwrap().path())
            .unwrap()
            .windows(CANARY.len())
            .any(|w| w == CANARY.as_bytes())
    })
}

fn dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("persistant-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[tokio::test]
async fn it_removes_every_document_under_the_prefix_over_several_rounds_and_counts_them() {
    let d = dir("textprefixcount");
    let kv = KvOnRelational::open(SqliteBackend::open_durable(d.join("k.db")).await.unwrap())
        .await
        .unwrap();
    let ix = TextIndex::new(&kv);
    // 250 documents under `a/` (three rounds of 100, 100, 50) and 3 elsewhere.
    for i in 0..250 {
        ix.put("i", &format!("a/{i:03}"), &[("w".to_string(), 2)])
            .await
            .unwrap();
    }
    for i in 0..3 {
        ix.put("i", &format!("b/{i}"), &[("w".to_string(), 1)])
            .await
            .unwrap();
    }
    assert_eq!(ix.remove_prefix_erased("i", "a/").await.unwrap(), 250);
    let st = ix.stats("i").await.unwrap();
    assert_eq!((st.docs, st.total_len), (3, 3));
    let left = ix.docs("i", None, 10).await.unwrap();
    assert_eq!(left.ids, ["b/0", "b/1", "b/2"]);
    // Nothing under the prefix any more.
    assert_eq!(ix.remove_prefix_erased("i", "a/").await.unwrap(), 0);
    // An empty prefix removes the rest, and the index then holds no keys.
    assert_eq!(ix.remove_prefix_erased("i", "").await.unwrap(), 3);
    let st = ix.stats("i").await.unwrap();
    assert_eq!((st.docs, st.total_len), (0, 0));
    assert_eq!(ix.remove_prefix_erased("i", "").await.unwrap(), 0);
    drop(kv);
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn a_repeat_after_a_held_reader_finishes_the_prefix_erasure() {
    let d = dir("textprefixretry");
    let path = d.join("k.db");
    let kv = KvOnRelational::open(SqliteBackend::open_durable(&path).await.unwrap())
        .await
        .unwrap();
    let ix = TextIndex::new(&kv);
    for i in 0..20 {
        ix.put("i", &format!("f{i:02}"), &[("filler".to_string(), 1)])
            .await
            .unwrap();
    }
    ix.put("i", "d1", &[(CANARY.to_string(), 2)]).await.unwrap();

    let reader = SqliteBackend::open_durable(&path).await.unwrap();
    let mut conn = reader.pool().acquire().await.unwrap();
    sqlx::query("BEGIN").execute(&mut *conn).await.unwrap();
    sqlx::query("SELECT count(*) FROM persistant_kv")
        .fetch_one(&mut *conn)
        .await
        .unwrap();

    match ix.remove_prefix_erased("i", "d").await {
        Err(KvError::Backend(m)) => assert!(m.contains("write-ahead log"), "{m}"),
        other => panic!("a held reader did not make the erased removal report: {other:?}"),
    }
    assert_eq!(ix.doc_len("i", "d1").await.unwrap(), None);
    assert!(
        holds(&d),
        "control: the term should still be in the log while the reader holds it"
    );

    sqlx::query("ROLLBACK").execute(&mut *conn).await.unwrap();
    drop(conn);
    // The repeat finds nothing under the prefix and the erased step truncates the log.
    assert_eq!(ix.remove_prefix_erased("i", "d").await.unwrap(), 0);
    assert!(!holds(&d), "the term survived the repeat call");
    drop(kv);
    let _ = std::fs::remove_dir_all(&d);
}
