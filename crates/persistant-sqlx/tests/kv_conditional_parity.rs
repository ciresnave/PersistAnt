// SPDX-License-Identifier: MIT OR Apache-2.0
//! Parity for the conditional writes of `KvOnRelational` on SQLite (ROADMAP row 59 follow-up): `put_if_absent`,
//! `compare_and_swap` and `compare_and_delete`, translated by UniSQL, against independent hand-written SQLite
//! statements on a twin database. After every step the answer (true when exactly one row was changed) and the
//! whole table must agree; expiries to 1.5 s, because the reference reads the clock in whole seconds. Rows
//! expired in the past are seeded with `expires_ms = 1`, so no step sits on a clock boundary. Test only.
//!
//! Mutation: drop `AND (expires_ms IS NULL OR expires_ms > NOW)` from `CAS` and the expired-row step fails.
#![cfg(feature = "sqlite")]

use persistant_kv::{KvBackend, KvOnRelational};
use persistant_relational::{RelationalBackend, Value};
use persistant_sqlx::SqliteBackend;
use std::time::Duration;

const NOW: &str = "CAST(strftime('%s', 'now') AS INTEGER) * 1000";

fn fresh_path(tag: &str) -> std::path::PathBuf {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "persistant-cond{tag}-{}-{n}.db",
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

fn bytes(s: &str) -> Value {
    Value::Bytes(s.as_bytes().to_vec())
}

fn ttl_ms(ttl: Option<Duration>) -> Value {
    Value::Int(ttl.map_or(-1, |d| d.as_millis().max(1) as i64))
}

async fn table(db: &SqliteBackend) -> Vec<(Vec<u8>, Vec<u8>, Option<i64>)> {
    let rows = db
        .query("SELECT k, v, expires_ms FROM persistant_kv ORDER BY k", &[])
        .await
        .unwrap();
    rows.iter()
        .map(|r| {
            let e = match &r.values[2] {
                Value::Int(n) => Some(*n),
                Value::Null => None,
                other => panic!("expires_ms is {other:?}"),
            };
            (
                r.bytes(0).unwrap().to_vec(),
                r.bytes(1).unwrap().to_vec(),
                e,
            )
        })
        .collect()
}

fn same(a: &[(Vec<u8>, Vec<u8>, Option<i64>)], b: &[(Vec<u8>, Vec<u8>, Option<i64>)], at: &str) {
    assert_eq!(a.len(), b.len(), "{at}: row count");
    for (x, y) in a.iter().zip(b) {
        assert_eq!((&x.0, &x.1), (&y.0, &y.1), "{at}: key and value");
        match (x.2, y.2) {
            (None, None) => {}
            (Some(p), Some(q)) => assert!((p - q).abs() <= 1500, "{at}: expiry {p} vs {q}"),
            other => panic!("{at}: expiry presence differs {other:?}"),
        }
    }
}

enum Op {
    PutIfAbsent(&'static str, &'static str, Option<Duration>),
    Swap(&'static str, &'static str, &'static str, Option<Duration>),
    DeleteIf(&'static str, &'static str),
}

#[tokio::test]
async fn translated_conditional_writes_match_the_reference() {
    let (pa, pb) = (fresh_path("a"), fresh_path("b"));
    let raw_a = SqliteBackend::open(&pa).await.unwrap();
    let kv = KvOnRelational::open(SqliteBackend::open(&pa).await.unwrap())
        .await
        .unwrap();
    let raw_b = SqliteBackend::open(&pb).await.unwrap();
    let _table_b = KvOnRelational::open(SqliteBackend::open(&pb).await.unwrap())
        .await
        .unwrap();
    let hour = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
        + 3_600_000;
    for db in [&raw_a, &raw_b] {
        for (k, v, e) in [
            ("k1", "v1", Value::Null),
            ("k2", "v2", Value::Int(hour)),
            ("x", "old", Value::Int(1)),
            ("y", "ystale", Value::Int(1)),
        ] {
            db.execute(
                "INSERT INTO persistant_kv (k, v, expires_ms) VALUES (?1, ?2, ?3)",
                &[bytes(k), bytes(v), e],
            )
            .await
            .unwrap();
        }
    }
    same(&table(&raw_a).await, &table(&raw_b).await, "start");

    let hour_ttl = Some(Duration::from_secs(3600));
    let ops = [
        Op::PutIfAbsent("k1", "nope", None),         // live: refused
        Op::PutIfAbsent("new", "n1", None),          // absent: made
        Op::PutIfAbsent("x", "reclaimed", hour_ttl), // expired: reclaimed
        Op::PutIfAbsent("x", "again", None),         // now live: refused
        Op::Swap("k1", "v1", "v1b", None),           // matches: swapped
        Op::Swap("k1", "v1", "v1c", None),           // stale expectation: refused
        Op::Swap("absent", "v", "w", None),          // absent: refused
        Op::Swap("y", "ystale", "revived", None),    // expired: refused
        Op::Swap("k2", "v2", "v2b", hour_ttl),       // matches, new expiry
        Op::DeleteIf("k2", "wrong"),                 // wrong value: refused
        Op::DeleteIf("y", "ystale"),                 // expired: refused
        Op::DeleteIf("absent", "v"),                 // absent: refused
        Op::DeleteIf("k2", "v2b"),                   // matches: deleted
    ];
    let (mut yes, mut no) = (0, 0);
    for (n, op) in ops.into_iter().enumerate() {
        let (theirs, reference) = match op {
            Op::PutIfAbsent(k, v, ttl) => (
                kv.put_if_absent(k, v.as_bytes().to_vec(), ttl).await.unwrap(),
                raw_b
                    .execute(
                        &format!(
                            "INSERT INTO persistant_kv (k, v, expires_ms) VALUES (?1, ?2, \
                             CASE WHEN ?3 < 0 THEN NULL ELSE {NOW} + ?3 END) \
                             ON CONFLICT (k) DO UPDATE SET v = excluded.v, expires_ms = excluded.expires_ms \
                             WHERE persistant_kv.expires_ms IS NOT NULL AND persistant_kv.expires_ms <= {NOW}"
                        ),
                        &[bytes(k), bytes(v), ttl_ms(ttl)],
                    )
                    .await
                    .unwrap(),
            ),
            Op::Swap(k, expected, new, ttl) => (
                kv.compare_and_swap(k, expected.as_bytes(), new.as_bytes().to_vec(), ttl)
                    .await
                    .unwrap(),
                raw_b
                    .execute(
                        &format!(
                            "UPDATE persistant_kv SET v = ?3, \
                             expires_ms = CASE WHEN ?4 < 0 THEN NULL ELSE {NOW} + ?4 END \
                             WHERE k = ?1 AND v = ?2 AND (expires_ms IS NULL OR expires_ms > {NOW})"
                        ),
                        &[bytes(k), bytes(expected), bytes(new), ttl_ms(ttl)],
                    )
                    .await
                    .unwrap(),
            ),
            Op::DeleteIf(k, expected) => (
                kv.compare_and_delete(k, expected.as_bytes()).await.unwrap(),
                raw_b
                    .execute(
                        &format!(
                            "DELETE FROM persistant_kv WHERE k = ?1 AND v = ?2 \
                             AND (expires_ms IS NULL OR expires_ms > {NOW})"
                        ),
                        &[bytes(k), bytes(expected)],
                    )
                    .await
                    .unwrap(),
            ),
        };
        assert_eq!(theirs, reference == 1, "step {n}: answer");
        if theirs {
            yes += 1
        } else {
            no += 1
        }
        same(
            &table(&raw_a).await,
            &table(&raw_b).await,
            &format!("after step {n}"),
        );
    }
    // Control: both outcomes occurred, so the comparison is not one answer repeated.
    assert_eq!((yes, no), (5, 8));
    cleanup(&pa);
    cleanup(&pb);
}
