// SPDX-License-Identifier: MIT OR Apache-2.0
//! Parity for `KvOnRelational::put` on SQLite (ROADMAP row 59 follow-up): the upsert UniSQL translates is run
//! beside an independent hand-written SQLite upsert, on the same inputs, over fresh and existing keys, with and
//! without a ttl; the stored value and the expiry must agree (the expiry to 1.5 s, because the reference reads
//! the clock in whole seconds). Test only: nothing public changes.
//!
//! Mutation: change `+ ?3` to `+ ?3 + 5000` in `REFERENCE` and `translated_put_matches_the_reference` fails.
#![cfg(feature = "sqlite")]

use persistant_kv::{KvBackend, KvOnRelational};
use persistant_relational::{RelationalBackend, Value};
use persistant_sqlx::SqliteBackend;
use std::time::Duration;

const REFERENCE: &str = "INSERT INTO persistant_kv (k, v, expires_ms) VALUES (?1, ?2, \
     CASE WHEN ?3 < 0 THEN NULL ELSE CAST(strftime('%s', 'now') AS INTEGER) * 1000 + ?3 END) \
     ON CONFLICT (k) DO UPDATE SET v = excluded.v, expires_ms = excluded.expires_ms";

fn fresh_path() -> std::path::PathBuf {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "persistant-putparity-{}-{n}.db",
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

async fn stored(db: &SqliteBackend, key: &str) -> Option<(Vec<u8>, Option<i64>)> {
    let rows = db
        .query(
            "SELECT v, expires_ms FROM persistant_kv WHERE k = ?1",
            &[Value::Bytes(key.as_bytes().to_vec())],
        )
        .await
        .unwrap();
    rows.first().map(|r| {
        let v = r.bytes(0).unwrap().to_vec();
        let e = match &r.values[1] {
            Value::Int(n) => Some(*n),
            Value::Null => None,
            other => panic!("expires_ms is {other:?}"),
        };
        (v, e)
    })
}

#[tokio::test]
async fn translated_put_matches_the_reference() {
    let path = fresh_path();
    let raw = SqliteBackend::open(&path).await.unwrap();
    let kv = KvOnRelational::open(SqliteBackend::open(&path).await.unwrap())
        .await
        .unwrap();
    // (key, value, ttl): fresh without and with a ttl, then each overwritten the other way round, and an empty value.
    let steps: [(&str, &[u8], Option<Duration>); 6] = [
        ("a", b"1", None),
        ("b", b"2", Some(Duration::from_secs(3600))),
        ("a", b"3", Some(Duration::from_secs(60))),
        ("b", b"4", None),
        ("c", b"", None),
        ("d", &[0, 255, 7], Some(Duration::from_millis(1))),
    ];
    let mut with_ttl = 0;
    for (n, (key, value, ttl)) in steps.into_iter().enumerate() {
        // The reference writes under its own key (`ref-<key>`), one step behind in time but with the same history.
        kv.put(key, value.to_vec(), ttl).await.unwrap();
        let ttl_ms = ttl.map_or(-1, |d| d.as_millis().max(1) as i64);
        raw.execute(
            REFERENCE,
            &[
                Value::Bytes(format!("ref-{key}").into_bytes()),
                Value::Bytes(value.to_vec()),
                Value::Int(ttl_ms),
            ],
        )
        .await
        .unwrap();
        let (v1, e1) = stored(&raw, key).await.expect("translated row");
        let (v2, e2) = stored(&raw, &format!("ref-{key}"))
            .await
            .expect("reference row");
        assert_eq!(v1, v2, "step {n} {key:?}: value");
        match (e1, e2) {
            (None, None) => {}
            (Some(a), Some(b)) => {
                with_ttl += 1;
                assert!((a - b).abs() <= 1500, "step {n} {key:?}: expiry {a} vs {b}");
            }
            other => panic!("step {n} {key:?}: expiry presence differs: {other:?}"),
        }
    }
    // Control: some steps had an expiry and some did not, so the comparison was not trivially empty on either side.
    assert_eq!(with_ttl, 3);
    cleanup(&path);
}
