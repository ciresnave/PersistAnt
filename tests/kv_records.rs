// SPDX-License-Identifier: MIT OR Apache-2.0
//! `persistant::put_record` and `get_record`: typed records with schema versions over any key-value
//! backend (ROADMAP row 70), in the envelope `Store::put_record` writes.
#![cfg(feature = "kv")]

use persistant::kv::{KvBackend, KvOnBlob, MemoryKv};
use persistant::{Config, Error, Need, Needs, Record, RecordError, Store, get_record, put_record};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Agent {
    name: String,
    restarts: u32,
}
impl Record for Agent {
    const KIND: &'static str = "agent";
    const SCHEMA: u32 = 1;
}

/// Version 2 renamed `restarts` to `restart_count`; version 1 data is upgraded on read.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct AgentV2 {
    name: String,
    restart_count: u32,
}
impl Record for AgentV2 {
    const KIND: &'static str = "agent";
    const SCHEMA: u32 = 2;
    fn upgrade(from: u32, mut data: Value) -> Result<Value, Error> {
        match from {
            1 => {
                let n = data["restarts"].take();
                data["restart_count"] = n;
                data.as_object_mut().unwrap().remove("restarts");
                Ok(data)
            }
            _ => Err(Error::SchemaUnsupported {
                kind: Self::KIND,
                found: from,
                expected: Self::SCHEMA,
            }),
        }
    }
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Other {
    n: u32,
}
impl Record for Other {
    const KIND: &'static str = "other";
    const SCHEMA: u32 = 1;
}

fn agent() -> Agent {
    Agent {
        name: "a1".into(),
        restarts: 3,
    }
}

#[tokio::test]
async fn a_record_round_trips_and_an_absent_key_is_none() {
    let kv = MemoryKv::new();
    assert_eq!(get_record::<_, Agent>(&kv, "k").await.unwrap(), None);
    put_record(&kv, "k", None, &agent()).await.unwrap();
    assert_eq!(
        get_record::<_, Agent>(&kv, "k").await.unwrap(),
        Some(agent())
    );
}

/// Both ways with `Store`: the bytes `put_record` stores are the bytes `Store::put_record` stores,
/// so each side reads what the other wrote.
#[tokio::test]
async fn the_envelope_is_the_one_store_writes_and_reads() {
    let needs = Needs::new()
        .with(Need::Read)
        .with(Need::Write)
        .with(Need::AtomicReplace);
    let store = Store::open(Config::Memory, needs).await.unwrap();
    store.put_record("k", &agent()).await.unwrap();
    let from_store = store.read("k").await.unwrap();

    let kv = MemoryKv::new();
    put_record(&kv, "k", None, &agent()).await.unwrap();
    let from_kv = kv.get("k").await.unwrap().unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&from_kv).unwrap(),
        serde_json::from_slice::<Value>(&from_store).unwrap()
    );

    // Store's bytes, put into a key-value backend, read back as a record.
    let other = MemoryKv::new();
    other.put("k", from_store, None).await.unwrap();
    assert_eq!(
        get_record::<_, Agent>(&other, "k").await.unwrap(),
        Some(agent())
    );
    // And the registry's bytes read by Store.
    store.replace("j", from_kv).await.unwrap();
    assert_eq!(store.get_record::<Agent>("j").await.unwrap(), Some(agent()));
}

#[tokio::test]
async fn an_older_schema_is_upgraded_on_read() {
    let kv = MemoryKv::new();
    put_record(&kv, "k", None, &agent()).await.unwrap();
    let v2 = get_record::<_, AgentV2>(&kv, "k").await.unwrap().unwrap();
    assert_eq!(
        v2,
        AgentV2 {
            name: "a1".into(),
            restart_count: 3
        }
    );
}

#[tokio::test]
async fn a_newer_schema_another_kind_and_damage_are_refused_never_guessed() {
    let kv = MemoryKv::new();
    put_record(
        &kv,
        "v2",
        None,
        &AgentV2 {
            name: "x".into(),
            restart_count: 1,
        },
    )
    .await
    .unwrap();
    let r = get_record::<_, Agent>(&kv, "v2").await;
    assert!(
        matches!(
            r,
            Err(RecordError::Record(Error::SchemaUnsupported {
                found: 2,
                expected: 1,
                ..
            }))
        ),
        "{r:?}"
    );

    put_record(&kv, "o", None, &Other { n: 1 }).await.unwrap();
    let r = get_record::<_, Agent>(&kv, "o").await;
    assert!(
        matches!(r, Err(RecordError::Record(Error::KindMismatch { .. }))),
        "{r:?}"
    );

    kv.put("bad", b"not json".to_vec(), None).await.unwrap();
    let r = get_record::<_, Agent>(&kv, "bad").await;
    assert!(
        matches!(r, Err(RecordError::Record(Error::Corrupt(_)))),
        "{r:?}"
    );

    kv.put(
        "noschema",
        json!({"kind": "agent", "data": {}})
            .to_string()
            .into_bytes(),
        None,
    )
    .await
    .unwrap();
    let r = get_record::<_, Agent>(&kv, "noschema").await;
    assert!(
        matches!(r, Err(RecordError::Record(Error::Corrupt(_)))),
        "{r:?}"
    );
}

#[tokio::test]
async fn a_ttl_expires_the_record_and_none_keeps_it() {
    let kv = MemoryKv::new();
    put_record(&kv, "short", Some(Duration::from_millis(30)), &agent())
        .await
        .unwrap();
    put_record(&kv, "long", None, &agent()).await.unwrap();
    assert!(
        get_record::<_, Agent>(&kv, "short")
            .await
            .unwrap()
            .is_some()
    );
    std::thread::sleep(Duration::from_millis(120));
    assert_eq!(get_record::<_, Agent>(&kv, "short").await.unwrap(), None);
    assert!(
        get_record::<_, Agent>(&kv, "long").await.unwrap().is_some(),
        "control"
    );
}

/// The case `update_record` refuses: a backend with no compare-and-swap (a blob store, as on `fs`).
#[tokio::test]
async fn it_works_on_a_backend_without_compare_and_swap() {
    let kv = KvOnBlob::new(persistant::blob::MemoryBlob::new());
    put_record(&kv, "k", None, &agent()).await.unwrap();
    assert_eq!(
        get_record::<_, Agent>(&kv, "k").await.unwrap(),
        Some(agent())
    );
}
