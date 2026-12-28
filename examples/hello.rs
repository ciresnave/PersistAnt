// SPDX-License-Identifier: MIT OR Apache-2.0
use persistant::blocking::registry;
use persistant::capability::{CapabilityId, choose::Durability, provider::ProviderNeeds};
use persistant::registry::Endpoint;
fn main() {
    let ids = ["kv.get", "kv.put"].map(|s| CapabilityId::new(s).unwrap()); // capabilities: operations needed
    let needs = ProviderNeeds::new(ids.to_vec(), Durability::Volatile); // lost at exit is fine
    let kv = registry::open_named("memory", &Endpoint::None, &needs).unwrap(); // None: no path
    kv.put("hello", b"world".to_vec(), None).unwrap(); // None: never expires
    assert_eq!(kv.get("hello").unwrap(), Some(b"world".to_vec()));
}
