// SPDX-License-Identifier: MIT OR Apache-2.0
#[cfg(feature = "postgres")]
use crate::{PgBackend, classify};
#[cfg(feature = "postgres")]
use persistant_relational::{ConnectionSecret, RelError};
#[cfg(feature = "postgres")]
use sqlx::postgres::{PgConnectOptions, PgPoolOptions, PgSslMode};
use std::path::PathBuf;
#[cfg(feature = "postgres")]
use std::str::FromStr;
use std::time::Duration;

/// How a connection is secured. A typed setting, not a `sslmode=` string someone has to remember.
///
/// The policy given to [`PgBackend::connect_with`] (or `MysqlBackend::connect_with`) **overrides** whatever `sslmode` the connection
/// string carries, so a URL cannot weaken it. The default is [`TlsPolicy::Require`]: encryption is
/// on unless a program says otherwise in code.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum TlsPolicy {
    /// No TLS. For a loopback or socket connection in a test; never over a network.
    Disable,
    /// TLS if the server offers it, plain otherwise (sqlx's default). **A downgrade is silent**:
    /// an attacker who strips the offer gets a plain connection.
    Prefer,
    /// TLS, or fail. The certificate is **not** checked, so this stops eavesdropping but not an
    /// impostor server.
    #[default]
    Require,
    /// TLS, and the server's certificate must chain to a trusted root (`root_cert`, or the
    /// built-in web roots if `None`). The host name is not checked.
    VerifyCa {
        /// A PEM file of the root(s) to trust, instead of the built-in roots.
        root_cert: Option<PathBuf>,
    },
    /// As `VerifyCa`, and the certificate must also name the host connected to.
    VerifyFull {
        /// A PEM file of the root(s) to trust, instead of the built-in roots.
        root_cert: Option<PathBuf>,
    },
}

/// Whether the connection string itself says which TLS mode it wants (`sslmode` or `ssl-mode`, the
/// two spellings sqlx reads, percent-encoded or not).
#[cfg(any(feature = "postgres", feature = "mysql"))]
pub(crate) fn names_tls_mode(url: &str) -> bool {
    let url = url.split('#').next().unwrap_or_default();
    let Some((_, query)) = url.split_once('?') else {
        return false;
    };
    query.split('&').any(|pair| {
        let key = pair.split('=').next().unwrap_or_default();
        matches!(decode(key).as_slice(), b"sslmode" | b"ssl-mode")
    })
}

/// Percent-decoding, as the URL query is read: a `%` not followed by two hex digits stays.
#[cfg(any(feature = "postgres", feature = "mysql"))]
fn decode(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let hex = |i: usize| b.get(i).and_then(|&c| (c as char).to_digit(16));
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, _, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// Settings for [`PgBackend::connect_with`] (and `MysqlBackend::connect_with`, feature `mysql`).
///
/// `#[non_exhaustive]`: build one from [`ConnectOptions::default`] and set what differs, with the
/// `with_*` methods or by assigning a field, so a later setting is not a breaking change. A struct
/// literal from another crate does not compile:
///
/// ```compile_fail
/// use persistant_sqlx::{ConnectOptions, TlsPolicy};
/// let _ = ConnectOptions {
///     tls: TlsPolicy::Require,
///     max_connections: 4,
///     acquire_timeout: std::time::Duration::from_secs(5),
///     application_name: None,
/// };
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ConnectOptions {
    /// How the connection is secured. Overrides the URL's `sslmode`.
    pub tls: TlsPolicy,
    /// Most connections the pool opens.
    pub max_connections: u32,
    /// How long a caller waits for a connection before [`RelError::Unavailable`]. Bounded by
    /// default (10 s; sqlx's own default is 30 s) so a saturated pool is an error, not a hang.
    /// Configurable: set it here or with [`ConnectOptions::with_acquire_timeout`].
    pub acquire_timeout: Duration,
    /// The name the server shows for this connection (`pg_stat_activity.application_name`, the
    /// `%a` of a log line), so an operator can tell which program holds a connection. `Some` **overrides**
    /// the URL's own `application_name`; `None` leaves the URL's alone. PostgreSQL only: MySQL has no
    /// such setting, and `MysqlBackend::connect_with` ignores it.
    pub application_name: Option<String>,
}

impl Default for ConnectOptions {
    fn default() -> Self {
        ConnectOptions {
            tls: TlsPolicy::default(),
            max_connections: 16,
            acquire_timeout: Duration::from_secs(10),
            application_name: None,
        }
    }
}

impl ConnectOptions {
    /// Set how the connection is secured ([`ConnectOptions::tls`]).
    #[must_use]
    pub fn with_tls(mut self, tls: TlsPolicy) -> Self {
        self.tls = tls;
        self
    }

    /// Set the most connections the pool opens ([`ConnectOptions::max_connections`]).
    #[must_use]
    pub fn with_max_connections(mut self, max_connections: u32) -> Self {
        self.max_connections = max_connections;
        self
    }

    /// Set how long a caller waits for a connection ([`ConnectOptions::acquire_timeout`]; the default is
    /// 10 s, sqlx's own is 30 s).
    #[must_use]
    pub fn with_acquire_timeout(mut self, acquire_timeout: Duration) -> Self {
        self.acquire_timeout = acquire_timeout;
        self
    }

    /// Set the name the server shows for this connection ([`ConnectOptions::application_name`]).
    #[must_use]
    pub fn with_application_name(mut self, name: impl Into<String>) -> Self {
        self.application_name = Some(name.into());
        self
    }
}

/// The sqlx connect options for `secret` under `options`' TLS policy and application name: shared by
/// the pool ([`PgBackend::connect_with`]) and the single connection (`native::PgSession`).
#[cfg(feature = "postgres")]
pub(crate) fn pg_connect_options(
    secret: &ConnectionSecret,
    options: &ConnectOptions,
) -> Result<PgConnectOptions, RelError> {
    {
        let url = secret.resolve()?;
        let mut o = PgConnectOptions::from_str(url.expose())
            .map_err(|_| RelError::Backend("connection string is not valid".to_string()))?;
        o = match &options.tls {
            TlsPolicy::Disable => o.ssl_mode(PgSslMode::Disable),
            TlsPolicy::Prefer => o.ssl_mode(PgSslMode::Prefer),
            TlsPolicy::Require => o.ssl_mode(PgSslMode::Require),
            TlsPolicy::VerifyCa { root_cert } => {
                let o = o.ssl_mode(PgSslMode::VerifyCa);
                match root_cert {
                    Some(p) => o.ssl_root_cert(p),
                    None => o,
                }
            }
            TlsPolicy::VerifyFull { root_cert } => {
                let o = o.ssl_mode(PgSslMode::VerifyFull);
                match root_cert {
                    Some(p) => o.ssl_root_cert(p),
                    None => o,
                }
            }
        };
        if let Some(name) = &options.application_name {
            o = o.application_name(name);
        }
        Ok(o)
    }
}

#[cfg(feature = "postgres")]
impl PgBackend {
    /// Connect with an explicit TLS policy and pool bounds, to a connection string held as a
    /// [`ConnectionSecret`] (resolved here, never printed).
    pub async fn connect_with(
        secret: &ConnectionSecret,
        options: &ConnectOptions,
    ) -> Result<Self, RelError> {
        let o = pg_connect_options(secret, options)?;
        let pool = PgPoolOptions::new()
            .max_connections(options.max_connections)
            .acquire_timeout(options.acquire_timeout)
            .connect_with(o)
            .await
            .map_err(classify)?;
        Self::from_pool(pool).await
    }

    /// Whether the connection this backend uses is encrypted, as the **server** reports it
    /// (`pg_stat_ssl`), not as the client was asked.
    pub async fn connection_is_encrypted(&self) -> Result<bool, RelError> {
        sqlx::query_scalar("SELECT ssl FROM pg_stat_ssl WHERE pid = pg_backend_pid()")
            .fetch_one(&self.pool)
            .await
            .map_err(classify)
    }
}

#[cfg(test)]
mod tests {
    use super::names_tls_mode;
    use std::str::FromStr;

    /// Differential probe: `names_tls_mode` must say "a mode is named" exactly for the keys the
    /// driver itself reads as a mode. Too wide (a key the driver ignores) and the default `Require`
    /// is skipped, leaving sqlx's silent `Prefer`; too narrow only tightens, so the two lists are
    /// compared both ways. Control: adding the key `ssl_mode`, which sqlx's PostgreSQL parser
    /// ignores, to `names_tls_mode` fails this test.
    #[test]
    fn the_keys_that_name_a_mode_are_the_keys_the_driver_reads() {
        use sqlx::postgres::{PgConnectOptions, PgSslMode};
        let default = PgConnectOptions::from_str("postgres://h/db").unwrap();
        assert!(
            matches!(default.get_ssl_mode(), PgSslMode::Prefer),
            "the control: sqlx's default"
        );
        for key in [
            "sslmode",
            "ssl-mode",
            "ssl%6dode",
            "ssl%2Dmode",
            "ssl_mode",
            "SSLMODE",
            "sslMode",
            "ssl-Mode",
            "sslmod",
            "ssl mode",
            "ssl+mode",
        ] {
            let url = format!("postgres://h/db?{key}=disable");
            let driver = PgConnectOptions::from_str(&url)
                .map(|o| matches!(o.get_ssl_mode(), PgSslMode::Disable))
                .unwrap_or(false);
            assert_eq!(names_tls_mode(&url), driver, "postgres key {key}");
        }
    }

    #[cfg(feature = "mysql")]
    #[test]
    fn the_keys_that_name_a_mode_are_the_keys_the_mysql_driver_reads() {
        use sqlx::mysql::{MySqlConnectOptions, MySqlSslMode};
        let default = MySqlConnectOptions::from_str("mysql://h/db").unwrap();
        assert!(
            matches!(default.get_ssl_mode(), MySqlSslMode::Preferred),
            "the control: sqlx's default"
        );
        for key in [
            "sslmode",
            "ssl-mode",
            "ssl%6dode",
            "ssl_mode",
            "SSL-MODE",
            "sslMode",
            "ssl mode",
        ] {
            let url = format!("mysql://h/db?{key}=disabled");
            let driver = MySqlConnectOptions::from_str(&url)
                .map(|o| matches!(o.get_ssl_mode(), MySqlSslMode::Disabled))
                .unwrap_or(false);
            assert_eq!(names_tls_mode(&url), driver, "mysql key {key}");
        }
    }

    #[test]
    fn only_a_query_key_names_a_mode() {
        for url in [
            "postgres://h/db?sslmode=disable",
            "mysql://h/db?charset=x&ssl-mode=DISABLED",
            "postgres://h/db?ssl%6dode=prefer",
        ] {
            assert!(names_tls_mode(url), "{url}");
        }
        for url in [
            "postgres://h/db",
            "postgres://u:sslmode@h/sslmode",
            "postgres://h/db?application_name=sslmode",
            "postgres://h/db?SSLMODE=disable",
            "postgres://h/db#?sslmode=disable",
            "postgres://h/db?sslmode%",
        ] {
            assert!(!names_tls_mode(url), "{url}");
        }
    }
}
