// SPDX-License-Identifier: MIT OR Apache-2.0
//! Parity for `KvOnRelational::get` on SQLite (ROADMAP row 59 follow-up, `docs/SQLX-INVENTORY.md`):
//! the statement UniSQL translates is run beside an independent hand-written SQLite statement over the
//! same rows, and both must return the same value for every key. The reference reads the clock another
//! way (`strftime('%s')`, whole seconds), so a shared mistake in the clock expression cannot hide.
//! Test only: nothing public changes.
//!
//! Mutation: change `> ?2` in `REFERENCE` to `< ?2` and `translated_get_matches_the_reference` fails.
#![cfg(feature = "sqlite")]

use persistant_kv::{KvBackend, KvOnRelational};
use persistant_relational::{RelationalBackend, Value};
use persistant_sqlx::SqliteBackend;

const REFERENCE: &str = "SELECT v FROM persistant_kv WHERE k = ?1 \
     AND (expires_ms IS NULL OR expires_ms > CAST(strftime('%s', 'now') AS INTEGER) * 1000 + ?2)";

fn fresh_path() -> std::path::PathBuf {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "persistant-getparity-{}-{n}.db",
        std::process::id()
    ))
}

fn cleanup(path: &std::path::Path) {
    for ext in ["", "-wal", "-shm"] {
        let mut p = path.as_os_str().to_owned();
        p.push(ext);
        let _ = std::fs::remove_file(p);
    }
}

async fn reference(db: &SqliteBackend, key: &str) -> Option<Vec<u8>> {
    let rows = db
        .query(
            REFERENCE,
            &[Value::Bytes(key.as_bytes().to_vec()), Value::Int(0)],
        )
        .await
        .unwrap();
    rows.first().and_then(|r| r.bytes(0)).map(<[u8]>::to_vec)
}

#[tokio::test]
async fn translated_get_matches_the_reference() {
    let path = fresh_path();
    let raw = SqliteBackend::open(&path).await.unwrap();
    // Creates the table; the raw handle then seeds rows the adapter's own `put` cannot make (an expiry in the past).
    let kv = KvOnRelational::open(SqliteBackend::open(&path).await.unwrap())
        .await
        .unwrap();
    let hour_ahead = Value::Int(
        (std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64)
            + 3_600_000,
    );
    let seed = "INSERT INTO persistant_kv (k, v, expires_ms) VALUES (?1, ?2, ?3)";
    for (k, v, exp) in [
        ("forever", vec![1u8], Value::Null),
        ("later", vec![2], hour_ahead),
        ("gone", vec![3], Value::Int(1)),
        ("empty", vec![], Value::Null),
        ("bin\u{0}ary", vec![0, 255, 7], Value::Null),
    ] {
        raw.execute(
            seed,
            &[Value::Bytes(k.as_bytes().to_vec()), Value::Bytes(v), exp],
        )
        .await
        .unwrap();
    }
    let mut seen_some = 0;
    let mut seen_none = 0;
    for key in [
        "forever",
        "later",
        "gone",
        "empty",
        "bin\u{0}ary",
        "absent",
        "",
    ] {
        let theirs = kv.get(key).await.unwrap();
        let ours = reference(&raw, key).await;
        assert_eq!(theirs, ours, "key {key:?}");
        if theirs.is_some() {
            seen_some += 1
        } else {
            seen_none += 1
        }
    }
    // Control: the comparison saw hits and misses, so it is not two empty answers agreeing.
    assert_eq!((seen_some, seen_none), (4, 3));
    assert_eq!(
        kv.get("gone").await.unwrap(),
        None,
        "an expired row is not returned"
    );
    cleanup(&path);
}
