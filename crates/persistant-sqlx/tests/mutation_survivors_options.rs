// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tests added for the survivors of the 2026-12 mutation run over `options.rs` (see
//! `docs/MUTATION.md`): the two builder methods must set their field.
#![cfg(any(feature = "postgres", feature = "mysql"))]

use persistant_sqlx::ConnectOptions;
use std::time::Duration;

/// Kills `with_max_connections -> Default::default()` and `with_acquire_timeout -> Default::default()`.
#[test]
fn the_builders_set_their_fields() {
    let d = ConnectOptions::default();
    let o = d
        .clone()
        .with_max_connections(d.max_connections + 3)
        .with_acquire_timeout(d.acquire_timeout + Duration::from_secs(7));
    assert_eq!(o.max_connections, d.max_connections + 3);
    assert_eq!(
        o.acquire_timeout,
        d.acquire_timeout + Duration::from_secs(7)
    );
}
