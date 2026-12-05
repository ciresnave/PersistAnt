// SPDX-License-Identifier: MIT OR Apache-2.0
//! A lease: one holder at a time, with a fencing token that grows for each later holder.
//!
//! `cargo run --example lease --features registry-sqlite` (a temporary SQLite file). The token
//! protects only a resource that checks it: see `persistant::kv::Lease`.

use persistant::capability::{CapabilityId, choose::Durability, provider::ProviderNeeds};
use persistant::kv::Lease;
use persistant::registry::{self, Endpoint};
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // `memory` and `fs` do not offer these and would be refused by name.
    let ids = ["lock.lease", "lock.fencing"].map(|s| CapabilityId::new(s).expect("well formed"));
    let needs = ProviderNeeds::new(ids.to_vec(), Durability::Process);

    let dir = tempfile::tempdir()?;
    let endpoint = Endpoint::path(dir.path().join("example.db"));
    let handle = registry::open_named("sqlite", &endpoint, &needs).await?;
    let ttl = Duration::from_secs(30);

    let a = Lease::acquire(handle.kv(), "nightly-job", "worker-a", ttl)
        .await?
        .ok_or("nobody else holds it")?;
    let first = a.token();
    assert!(
        Lease::acquire(handle.kv(), "nightly-job", "worker-b", ttl)
            .await?
            .is_none(),
        "held by worker-a"
    );
    // A long job renews before the lease expires; `false` means it was lost: stop working.
    assert!(a.renew(ttl).await?);
    assert!(a.release().await?);

    let b = Lease::acquire(handle.kv(), "nightly-job", "worker-b", ttl)
        .await?
        .ok_or("released above")?;
    assert!(b.token() > first);
    println!("tokens {first} then {}", b.token());
    b.release().await?;
    Ok(())
}
