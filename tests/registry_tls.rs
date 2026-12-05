// SPDX-License-Identifier: MIT OR Apache-2.0
//! `OpenOptions::with_tls` reaches every connection `open_named_with` makes and overrides the URL.
//! The servers are a few bytes of each protocol on a loopback socket that offers no TLS (as in
//! `crates/persistant-sqlx/tests/connect_requires_tls.rs`), so no database is needed.
//!
//! Each URL asks for plain text. The control opens it with no policy, and the login does arrive in
//! plain text; with `VerifyFull` the open is refused and nothing is sent.
#![cfg(any(feature = "registry-postgres", feature = "registry-mysql"))]

use persistant::capability::CapabilityId;
use persistant::capability::choose::Durability;
use persistant::capability::provider::ProviderNeeds;
use persistant::registry::{self, Endpoint, OpenError, OpenOptions};
use persistant::relational::ConnectionSecret;
use persistant::sqlx_driver::TlsPolicy;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

fn needs() -> ProviderNeeds {
    let id = |s| CapabilityId::new(s).unwrap();
    ProviderNeeds::new(vec![id("kv.get"), id("kv.put")], Durability::Volatile)
}

fn endpoint(url: &str) -> Endpoint {
    Endpoint::Secret(ConnectionSecret::literal(url))
}

/// `url` asks for plain text and `login` is what then shows on the wire.
async fn assert_policy_overrides(
    id: &'static str,
    url: String,
    login: &[u8],
    sent: &mut mpsc::UnboundedReceiver<Vec<u8>>,
) {
    let strict = OpenOptions::new().with_tls(TlsPolicy::VerifyFull { root_cert: None });
    let e = registry::open_named_with(id, &endpoint(&url), &needs(), &strict)
        .await
        .map(drop)
        .expect_err("a server without TLS must be refused");
    assert!(
        e.to_string().contains("server does not support TLS"),
        "{id}: {e}"
    );
    assert_eq!(sent.recv().await.unwrap(), b"", "{id}: sent in plain text");

    // The control: the same URL with no policy.
    let attempt = tokio::spawn(async move {
        registry::open_named(id, &endpoint(&url), &needs())
            .await
            .map(drop)
    });
    let bytes = sent.recv().await.unwrap();
    assert!(
        bytes.windows(login.len()).any(|w| w == login),
        "{id}: the control should log in in plain text, got {bytes:?}"
    );
    attempt.abort();
}

#[tokio::test]
async fn a_backend_with_no_network_connection_refuses_a_tls_policy() {
    let strict = OpenOptions::new().with_tls(TlsPolicy::Require);
    let e = registry::open_named_with("memory", &Endpoint::None, &needs(), &strict)
        .await
        .map(drop)
        .expect_err("memory takes no TLS policy");
    assert!(
        matches!(e, OpenError::TlsUnsupported { id: "memory" }),
        "{e:?}"
    );
}

#[cfg(feature = "registry-postgres")]
mod postgres {
    use super::*;

    /// A PostgreSQL server that answers `N` to the TLS request. Yields, per connection, the bytes the
    /// client sent after that answer (or its first bytes, if it never asked).
    async fn plain_pg() -> (u16, mpsc::UnboundedReceiver<Vec<u8>>) {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = l.accept().await {
                let mut first = [0u8; 8];
                if s.read_exact(&mut first).await.is_err() {
                    continue;
                }
                // SSLRequest: length 8, code 80877103.
                let mut after = Vec::new();
                if first == [0, 0, 0, 8, 4, 210, 22, 47] {
                    s.write_all(b"N").await.unwrap();
                } else {
                    after.extend_from_slice(&first);
                }
                let mut buf = [0u8; 1024];
                let n = s.read(&mut buf).await.unwrap_or(0);
                after.extend_from_slice(&buf[..n]);
                tx.send(after).unwrap();
            }
        });
        (port, rx)
    }

    #[tokio::test]
    async fn the_policy_overrides_the_url() {
        let (port, mut sent) = plain_pg().await;
        let url = format!("postgres://app:pw@127.0.0.1:{port}/db?sslmode=disable");
        assert_policy_overrides("postgres", url, b"user", &mut sent).await;
    }
}

#[cfg(feature = "registry-mysql")]
mod mysql {
    use super::*;

    /// A MySQL server whose greeting does not offer TLS. Yields the bytes the client answered.
    async fn plain_mysql() -> (u16, mpsc::UnboundedReceiver<Vec<u8>>) {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = l.accept().await {
                let mut p = vec![10]; // protocol version
                p.extend_from_slice(b"8.4.0\0");
                p.extend_from_slice(&1u32.to_le_bytes()); // connection id
                p.extend_from_slice(b"abcdefgh\0");
                // PROTOCOL_41 | SECURE_CONNECTION | PLUGIN_AUTH, and no CLIENT_SSL (0x800).
                let caps: u32 = 0x200 | 0x8000 | 0x0008_0000;
                p.extend_from_slice(&(caps as u16).to_le_bytes());
                p.push(255); // charset
                p.extend_from_slice(&2u16.to_le_bytes()); // status
                p.extend_from_slice(&((caps >> 16) as u16).to_le_bytes());
                p.push(21); // auth data length
                p.extend_from_slice(&[0; 10]);
                p.extend_from_slice(b"ijklmnopqrst\0");
                p.extend_from_slice(b"mysql_native_password\0");
                let mut packet = (p.len() as u32).to_le_bytes()[..3].to_vec();
                packet.push(0);
                packet.extend_from_slice(&p);
                s.write_all(&packet).await.unwrap();
                let mut buf = [0u8; 1024];
                let n = s.read(&mut buf).await.unwrap_or(0);
                tx.send(buf[..n].to_vec()).unwrap();
            }
        });
        (port, rx)
    }

    #[tokio::test]
    async fn the_policy_overrides_the_url() {
        for id in ["mysql", "mariadb"] {
            let (port, mut sent) = plain_mysql().await;
            let url = format!("mysql://app:pw@127.0.0.1:{port}/db?ssl-mode=disabled");
            assert_policy_overrides(id, url, b"app\0", &mut sent).await;
        }
    }
}
