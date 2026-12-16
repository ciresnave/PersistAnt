// SPDX-License-Identifier: MIT OR Apache-2.0
//! Parity for the reads and scans of `KvOnRelational` on SQLite (ROADMAP row 59 follow-up): `ordered_scan_values`,
//! `ordered_scan`, `prefix_list`, `count`, `ttl_remaining` and `purge_expired`, whose statements UniSQL translates,
//! against a plain Rust model of what they must return (filter by prefix, drop expired rows, order by key bytes,
//! page). Same table, same inputs, for every prefix, cursor and page size listed. Test only.
//!
//! Mutation: change `k > a` to `k >= a` in `model` and `scans_and_counts_match_the_model` fails.
#![cfg(feature = "sqlite")]

use persistant_kv::{KvBackend, KvOnRelational};
use persistant_relational::{RelationalBackend, Value};
use persistant_sqlx::SqliteBackend;
use std::time::Duration;

fn fresh_path() -> std::path::PathBuf {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("persistant-scan-{}-{n}.db", std::process::id()))
}

fn cleanup(path: &std::path::Path) {
    for ext in ["", "-wal", "-shm"] {
        let mut p = path.as_os_str().to_owned();
        p.push(ext);
        let _ = std::fs::remove_file(p);
    }
}

/// (key, value, live): the rows seeded. Rows that are not live carry an expiry in the past.
const ROWS: [(&str, &str, bool); 10] = [
    ("", "empty-key", true),
    ("a", "a", true),
    ("ab", "ab", true),
    ("abc", "abc", true),
    ("abd", "abd-expired", false),
    ("b", "b", true),
    ("b/1", "b1", true),
    ("b/2", "b2-expired", false),
    ("z", "z", true),
    ("\u{7f}\u{10ffff}", "top", true),
];

/// The page a scan must return: `(entries, next)`.
fn model(
    prefix: &str,
    after: Option<&str>,
    limit: usize,
) -> (Vec<(String, Vec<u8>)>, Option<String>) {
    let mut live: Vec<(String, Vec<u8>)> = ROWS
        .iter()
        .filter(|(k, _, live)| *live && k.starts_with(prefix))
        .filter(|(k, _, _)| after.is_none_or(|a| *k > a))
        .map(|(k, v, _)| (k.to_string(), v.as_bytes().to_vec()))
        .collect();
    live.sort();
    let more = live.len() > limit;
    live.truncate(limit);
    let next = if more {
        live.last().map(|(k, _)| k.clone())
    } else {
        None
    };
    (live, next)
}

#[tokio::test]
async fn scans_and_counts_match_the_model() {
    let path = fresh_path();
    let raw = SqliteBackend::open(&path).await.unwrap();
    let kv = KvOnRelational::open(SqliteBackend::open(&path).await.unwrap())
        .await
        .unwrap();
    for (k, v, live) in ROWS {
        raw.execute(
            "INSERT INTO persistant_kv (k, v, expires_ms) VALUES (?1, ?2, ?3)",
            &[
                Value::Bytes(k.as_bytes().to_vec()),
                Value::Bytes(v.as_bytes().to_vec()),
                if live { Value::Null } else { Value::Int(1) },
            ],
        )
        .await
        .unwrap();
    }
    let (mut pages, mut empty_pages, mut with_next) = (0, 0, 0);
    for prefix in ["", "a", "ab", "b", "b/", "zz", "\u{7f}"] {
        for after in [
            None,
            Some(""),
            Some("a"),
            Some("ab"),
            Some("abc"),
            Some("zzz"),
        ] {
            for limit in [1usize, 2, 3, 100] {
                let (entries, next) = model(prefix, after, limit);
                let got = kv.ordered_scan_values(prefix, after, limit).await.unwrap();
                assert_eq!(
                    (got.entries.clone(), got.next.clone()),
                    (entries.clone(), next.clone()),
                    "ordered_scan_values {prefix:?} after {after:?} limit {limit}"
                );
                let keys: Vec<String> = entries.iter().map(|(k, _)| k.clone()).collect();
                for page in [
                    kv.ordered_scan(prefix, after, limit).await.unwrap(),
                    kv.prefix_list(prefix, after, limit).await.unwrap(),
                ] {
                    assert_eq!(
                        (page.keys, page.next),
                        (keys.clone(), next.clone()),
                        "keys {prefix:?} {after:?} {limit}"
                    );
                }
                pages += 1;
                empty_pages += usize::from(entries.is_empty());
                with_next += usize::from(next.is_some());
            }
        }
        let want = ROWS
            .iter()
            .filter(|(k, _, live)| *live && k.starts_with(prefix))
            .count() as u64;
        assert_eq!(kv.count(prefix).await.unwrap(), want, "count {prefix:?}");
    }
    // Control: the grid had full pages, empty pages and continuations, so it is not one shape repeated.
    assert!(
        pages > 100 && empty_pages > 10 && with_next > 10,
        "{pages} {empty_pages} {with_next}"
    );

    // Remaining time: none for a key without an expiry, an expired row and an absent key; about the ttl for a live one.
    kv.put("ttl", b"t".to_vec(), Some(Duration::from_secs(3600)))
        .await
        .unwrap();
    assert_eq!(kv.ttl_remaining("a").await.unwrap(), None);
    assert_eq!(kv.ttl_remaining("abd").await.unwrap(), None);
    assert_eq!(kv.ttl_remaining("absent").await.unwrap(), None);
    let left = kv.ttl_remaining("ttl").await.unwrap().expect("a live ttl");
    assert!(
        left <= Duration::from_secs(3600) && left > Duration::from_secs(3590),
        "{left:?}"
    );

    // `purge_expired` removes exactly the two expired rows and leaves every live one (and a second call finds none).
    assert_eq!(kv.purge_expired().await.unwrap(), 2);
    assert_eq!(kv.purge_expired().await.unwrap(), 0);
    assert_eq!(kv.count("").await.unwrap(), 9); // 8 live seeded rows + "ttl"
    cleanup(&path);
}
