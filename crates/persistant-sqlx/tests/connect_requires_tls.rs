// SPDX-License-Identifier: MIT OR Apache-2.0
//! A connection string that names no TLS mode gets TLS or no connection, through `connect` and
//! `connect_secret`. The server here is a few bytes of each protocol on a loopback socket that
//! offers no TLS, so the test needs no database and runs everywhere. It records what the client
//! sends after the refusal: nothing, when the mode is not in the string.
//!
//! The control is the same server with the mode written out as `prefer`: the client then does
//! carry on in plain text, so "sent nothing" is not the fake server's doing.

use persistant_relational::{ConnectionSecret, RelError};
use persistant_sqlx::PgBackend;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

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

fn is_tls_refusal(e: &RelError) -> bool {
    e.to_string().contains("server does not support TLS")
}

async fn assert_pg_refuses(query: &str) {
    let (port, mut sent) = plain_pg().await;
    let url = format!("postgres://app:pw@127.0.0.1:{port}/db{query}");
    for secret in [false, true] {
        let r = if secret {
            PgBackend::connect_secret(&ConnectionSecret::literal(&url)).await
        } else {
            PgBackend::connect(&url).await
        };
        let e = r.expect_err("a server without TLS must be refused");
        assert!(is_tls_refusal(&e), "{query:?}: {e}");
        assert_eq!(
            sent.recv().await.unwrap(),
            b"",
            "{query:?}: sent in plain text"
        );
    }
}

#[tokio::test]
async fn postgres_without_a_mode_refuses_a_server_without_tls() {
    // `PGSSLMODE` is the operator naming a mode, so there is nothing to default here.
    if std::env::var_os("PGSSLMODE").is_some() {
        eprintln!("skipped: PGSSLMODE is set in this environment");
        return;
    }
    assert_pg_refuses("").await;
    assert_pg_refuses("?application_name=x").await;
}

#[tokio::test]
async fn postgres_with_the_mode_written_out_is_obeyed() {
    for query in ["?sslmode=prefer", "?ssl-mode=disable", "?ssl%6Dode=prefer"] {
        let (port, mut sent) = plain_pg().await;
        let url = format!("postgres://app:pw@127.0.0.1:{port}/db{query}");
        let attempt = tokio::spawn(async move { PgBackend::connect(&url).await.map(drop) });
        let bytes = sent.recv().await.unwrap();
        assert!(
            bytes.windows(4).any(|w| w == b"user"),
            "{query:?}: the startup message should follow in plain text, got {bytes:?}"
        );
        attempt.abort();
    }
}

#[cfg(feature = "mysql")]
mod mysql {
    use super::*;
    use persistant_sqlx::MysqlBackend;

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
    async fn mysql_without_a_mode_refuses_a_server_without_tls() {
        let (port, mut sent) = plain_mysql().await;
        let url = format!("mysql://app:pw@127.0.0.1:{port}/db");
        for secret in [false, true] {
            let r = if secret {
                MysqlBackend::connect_secret(&ConnectionSecret::literal(&url)).await
            } else {
                MysqlBackend::connect(&url).await
            };
            let e = r.expect_err("a server without TLS must be refused");
            assert!(is_tls_refusal(&e), "{e}");
            assert_eq!(sent.recv().await.unwrap(), b"", "sent in plain text");
        }
    }

    #[tokio::test]
    async fn mysql_with_the_mode_written_out_is_obeyed() {
        for query in ["?ssl-mode=preferred", "?sslmode=disabled"] {
            let (port, mut sent) = plain_mysql().await;
            let url = format!("mysql://app:pw@127.0.0.1:{port}/db{query}");
            let attempt = tokio::spawn(async move { MysqlBackend::connect(&url).await.map(drop) });
            let bytes = sent.recv().await.unwrap();
            assert!(
                bytes.windows(4).any(|w| w == b"app\0"),
                "{query:?}: the login should follow in plain text, got {bytes:?}"
            );
            attempt.abort();
        }
    }
}
