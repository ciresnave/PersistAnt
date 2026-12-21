// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tests added for the survivors of the 2026-12 mutation run over `native.rs` (see
//! `docs/MUTATION.md`). Each test names the mutant it kills. Needs `PERSISTANT_TEST_DATABASE_URL`;
//! skipped without it unless `PERSISTANT_REQUIRE_DATABASE=1`.
#![cfg(feature = "postgres")]

use persistant_relational::ConnectionSecret;
use persistant_sqlx::native::{PgSession, SessionSettings};
use persistant_sqlx::{ConnectOptions, TlsPolicy};
use std::time::Duration;

fn url() -> Option<String> {
    let url = std::env::var("PERSISTANT_TEST_DATABASE_URL").ok();
    if url.is_none() {
        assert!(
            std::env::var("PERSISTANT_REQUIRE_DATABASE").as_deref() != Ok("1"),
            "PERSISTANT_REQUIRE_DATABASE=1 but PERSISTANT_TEST_DATABASE_URL is not set"
        );
        eprintln!("skipped: PERSISTANT_TEST_DATABASE_URL is not set");
    }
    url
}

async fn session(url: &str, settings: SessionSettings) -> PgSession {
    PgSession::connect(
        &ConnectionSecret::literal(url.to_string()),
        &ConnectOptions::default().with_tls(TlsPolicy::Disable),
        settings,
    )
    .await
    .unwrap()
}

/// Kills `time_zone_utc -> Default::default()`, `lock_timeout -> Default::default()` and
/// `idle_in_transaction_session_timeout -> Default::default()`: each setter sets its own field.
#[tokio::test]
async fn the_utc_and_two_timeout_setters_reach_the_server() {
    let Some(url) = url() else { return };
    let mut s = session(
        &url,
        SessionSettings::new()
            .time_zone_utc()
            .lock_timeout(Duration::from_millis(2500))
            .idle_in_transaction_session_timeout(Duration::from_millis(61_000)),
    )
    .await;
    assert_eq!(s.show("timezone").await.unwrap(), "UTC");
    assert_eq!(s.show("lock_timeout").await.unwrap(), "2500ms");
    assert_eq!(
        s.show("idle_in_transaction_session_timeout").await.unwrap(),
        "61s"
    );
    // the setters are on the value, not only on the wire
    assert_ne!(
        SessionSettings::new().time_zone_utc(),
        SessionSettings::new()
    );
    assert_ne!(
        SessionSettings::new().lock_timeout(Duration::from_secs(1)),
        SessionSettings::new()
    );
    assert_ne!(
        SessionSettings::new().idle_in_transaction_session_timeout(Duration::from_secs(1)),
        SessionSettings::new()
    );
}

/// Kills `<PgSession as Debug>::fmt -> Ok(Default::default())`: the output names the type and, as
/// the connection string is never part of it, does not carry the URL.
#[tokio::test]
async fn debug_names_the_session_and_not_the_url() {
    let Some(url) = url() else { return };
    let s = session(&url, SessionSettings::new()).await;
    let shown = format!("{s:?}");
    assert!(shown.starts_with("PgSession"), "{shown}");
    assert!(!shown.contains("postgres://"), "{shown}");
}
