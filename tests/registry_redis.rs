// SPDX-License-Identifier: MIT OR Apache-2.0
//! The `redis` and `valkey` registry ids. The listing tests need no server; the open tests run
//! against the one `PERSISTANT_TEST_REDIS_URL` names (plaintext, so it is allowed explicitly) and
//! say so and pass when it is unset.
#![cfg(feature = "registry-redis")]

use persistant::capability::CapabilityId;
use persistant::capability::choose::Durability;
use persistant::capability::provider::ProviderNeeds;
use persistant::kv::KvBackend;
use persistant::redis::RedisOptions;
use persistant::registry::{self, Endpoint, OpenError, OpenOptions};

fn needs(durability: Durability) -> ProviderNeeds {
    ProviderNeeds::new(
        vec![
            CapabilityId::new("kv.get").unwrap(),
            CapabilityId::new("kv.compare_and_swap").unwrap(),
        ],
        durability,
    )
}

#[test]
fn both_are_listed_only_where_no_durability_is_asked_for() {
    // `kv.get` alone: `fs`, the control below, has no compare-and-swap.
    let ids = |d| -> Vec<&'static str> {
        let get = ProviderNeeds::new(vec![CapabilityId::new("kv.get").unwrap()], d);
        registry::providers(&get)
            .map(|l| l.iter().map(|l| l.id).collect())
            .unwrap_or_default()
    };
    let volatile = ids(Durability::Volatile);
    assert!(volatile.contains(&"redis"), "{volatile:?}");
    assert!(volatile.contains(&"valkey"), "{volatile:?}");
    // What survives a crash is the server's setting, so neither claims a class.
    let process = ids(Durability::Process);
    assert!(process.contains(&"fs"), "control: {process:?}");
    assert!(!process.contains(&"redis"), "{process:?}");
    assert!(!process.contains(&"valkey"), "{process:?}");
}

#[tokio::test]
async fn an_unprotected_url_is_refused_unless_allowed() {
    // Nothing listens here: the refusal comes before any connection.
    let url = Endpoint::Secret(persistant::relational::ConnectionSecret::literal(
        "redis://user:canary-pw@127.0.0.1:1",
    ));
    let e = registry::open_named("redis", &url, &needs(Durability::Volatile))
        .await
        .unwrap_err();
    let text = format!("{e} {e:?}");
    assert!(text.contains("unprotected"), "{text}");
    assert!(!text.contains("canary-pw"), "{text}");
}

#[tokio::test]
async fn redis_options_are_refused_by_other_backends() {
    let o = OpenOptions::new().with_redis(RedisOptions::new());
    let e = registry::open_named_with("memory", &Endpoint::None, &needs(Durability::Volatile), &o)
        .await
        .unwrap_err();
    assert_eq!(e, OpenError::RedisOptionsUnsupported { id: "memory" });
}

#[tokio::test]
async fn the_id_of_the_server_that_is_there_opens_and_the_other_is_refused() {
    let Ok(url) = std::env::var("PERSISTANT_TEST_REDIS_URL") else {
        eprintln!("PERSISTANT_TEST_REDIS_URL is unset: not run");
        return;
    };
    let url = Endpoint::Secret(persistant::relational::ConnectionSecret::literal(url));
    let o = OpenOptions::new().with_redis(
        RedisOptions::new()
            .allow_plaintext()
            .namespace("persistant-registry-test:"),
    );
    let needs = needs(Durability::Volatile);
    let mut opened = Vec::new();
    let mut mismatched = Vec::new();
    for id in ["redis", "valkey"] {
        match registry::open_named_with(id, &url, &needs, &o).await {
            Ok(handle) => {
                handle.kv().put("k", b"v".to_vec(), None).await.unwrap();
                assert_eq!(handle.kv().get("k").await.unwrap(), Some(b"v".to_vec()));
                assert_eq!(handle.kv().backend(), id);
                handle.kv().delete("k").await.unwrap();
                opened.push(id);
            }
            Err(OpenError::ServerMismatch { found, .. }) => mismatched.push((id, found)),
            Err(e) => panic!("{id}: {e}"),
        }
    }
    assert_eq!(opened.len(), 1, "{opened:?} {mismatched:?}");
    assert_eq!(mismatched.len(), 1, "{opened:?} {mismatched:?}");
    assert_eq!(mismatched[0].1, opened[0]);
}
