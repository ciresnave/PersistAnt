// SPDX-License-Identifier: MIT OR Apache-2.0
//! The schema file and old data that Rust and `crates/persistant-node/test/record.test.mjs` share.

use persistant::{Config, Need, Needs, Record, Result, Store, record_schema};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
struct Agent {
    name: String,
    fence: u64,
    balance: i64,
    last_seen: Option<u64>,
    history: Vec<u64>,
    peers: Vec<Peer>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
struct Peer {
    id: u64,
    weight: u32,
}

impl Record for Agent {
    const KIND: &'static str = "agent";
    const SCHEMA: u32 = 2;

    fn upgrade(_from: u32, mut data: Value) -> Result<Value> {
        let token = data["token"].take();
        let fields = data.as_object_mut().expect("an object");
        fields.remove("token");
        fields.insert("fence".into(), token);
        fields.insert("balance".into(), json!(0));
        Ok(data)
    }
}

#[test]
fn the_checked_in_schema_is_current() {
    let checked_in: Value =
        serde_json::from_str(include_str!("fixtures/records/agent.schema.json")).unwrap();
    let generated = record_schema::<Agent>();
    assert_eq!(
        checked_in,
        generated,
        "replace agent.schema.json with:\n{}",
        serde_json::to_string_pretty(&generated).unwrap()
    );
}

#[tokio::test]
async fn old_and_current_data_read_the_same() {
    let needs = Needs::new()
        .with(Need::Read)
        .with(Need::Write)
        .with(Need::AtomicReplace);
    let store = Store::open(Config::Memory, needs).await.unwrap();
    let mut read = Vec::new();
    for bytes in [
        include_bytes!("fixtures/records/agent.v1.json").as_slice(),
        include_bytes!("fixtures/records/agent.v2.json"),
    ] {
        store.replace("a", bytes.to_vec()).await.unwrap();
        read.push(store.get_record::<Agent>("a").await.unwrap().unwrap());
    }
    assert_eq!(read[0], read[1]);
    assert_eq!(read[1].fence, (1 << 53) + 1);
    assert_eq!(read[1].history, [7, u64::MAX]);
}
