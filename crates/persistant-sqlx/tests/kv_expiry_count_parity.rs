// SPDX-License-Identifier: MIT OR Apache-2.0
//! Parity for `KvOnRelational::{ttl_remaining, purge_expired, count}` on SQLite (ROADMAP row 59 follow-up): each
//! translated statement runs beside an independent hand-written one over the same rows. Rows expire an hour either
//! side of now, so the whole-second clock the references read cannot disagree with the translated millisecond one.
//! Test only: nothing public changes.
//!
//! Mutations: change `> ?2` to `< ?2` in `REF_TTL` and `ttl_remaining_matches_the_reference` fails; change `<= ?1`
//! to `>= ?1` in `REF_PURGE` and `purge_expired_matches_the_reference` fails; drop `AND k < ?2` from `REF_COUNT` and
//! `count_matches_the_reference` fails.
#![cfg(feature = "sqlite")]

use persistant_kv::{KvBackend, KvOnRelational};
use persistant_relational::{RelationalBackend, Value};
use persistant_sqlx::SqliteBackend;
use std::time::Duration;

const HOUR_MS: i64 = 3_600_000;
const REF_TTL: &str = "SELECT expires_ms - ?2 FROM persistant_kv WHERE k = ?1 \
     AND expires_ms IS NOT NULL AND expires_ms > ?2";
const REF_PURGE: &str =
    "DELETE FROM persistant_kv WHERE expires_ms IS NOT NULL AND expires_ms <= ?1";
const REF_COUNT: &str = "SELECT count(*) FROM persistant_kv WHERE k >= ?1 AND k < ?2 \
     AND (expires_ms IS NULL OR expires_ms > ?3)";

fn fresh_path() -> std::path::PathBuf {
    // The clock alone is not unique: on macOS its resolution is a microsecond, so tests that start together
    // (the three here run in parallel) can read the same value and share one database file.
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let seq = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "persistant-expiryparity-{}-{n}-{seq}.db",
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

fn now_ms() -> i64 {
    i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
}

fn b(s: &str) -> Value {
    Value::Bytes(s.as_bytes().to_vec())
}

/// `(key, expires_ms)`: live without expiry, live for an hour, expired an hour ago, and a second prefix.
fn rows(now: i64) -> Vec<(&'static str, Option<i64>)> {
    vec![
        ("a/forever", None),
        ("a/soon", Some(now + HOUR_MS)),
        ("a/gone", Some(now - HOUR_MS)),
        ("a/bin\u{0}ary", Some(now + HOUR_MS)),
        ("b/live", None),
        ("b/gone", Some(now - HOUR_MS)),
    ]
}

/// One database opened through `KvOnRelational` (so the table is the adapter's own), then filled directly.
async fn fill(path: &std::path::Path) -> (SqliteBackend, KvOnRelational<SqliteBackend>) {
    let raw = SqliteBackend::open(path).await.unwrap();
    let kv = KvOnRelational::open(SqliteBackend::open(path).await.unwrap())
        .await
        .unwrap();
    for (k, exp) in rows(now_ms()) {
        raw.execute(
            "INSERT INTO persistant_kv (k, v, expires_ms) VALUES (?1, ?1, ?2)",
            &[b(k), exp.map_or(Value::Null, Value::Int)],
        )
        .await
        .unwrap();
    }
    (raw, kv)
}

async fn keys(db: &SqliteBackend) -> Vec<Vec<u8>> {
    db.query("SELECT k FROM persistant_kv ORDER BY k", &[])
        .await
        .unwrap()
        .iter()
        .map(|r| r.bytes(0).unwrap().to_vec())
        .collect()
}

#[tokio::test]
async fn ttl_remaining_matches_the_reference() {
    let p = fresh_path();
    let (raw, kv) = fill(&p).await;
    let mut some = 0;
    for (k, _) in rows(0) {
        let got = kv.ttl_remaining(k).await.unwrap();
        let now = now_ms();
        let want = raw
            .query(REF_TTL, &[b(k), Value::Int(now)])
            .await
            .unwrap()
            .first()
            .and_then(|r| r.int(0))
            .map(|ms| Duration::from_millis(u64::try_from(ms).unwrap()));
        match (got, want) {
            (None, None) => {}
            (Some(g), Some(w)) => {
                some += 1;
                assert!(
                    g.abs_diff(w) < Duration::from_secs(5),
                    "{k:?}: {g:?} vs {w:?}"
                );
            }
            (g, w) => panic!("{k:?}: translated {g:?}, reference {w:?}"),
        }
    }
    // Control: the two keys with a future expiry reported one, so the comparison is not all `None`.
    assert_eq!(some, 2);
    assert_eq!(kv.ttl_remaining("absent").await.unwrap(), None);
    cleanup(&p);
}

#[tokio::test]
async fn purge_expired_matches_the_reference() {
    let (pa, pb) = (fresh_path(), fresh_path());
    let (raw_a, kv) = fill(&pa).await;
    let (raw_b, _kv_b) = fill(&pb).await;
    let before = keys(&raw_a).await.len();
    let purged = kv.purge_expired().await.unwrap();
    let reference = raw_b
        .execute(REF_PURGE, &[Value::Int(now_ms())])
        .await
        .unwrap();
    assert_eq!(purged, reference);
    assert_eq!(keys(&raw_a).await, keys(&raw_b).await);
    // Control: two rows were expired and four stayed.
    assert_eq!(purged, 2);
    assert_eq!(keys(&raw_a).await.len(), before - 2);
    assert_eq!(
        kv.purge_expired().await.unwrap(),
        0,
        "nothing left to purge"
    );
    cleanup(&pa);
    cleanup(&pb);
}

#[tokio::test]
async fn count_matches_the_reference() {
    let p = fresh_path();
    let (raw, kv) = fill(&p).await;
    // `("", "")` has no upper bound at all, so the reference's `k < ?2` is replaced by a bound above every key.
    let mut seen = Vec::new();
    for (prefix, upper) in [("a/", "a0"), ("b/", "b0"), ("c/", "c0"), ("a/s", "a/t")] {
        let got = kv.count(prefix).await.unwrap();
        let want = raw
            .query(REF_COUNT, &[b(prefix), b(upper), Value::Int(now_ms())])
            .await
            .unwrap()[0]
            .int(0)
            .unwrap();
        assert_eq!(i64::try_from(got).unwrap(), want, "prefix {prefix:?}");
        seen.push(got);
    }
    // Control: live rows only (expired ones are not counted), and an empty prefix is the whole live table.
    assert_eq!(seen, vec![3, 1, 0, 1]);
    assert_eq!(kv.count("").await.unwrap(), 4);
    cleanup(&p);
}
