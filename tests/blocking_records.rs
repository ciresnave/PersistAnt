// SPDX-License-Identifier: MIT OR Apache-2.0
//! `blocking::registry::KvHandle::put_record` and `get_record`: the typed record of ROADMAP row 70
//! for synchronous callers, served by the handle's own worker, with no compare-and-swap.
#![cfg(feature = "registry")]

use persistant::blocking::registry::{self, KvHandle};
use persistant::capability::{CapabilityId, choose::Durability, provider::ProviderNeeds};
use persistant::registry::Endpoint;
use persistant::{Error, Record, RecordError};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Agent {
    name: String,
    restarts: u32,
}
impl Record for Agent {
    const KIND: &'static str = "agent";
    const SCHEMA: u32 = 1;
}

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

fn open_memory() -> KvHandle {
    let ids = ["kv.get", "kv.put", "kv.delete", "kv.prefix_list"];
    registry::open_named(
        "memory",
        &Endpoint::None,
        &ProviderNeeds::new(
            ids.iter().map(|s| CapabilityId::new(*s).unwrap()).collect(),
            Durability::Volatile,
        ),
    )
    .expect("memory opens")
}

fn agent() -> Agent {
    Agent {
        name: "a1".into(),
        restarts: 3,
    }
}

#[test]
fn a_record_round_trips_from_plain_code_and_an_absent_key_is_none() {
    let kv = open_memory();
    assert_eq!(kv.get_record::<Agent>("agents/a1").unwrap(), None);
    kv.put_record("agents/a1", None, &agent()).unwrap();
    assert_eq!(kv.get_record::<Agent>("agents/a1").unwrap(), Some(agent()));
    // The bytes are the Store envelope, readable by the raw call too.
    let raw: Value = serde_json::from_slice(&kv.get("agents/a1").unwrap().unwrap()).unwrap();
    assert_eq!(raw["kind"], "agent");
    assert_eq!(raw["schema"], 1);
}

#[test]
fn an_older_schema_is_upgraded_and_a_newer_one_another_kind_or_damage_is_refused() {
    let kv = open_memory();
    kv.put_record("k", None, &agent()).unwrap();
    assert_eq!(
        kv.get_record::<AgentV2>("k").unwrap(),
        Some(AgentV2 {
            name: "a1".into(),
            restart_count: 3
        })
    );
    // Control: the same key read as the other kind is refused, not guessed.
    assert!(matches!(
        kv.get_record::<Other>("k"),
        Err(RecordError::Record(_))
    ));
    kv.put_record(
        "v2",
        None,
        &AgentV2 {
            name: "b".into(),
            restart_count: 1,
        },
    )
    .unwrap();
    assert!(matches!(
        kv.get_record::<Agent>("v2"),
        Err(RecordError::Record(_))
    ));
    kv.put("bad", b"not json".to_vec(), None).unwrap();
    assert!(matches!(
        kv.get_record::<Agent>("bad"),
        Err(RecordError::Record(_))
    ));
}

#[test]
fn many_threads_share_one_handle() {
    let kv = std::sync::Arc::new(open_memory());
    let hs: Vec<_> = (0..8)
        .map(|i| {
            let kv = kv.clone();
            std::thread::spawn(move || {
                let r = Agent {
                    name: format!("a{i}"),
                    restarts: i,
                };
                kv.put_record(&format!("agents/{i}"), None, &r).unwrap();
                assert_eq!(
                    kv.get_record::<Agent>(&format!("agents/{i}")).unwrap(),
                    Some(r)
                );
            })
        })
        .collect();
    for h in hs {
        h.join().unwrap();
    }
}
