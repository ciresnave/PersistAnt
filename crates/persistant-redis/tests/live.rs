// SPDX-License-Identifier: MIT OR Apache-2.0
//! `RedisKv` against a real server. Needs `PERSISTANT_TEST_REDIS_URL` (`redis://127.0.0.1:6379`);
//! without it every test here returns at once.

use persistant_core::Config;
use persistant_kv::conformance::{Leaf, certify};
use persistant_kv::{KvBackend, KvError};
use persistant_redis::{RedisKv, RedisOptions};
use std::time::Duration;

fn url() -> Option<String> {
    let url = std::env::var("PERSISTANT_TEST_REDIS_URL").ok();
    if url.is_none() {
        eprintln!("skipped: PERSISTANT_TEST_REDIS_URL is not set");
    }
    url
}

/// A store in a namespace of its own, so tests do not see each other.
async fn open(url: &str, name: &str) -> RedisKv {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    RedisKv::open_with(
        url,
        RedisOptions::new()
            .allow_plaintext()
            .namespace(format!("persistant-test:{name}:{nanos}:")),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn every_leaf_but_the_call_bound_passes() {
    let Some(url) = url() else { return };
    let kv = open(&url, "leaves").await;
    let rows = certify(&kv, &Config::new(), &Config::new()).await;
    assert_eq!(rows.len(), Leaf::ALL.len());
    for c in &rows {
        let expected = c.leaf != Leaf::BoundedCall;
        assert_eq!(
            c.row.enabled,
            expected,
            "{}: {:?} {}",
            c.leaf.id(),
            c.row.reason,
            c.row.note
        );
    }
}

#[tokio::test]
async fn an_unprotected_url_is_refused_unless_allowed() {
    let Some(url) = url() else { return };
    if !url.starts_with("redis://") {
        return;
    }
    let refused = RedisKv::open(&url).await;
    assert!(
        matches!(refused, Err(KvError::Unsupported(_))),
        "{refused:?}"
    );
}

#[tokio::test]
async fn expired_keys_are_skipped_across_pages_and_purged() {
    let Some(url) = url() else { return };
    let kv = open(&url, "expiry").await;
    // More than one page of the script's own walk (256), with live keys between expired ones.
    for i in 0..600 {
        let ttl = (i % 3 != 0).then(|| Duration::from_millis(200));
        kv.put(&format!("p/{i:04}"), b"v".to_vec(), ttl)
            .await
            .unwrap();
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(kv.count("p/").await.unwrap(), 200);
    let mut seen = Vec::new();
    let mut after = None::<String>;
    loop {
        let page = kv
            .ordered_scan_values("p/", after.as_deref(), 7)
            .await
            .unwrap();
        assert!(page.entries.len() <= 7);
        seen.extend(page.entries.into_iter().map(|(k, _)| k));
        match page.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    let expected: Vec<String> = (0..600).step_by(3).map(|i| format!("p/{i:04}")).collect();
    assert_eq!(seen, expected);
    assert_eq!(kv.purge_expired().await.unwrap(), 400);
    assert_eq!(kv.purge_expired().await.unwrap(), 0);
    assert_eq!(kv.count("p/").await.unwrap(), 200);
}

#[tokio::test]
async fn two_namespaces_do_not_see_each_other() {
    let Some(url) = url() else { return };
    let (a, b) = (open(&url, "a").await, open(&url, "b").await);
    a.put("k", b"a".to_vec(), None).await.unwrap();
    assert_eq!(b.get("k").await.unwrap(), None);
    assert_eq!(b.count("").await.unwrap(), 0);
    assert_eq!(a.count("").await.unwrap(), 1);
}

#[tokio::test]
async fn the_store_names_its_backend_version_and_namespace() {
    let Some(url) = url() else { return };
    let kv = open(&url, "names").await;
    assert!(
        ["redis", "valkey"].contains(&kv.backend()),
        "{}",
        kv.backend()
    );
    let v = kv.version();
    assert!(
        v.split('.').count() >= 2 && v.chars().next().is_some_and(|c| c.is_ascii_digit()),
        "{v}"
    );
    let shown = format!("{kv:?}");
    assert!(
        shown.contains("RedisKv") && shown.contains(kv.backend()) && shown.contains(v),
        "{shown}"
    );
    assert!(shown.contains("persistant-test:names:"), "{shown}");
}
