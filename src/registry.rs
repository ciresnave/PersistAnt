// SPDX-License-Identifier: MIT OR Apache-2.0
//! **The registry: needs in, sorted backends out, the choice stored in config, backend-agnostic calls.**
//!
//! A program's setup UI lists the capabilities it needs and the ones that matter most; [`providers`]
//! returns every backend compiled into this build that has all the needed ones, best first, each with
//! the reasons it ranks where it does ([`Listing::why`]). The operator picks one; the program stores
//! its [`Listing::id`] (and the endpoint) in **its own** configuration; at run time [`open_named`]
//! turns that id back into a [`Handle`], after checking the gate again.
//!
//! ```no_run
//! # async fn demo() -> Result<(), Box<dyn std::error::Error>> {
//! use persistant::kv::KvBackend;
//! use persistant::registry::{self, Endpoint};
//! use persistant::capability::{CapabilityId, choose::Durability, provider::ProviderNeeds};
//! let id = |s| CapabilityId::new(s).unwrap();
//! let needs = ProviderNeeds::new(vec![id("kv.get"), id("kv.put")], Durability::Process)
//!     .prefer(vec![id("kv.ttl")]);
//! let list = registry::providers(&needs)?;                    // 1. sorted list for the setup UI
//! let picked = &list[0];                                      // 2. the operator picks one ...
//! // 3. ... and the program stores (picked.id, endpoint) in its own config.
//! let handle = registry::open_named(picked.id, &Endpoint::path("/var/lib/app/kv"), &needs).await?; // 4.
//! handle.kv().put("k", b"v".to_vec(), None).await?;           // 5. backend-agnostic calls only
//! # Ok(()) }
//! ```
//!
//! # Stable ids
//! A [`Listing::id`] is a plain string a program stores in its configuration. **Ids are append-only
//! and never change meaning**: a changed meaning is a new id (the list is pinned by a test). The
//! version of the driver or server is not part of the id; the gate checks it ([`open_named`]
//! re-reads the recorded matrix for the backend it actually opened and refuses if it is not on
//! it). The ids today: `memory`, `fs`, `fs-durable` (Unix and Windows), `sqlite`, `sqlite-full`, `sqlite-secure`, `postgres`, `mysql`,
//! `mariadb`, `redis`, `valkey`, `tokio-postgres`.
//!
//! # What a build can offer, and when a rebuild is needed
//! The table is **compiled in** from the enabled features (`registry` gives `memory` and `fs`;
//! `registry-sqlite` adds `sqlite` and `sqlite-full`; `registry-postgres` adds `postgres`; `registry-mysql` adds `mysql`
//! and `mariadb`; `registry-redis` adds `redis` and `valkey`; `registry-tokio-postgres` adds `tokio-postgres`; `all-backends` is every one). A new backend
//! module reaches a program when it upgrades `persistant` and **rebuilds**; there are no dynamic
//! plugins. A program that pins an old `persistant` never sees it. Which backends a binary can offer
//! is a fact of that binary, not a runtime accident.
//!
//! # What the handle serves
//! This release's [`Handle`] serves the key-value kind (always), the blob kind ([`Handle::blob`],
//! present when the needs name a `blob.*` id) and the relational kind ([`Handle::rel`], present when
//! they name a `rel.*` id). A provider is **listed** on `kv.*`,
//! `blob.*` and `rel.*` capabilities alike: it has one matrix surface per kind it serves (`fs` the
//! blob store under its key-value store, `sqlite` the relational database), the gate needs every id
//! on one of them, and the durability shown is the weakest of the kinds the need names. `lock.lease` and `lock.fencing` are
//! gated like `kv.*` ids (the handle serves them through [`Handle::kv`]; see `persistant::kv::Lease`); `lock.process` is
//! not offered.

use std::fmt;
use std::future::Future;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::OnceLock;
use std::time::Duration;

use persistant_blob::{BlobBackend, BlobError, BlobSink, Entry, KeyLayout, Page};
use persistant_core::choose::{Declared, Durability, Need};
use persistant_core::provider::{
    self, EndpointSpec, Provider, ProviderNeeds, Sorted, Surface, Unmet,
};
use persistant_core::{CapabilityId, Config, Matrix};
use persistant_kv::{
    BatchOp, BoundedProbe, KeyPage, KvBackend, KvError, KvOnBlob, KvTransaction, KvTxError,
    ValuePage,
};
use persistant_opendal::OpendalBlob;
#[cfg(feature = "registry-redis")]
use persistant_redis::{RedisKv, RedisOptions};

#[cfg(any(
    feature = "registry-sqlite",
    feature = "registry-postgres",
    feature = "registry-mysql",
    feature = "registry-tokio-postgres"
))]
use persistant_kv::KvOnRelational;
#[cfg(any(
    feature = "registry-sqlite",
    feature = "registry-postgres",
    feature = "registry-mysql",
    feature = "registry-tokio-postgres"
))]
use persistant_relational::{Bounded, BoundedTx};
use persistant_relational::{
    ConnectionSecret, Dialect, Isolation, RelError, RelationalBackend, RelationalTx, Row, Value,
};
#[cfg(any(feature = "registry-postgres", feature = "registry-mysql"))]
use persistant_sqlx::{ConnectOptions, TlsPolicy};
#[cfg(feature = "registry-mysql")]
use persistant_sqlx::{MysqlBackend, MysqlTx};
#[cfg(feature = "registry-postgres")]
use persistant_sqlx::{PgBackend, PgTx};
#[cfg(feature = "registry-sqlite")]
use persistant_sqlx::{SqliteBackend, SqliteTx};
#[cfg(feature = "registry-tokio-postgres")]
use persistant_tokio_postgres::{ConnectOptions as TokioPgOptions, TokioPgBackend, TokioPgTx};

/// Where a provider is opened: what [`EndpointSpec`] asks for.
///
/// `Debug` never shows a credential: [`Endpoint::Url`] prints with its userinfo, its query values
/// and its fragment replaced by `<redacted>`.
///
/// [`Endpoint::Url`] is deprecated (0.17.0): a program that builds with `-D warnings` sees it as an
/// error. Use [`Endpoint::url_env`] or [`Endpoint::Secret`]:
///
/// ```compile_fail
/// #![deny(deprecated)]
/// use persistant::registry::Endpoint;
/// let _ = Endpoint::Url("postgres://host/db".into());
/// ```
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Endpoint {
    /// Nothing (`memory`).
    None,
    /// A directory or file on the local filesystem.
    Path(PathBuf),
    /// A connection URL held as plain text. Prefer [`Endpoint::Secret`]: a URL usually carries a
    /// password. `Debug` redacts the userinfo, the query values and the fragment, but the text is
    /// still in memory, in `Clone`s and in anything that reads the field.
    ///
    /// **Deprecated (0.17.0).** Replace `Endpoint::Url(url)` with
    /// `Endpoint::Secret(ConnectionSecret::literal(url))`, or with `Endpoint::url_env("NAME")` to read
    /// the URL from the environment when the backend is opened. Matching on it keeps working.
    #[deprecated(
        since = "0.17.0",
        note = "use `Endpoint::Secret(ConnectionSecret::literal(url))` or `Endpoint::url_env(name)`: a URL usually carries a password"
    )]
    Url(String),
    /// A connection URL held as a secret: read from the environment, a file or a literal only when
    /// the backend is opened, and never printed.
    Secret(ConnectionSecret),
}

/// A connection URL with everything that can be a credential replaced by `<redacted>`: the
/// userinfo (everything before the last `@` ahead of the query, so a password holding `@` or `/`
/// is covered), the value of every query parameter (the name stays) and the fragment. The scheme,
/// host, port and path stay: they say where, not who. Text that is not `scheme://...` is
/// hidden whole, because it may be a keyword/value connection string with the password in it.
fn redact_url(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return "<redacted>".to_string();
    };
    // `user:password` with no `@` anywhere (a URL cut short, or one with no host): the "port" is not
    // a number, so what follows the `:` may be a password. Nothing after the scheme is shown.
    let head = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    let port_like = head.starts_with('[')
        || head
            .rsplit_once(':')
            .is_none_or(|(_, p)| p.bytes().all(|b| b.is_ascii_digit()));
    if !rest.contains('@') && !port_like {
        return format!("{scheme}://<redacted>");
    }
    // A raw `?` or `#` in a password ends the authority early, and the split below would then print
    // the user and the start of the password. When the text before the first `?` or `#` has no `@`
    // and no `/` (no path has begun) and an `@` follows, that character is inside the userinfo.
    let early_end = rest
        .find(['?', '#'])
        .filter(|&i| !rest[..i].contains(['@', '/']) && rest.rfind('@').is_some_and(|at| at > i));
    let (hidden_userinfo, rest) = match (early_end, rest.rfind('@')) {
        (Some(_), Some(at)) => (true, &rest[at + 1..]),
        _ => (false, rest),
    };
    let (rest, fragment) = match rest.split_once('#') {
        Some((r, _)) => (r, true),
        None => (rest, false),
    };
    let (location, query) = match rest.split_once('?') {
        Some((l, q)) => (l, Some(q)),
        None => (rest, None),
    };
    let location = match location.rsplit_once('@') {
        Some((_, after)) => format!("<redacted>@{after}"),
        None if hidden_userinfo => format!("<redacted>@{location}"),
        None => location.to_string(),
    };
    let mut out = format!("{scheme}://{location}");
    if let Some(q) = query {
        let pairs: Vec<String> = q
            .split('&')
            .map(|pair| match pair.split_once('=') {
                Some((name, _)) => format!("{name}=<redacted>"),
                None => "<redacted>".to_string(),
            })
            .collect();
        out.push('?');
        out.push_str(&pairs.join("&"));
    }
    if fragment {
        out.push_str("#<redacted>");
    }
    out
}

#[allow(
    deprecated,
    reason = "`Endpoint::Url` is deprecated (0.17.0); the registry still accepts it until it is removed"
)]
impl fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Endpoint::None => f.write_str("None"),
            Endpoint::Path(p) => f.debug_tuple("Path").field(p).finish(),
            Endpoint::Url(u) => f
                .debug_tuple("Url")
                .field(&format_args!("{}", redact_url(u)))
                .finish(),
            Endpoint::Secret(sec) => f.debug_tuple("Secret").field(sec).finish(),
        }
    }
}

#[allow(
    deprecated,
    reason = "`Endpoint::Url` is deprecated (0.17.0); the registry still accepts it until it is removed"
)]
impl Endpoint {
    /// A filesystem endpoint.
    pub fn path(p: impl AsRef<Path>) -> Self {
        Endpoint::Path(p.as_ref().to_path_buf())
    }

    /// A connection URL read from the environment variable `name` when the backend is opened.
    pub fn url_env(name: impl Into<String>) -> Self {
        Endpoint::Secret(ConnectionSecret::Env(name.into()))
    }

    fn kind(&self) -> &'static str {
        match self {
            Endpoint::None => "none",
            Endpoint::Path(_) => "path",
            Endpoint::Url(_) | Endpoint::Secret(_) => "url",
        }
    }

    /// The URL text of a URL-kind endpoint, resolved now. A failure to resolve never carries the URL.
    fn url(&self) -> Result<Option<String>, OpenError> {
        match self {
            Endpoint::Url(u) => Ok(Some(u.clone())),
            Endpoint::Secret(sec) => sec
                .resolve()
                .map(|r| Some(r.expose().to_string()))
                .map_err(|e| OpenError::Open(format!("could not read the connection URL: {e}"))),
            _ => Ok(None),
        }
    }

    /// Whether this endpoint is the kind `spec` asks for: `None` for `EndpointSpec::None`, a path
    /// for `Path`, and for `Url` a URL (literal, or read now from its environment variable, file or
    /// literal) whose scheme is one the spec lists. A consumer that walks [`providers`] can pass
    /// each [`Listing::endpoint`] to pick the backends it can open with the endpoint it has.
    ///
    /// For a `Secret` this resolves the URL now, so a failure to read it is an `Err` (which never
    /// carries the URL); the text is not kept or printed. A URL with no scheme does not fit.
    pub fn fits(&self, spec: &EndpointSpec) -> Result<bool, OpenError> {
        Ok(match (self, spec) {
            (Endpoint::None, EndpointSpec::None) => true,
            (Endpoint::Path(_), EndpointSpec::Path) => true,
            (Endpoint::Url(_) | Endpoint::Secret(_), EndpointSpec::Url { schemes }) => self
                .url()?
                .and_then(|u| u.split_once(':').map(|(s, _)| s.to_string()))
                .is_some_and(|s| schemes.contains(&s)),
            _ => false,
        })
    }
}

/// Why [`open_named`] did not open.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum OpenError {
    /// No such id in this build. `known` is every id this build offers.
    UnknownBackend {
        /// The id asked for.
        id: String,
        /// The ids this build can open.
        known: Vec<&'static str>,
    },
    /// The endpoint is not the kind the provider opens from. Nothing was touched.
    WrongEndpoint {
        /// The provider.
        id: &'static str,
        /// What it needs.
        wanted: EndpointSpec,
        /// What was passed (`none`, `path`, `url`).
        got: &'static str,
    },
    /// The gate refused: the unmet capabilities, per backend (here, the one asked for).
    Unmet(Unmet),
    /// The needs include `kv.bounded_call` but no `call_bound` was given. Nothing was touched.
    BoundRequired {
        /// The id asked for.
        id: &'static str,
    },
    /// `OpenOptions::tls` was given for a backend that opens no network connection (anything but
    /// `postgres`, `mysql` and `mariadb`). Nothing was touched.
    TlsUnsupported {
        /// The id asked for.
        id: &'static str,
    },
    /// [`OpenOptions::redis`] was given for a provider other than `redis` and `valkey`. Nothing was
    /// touched.
    #[cfg(feature = "registry-redis")]
    RedisOptionsUnsupported {
        /// The id asked for.
        id: &'static str,
    },
    /// [`OpenOptions::tokio_postgres`] was given for a provider other than `tokio-postgres`.
    /// Nothing was touched.
    #[cfg(feature = "registry-tokio-postgres")]
    TokioPostgresOptionsUnsupported {
        /// The id asked for.
        id: &'static str,
    },
    /// A `call_bound` was given for a backend that cannot be bounded (`memory`, `fs`, `redis`,
    /// `valkey`).
    BoundUnsupported {
        /// The id asked for.
        id: &'static str,
    },
    /// [`OpenOptions::owner_only`] was asked of a provider other than `fs`. Nothing was touched.
    OwnerOnlyUnsupported {
        /// The id asked for.
        id: &'static str,
    },
    /// [`OpenOptions::executable`] was asked of a provider other than `fs`. Nothing was touched.
    ExecutableUnsupported {
        /// The id asked for.
        id: &'static str,
    },
    /// [`OpenOptions::live_check`] was asked for a provider with no relational layer to run it on
    /// (`memory`, `fs`). Nothing was touched.
    LiveCheckUnsupported {
        /// The id asked for.
        id: &'static str,
    },
    /// The live check ([`OpenOptions::live_check`]) failed: the server accepted the connection, but
    /// this role could not create a temporary table, write and read it inside a transaction, or
    /// roll back. Nothing was left behind.
    LiveCheck {
        /// The id asked for.
        id: &'static str,
        /// Which step failed, with the server's words.
        reason: String,
    },
    /// The server answered as a different backend than the id asked for (a MariaDB server behind
    /// the `mysql` id, or the reverse). Nothing was written.
    ServerMismatch {
        /// The id asked for.
        id: &'static str,
        /// What the server turned out to be (the matrix backend name).
        found: String,
    },
    /// **No longer returned** (0.9.42). `fs` once refused a directory on a filesystem that ignores
    /// case, because a key was a file path and `Key` and `key` shared one file. It now writes each
    /// key's bytes as lower-case hex, so no two keys share a file whatever the filesystem; the
    /// variant stays so that existing `match` arms still compile.
    CaseInsensitiveFilesystem {
        /// The id asked for.
        id: &'static str,
        /// The directory that was probed.
        path: PathBuf,
    },
    /// Not returned since 0.11.15 (every kind a provider is listed for is now opened); kept so a
    /// `match` written against 0.11.13 or 0.11.14 still compiles. It meant: the gate passed for a
    /// kind the handle did not yet serve, and nothing was touched.
    KindNotServed {
        /// The id asked for.
        id: &'static str,
        /// The kind.
        kind: &'static str,
    },
    /// The backend failed to open.
    Open(String),
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpenError::UnknownBackend { id, known } => {
                write!(
                    f,
                    "unknown backend id `{id}`; this build offers: {}",
                    known.join(", ")
                )
            }
            OpenError::WrongEndpoint { id, wanted, got } => {
                write!(f, "backend `{id}` opens from {wanted:?}, not a {got}")
            }
            OpenError::Unmet(u) => write!(f, "{u}"),
            OpenError::BoundRequired { id } => write!(
                f,
                "backend `{id}`: the needs include kv.bounded_call, which holds only when opened with OpenOptions::call_bound"
            ),
            OpenError::TlsUnsupported { id } => write!(
                f,
                "backend `{id}` opens no network connection, so it takes no TLS policy (`postgres`, `mysql` and `mariadb` do)"
            ),
            #[cfg(feature = "registry-redis")]
            OpenError::RedisOptionsUnsupported { id } => write!(
                f,
                "backend `{id}` takes no Redis options (only `redis` and `valkey` do)"
            ),
            #[cfg(feature = "registry-tokio-postgres")]
            OpenError::TokioPostgresOptionsUnsupported { id } => write!(
                f,
                "backend `{id}` takes no tokio-postgres options (only `tokio-postgres` does)"
            ),
            OpenError::BoundUnsupported { id } => {
                write!(f, "backend `{id}` cannot be opened with a call bound")
            }
            OpenError::OwnerOnlyUnsupported { id } => write!(
                f,
                "backend `{id}` cannot be opened with OpenOptions::owner_only (only `fs` can; the `sqlite*` ids already create a new database file owner-only)"
            ),
            OpenError::ExecutableUnsupported { id } => write!(
                f,
                "backend `{id}` cannot be opened with OpenOptions::executable (only `fs` stores values as files)"
            ),
            OpenError::LiveCheckUnsupported { id } => write!(
                f,
                "backend `{id}` has no relational layer to run a live check on (`sqlite`, `sqlite-full`, `postgres`, `mysql` and `mariadb` do)"
            ),
            OpenError::LiveCheck { id, reason } => {
                write!(f, "backend `{id}`: the live check at open failed: {reason}")
            }
            OpenError::ServerMismatch { id, found } => {
                write!(
                    f,
                    "backend `{id}` was asked for, but the server is `{found}`"
                )
            }
            OpenError::CaseInsensitiveFilesystem { id, path } => write!(
                f,
                "backend `{id}` cannot be used at {}: the filesystem there ignores case, so keys that differ only by case would share one file and one value. Choose `sqlite`, `sqlite-full`, `postgres`, `mysql` or `mariadb` (each needs its `registry-*` Cargo feature), or a directory on a case-sensitive filesystem",
                path.display()
            ),
            OpenError::KindNotServed { id, kind } => write!(
                f,
                "backend `{id}` has every {kind}.* capability asked for, but this release's handle does not serve that kind yet"
            ),
            OpenError::Open(m) => write!(f, "could not open: {m}"),
        }
    }
}

impl std::error::Error for OpenError {}

/// Options for [`open_named_with`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct OpenOptions {
    /// Cut every call off after this long, returning a timeout error instead of waiting
    /// (`persistant_sqlx::Bounded`). Needed for `kv.bounded_call`; only the database backends can
    /// be bounded.
    pub call_bound: Option<Duration>,
    /// Run a short live check against the server before the handle is returned (ROADMAP row 10,
    /// `DESIGN-KINDS` decision D3: the recorded matrix is the gate; this is an opt-in extra). Inside
    /// one transaction it creates a temporary table, writes a row, reads it back, drops the table
    /// and rolls back, so nothing is left behind. It proves what the matrix cannot know about this
    /// deployment: that **this role** holds the `TEMP` privilege and that transactions roll back.
    /// Only the database providers can run it ([`OpenError::LiveCheckUnsupported`] otherwise); a
    /// failure is [`OpenError::LiveCheck`].
    pub live_check: bool,
    /// How the server connections are secured, for `postgres`, `mysql` and `mariadb`
    /// ([`OpenError::TlsUnsupported`] otherwise). `Some` **overrides** the URL's `sslmode`, so a
    /// configured URL cannot weaken it: `TlsPolicy::VerifyFull` checks the server's certificate and
    /// host name. `None` (the default) is what the URL says, and TLS without a certificate check
    /// when it says nothing. With `Some`, a connection is waited for at most 10 s
    /// (`persistant_sqlx::ConnectOptions`' default).
    #[cfg(any(feature = "registry-postgres", feature = "registry-mysql"))]
    pub tls: Option<TlsPolicy>,
    /// `fs` only ([`OpenError::OwnerOnlyUnsupported`] otherwise): every file the handle creates, for
    /// the blob kind and for the key-value store, is owner-only
    /// (`persistant_opendal::OpendalBlob::owner_only`: `0600` on Unix, a one-entry ACL on Windows),
    /// and a directory the open or a write creates is `0700` on Unix. Files already there keep
    /// their mode until a write replaces them.
    pub owner_only: bool,
    /// `fs` only ([`OpenError::ExecutableUnsupported`] otherwise): files written through the
    /// **blob** handle are executable on Unix before they are visible at the key
    /// (`persistant_opendal::OpendalBlob::executable`; `0700` with `owner_only`). The key-value
    /// store's files are not. A no-op on Windows.
    pub executable: bool,
    /// `redis` and `valkey` only (`OpenError::RedisOptionsUnsupported` otherwise): the key
    /// namespace, a private CA, the reply timeout, or leave to connect without TLS. `None` (the
    /// default) is `RedisOptions::default()`: only `rediss://` and Unix sockets open.
    #[cfg(feature = "registry-redis")]
    pub redis: Option<RedisOptions>,
    /// `tokio-postgres` only (`OpenError::TokioPostgresOptionsUnsupported` otherwise): the TLS
    /// policy and pool bounds (`persistant_tokio_postgres::ConnectOptions`). `Some` **overrides**
    /// the URL's `sslmode`. `None` (the default) is what the URL says: TLS without a certificate
    /// check, unless it says `sslmode=disable`. `OpenOptions::tls` is for the sqlx drivers and is
    /// refused here.
    #[cfg(feature = "registry-tokio-postgres")]
    pub tokio_postgres: Option<TokioPgOptions>,
}

impl OpenOptions {
    /// No options: the defaults ([`open_named`] uses these).
    pub fn new() -> Self {
        Self::default()
    }

    /// Bound every call at `bound`.
    #[must_use]
    pub fn call_bound(mut self, bound: Duration) -> Self {
        self.call_bound = Some(bound);
        self
    }

    /// Secure the server connections with `policy`, whatever the URL says (see
    /// `OpenOptions::tls`).
    #[cfg(any(feature = "registry-postgres", feature = "registry-mysql"))]
    #[must_use]
    pub fn with_tls(mut self, policy: TlsPolicy) -> Self {
        self.tls = Some(policy);
        self
    }

    /// Open `redis` or `valkey` with `options` (see `OpenOptions::redis`).
    #[cfg(feature = "registry-redis")]
    #[must_use]
    pub fn with_redis(mut self, options: RedisOptions) -> Self {
        self.redis = Some(options);
        self
    }

    /// Open `tokio-postgres` with `options` (see `OpenOptions::tokio_postgres`).
    #[cfg(feature = "registry-tokio-postgres")]
    #[must_use]
    pub fn with_tokio_postgres(mut self, options: TokioPgOptions) -> Self {
        self.tokio_postgres = Some(options);
        self
    }

    /// Create owner-only files (see [`OpenOptions::owner_only`]).
    #[must_use]
    pub fn with_owner_only(mut self) -> Self {
        self.owner_only = true;
        self
    }

    /// Create executable blob files (see [`OpenOptions::executable`]).
    #[must_use]
    pub fn with_executable(mut self) -> Self {
        self.executable = true;
        self
    }

    /// Run the live check at open (see [`OpenOptions::live_check`]).
    #[must_use]
    pub fn with_live_check(mut self) -> Self {
        self.live_check = true;
        self
    }
}

/// The live check: one transaction that creates a temporary table, writes and reads a row, drops
/// the table and rolls back. `Err` names the step that failed.
async fn run_live_check<R: RelationalBackend>(db: &R) -> Result<(), String> {
    const T: &str = "persistant_live_check";
    let drop = match db.dialect() {
        // MySQL and MariaDB: `DROP TEMPORARY TABLE` does not commit the transaction; a plain
        // `DROP TABLE` would.
        Dialect::MySql | Dialect::MariaDb => format!("DROP TEMPORARY TABLE {T}"),
        _ => format!("DROP TABLE {T}"),
    };
    let mut tx = db
        .begin(Isolation::ReadCommitted)
        .await
        .map_err(|e| format!("begin a transaction: {e}"))?;
    let steps: Result<(), String> = async {
        tx.execute(
            &format!("CREATE TEMPORARY TABLE {T} (id BIGINT PRIMARY KEY, v BIGINT NOT NULL)"),
            &[],
        )
        .await
        .map_err(|e| format!("create a temporary table (does the role hold TEMP?): {e}"))?;
        tx.execute(&format!("INSERT INTO {T} (id, v) VALUES (1, 7)"), &[])
            .await
            .map_err(|e| format!("write to a temporary table: {e}"))?;
        let rows = tx
            .query(&format!("SELECT v FROM {T} WHERE id = 1"), &[])
            .await
            .map_err(|e| format!("read a temporary table: {e}"))?;
        if rows.len() != 1 {
            return Err(format!(
                "the row just written was read back {} time(s), not once",
                rows.len()
            ));
        }
        tx.execute(&drop, &[])
            .await
            .map_err(|e| format!("drop the temporary table: {e}"))?;
        Ok(())
    }
    .await;
    let rolled = tx.rollback().await;
    steps?;
    rolled.map_err(|e| format!("roll back: {e}"))
}

/// How a provider is described in the table: id, words for the operator, and where to look it up.
struct Spec {
    id: &'static str,
    title: &'static str,
    /// The kv-level backend name in the matrix and in the durability table.
    kv_backend: &'static str,
    /// Config facts the recorded rows must carry.
    facts: &'static [(&'static str, &'static str)],
    /// The blob layer the key-value store sits on, if the provider also serves the blob kind:
    /// its matrix backend name and config facts.
    blob: Option<Layer>,
    /// The relational layer the key-value store sits on, if the provider also serves the relational
    /// kind.
    rel: Option<Layer>,
    endpoint: fn() -> EndpointSpec,
    /// Plain-language notes shown with the provider, caveats included.
    notes: &'static [&'static str],
}

/// A layer a provider serves besides key-value: the matrix backend name and the config facts its rows
/// must carry.
type Layer = (&'static str, &'static [(&'static str, &'static str)]);

fn specs() -> Vec<Spec> {
    #[allow(
        unused_mut,
        reason = "v is pushed to only when a feature that adds a database or server backend is enabled"
    )]
    let mut v = vec![
        Spec {
            id: "memory",
            title: "In-process memory",
            kv_backend: "kv-on-blob:opendal-memory",
            facts: &[("put_mode", "atomic")],
            blob: Some(("opendal-memory", &[])),
            rel: None,
            endpoint: || EndpointSpec::None,
            notes: &["Lost when the process exits: for tests and caches only."],
        },
        Spec {
            id: "fs",
            title: "Files in a local directory",
            kv_backend: "kv-on-blob:opendal-fs",
            facts: &[("atomic_write_dir", "set"), ("put_mode", "atomic")],
            blob: Some(("opendal-fs", &[("atomic_write_dir", "set")])),
            rel: None,
            endpoint: || EndpointSpec::Path,
            notes: &[
                "Opens from a directory path; writes go through a scratch directory beside it (`<dir>.persistant-atomic`) so a reader never sees a half-written value.",
                "Survives the process exiting or crashing; no fsync is asserted, so a power cut can lose recent writes.",
                "A key is stored under its bytes in lower-case hex (`kvx/` in the directory), so keys that differ only by case stay apart on a filesystem that ignores case (Windows, macOS), whatever the key contains. A directory written by 0.9.41 or earlier is migrated at open.",
                "Needs the directory and its scratch directory on one filesystem with hard links (the exclusive create links a finished scratch file to the key).",
            ],
        },
    ];
    #[cfg(any(unix, windows))]
    v.push(Spec {
        id: "fs-durable",
        title: "Files in a local directory, directories synced (Unix and Windows)",
        kv_backend: "kv-on-blob:opendal-fs",
        facts: &[
            ("atomic_write_dir", "set"),
            ("put_mode", "atomic"),
            ("sync_directories", "on"),
        ],
        blob: Some((
            "opendal-fs",
            &[("atomic_write_dir", "set"), ("sync_directories", "on")],
        )),
        rel: None,
        endpoint: || EndpointSpec::Path,
        notes: &[
            "Same storage as `fs`, opened with `OpendalBlob::sync_directories`: before a change returns, the file and every directory from the key's up to the root are synced. Slower writes than `fs`. The root must already exist durably. Unix and Windows only: the id is not offered elsewhere.",
            "Declares Machine for the blob kind, scoped to its power-cut results: `create_exclusive`, `write`, `replace_atomic`, `delete` and `append` (20 records to a file) of keys in new subdirectories each survived 3 of 3 cuts of a Hyper-V guest on ext4 (`matrix/opendal-machine.tsv`, backends `opendal-fs-create`, `opendal-fs-sync-write`, `opendal-fs-sync-replace`, `opendal-fs-sync-delete`, `opendal-fs-sync-append`) and the same 3 of 3 on NTFS in a Windows Server 2025 guest (`matrix/opendal-machine-windows.tsv`, the same backends).",
            "Declares Machine for the key-value store over it too: `put` survived the same 3 of 3 cuts (backend `opendal-fs-sync-kv`); `delete` and `put_if_absent` rest on the blob `delete` and `create_exclusive` rows beneath it.",
            "On NTFS the stores without the directory flush (`opendal-fs`, `opendal-fs-atomic`) held every cut too, so those runs do not show what the flush adds there; the known-bad control (an unflushed std write) lost all 300 in every cycle.",
            "UNVERIFIED: every other filesystem (ReFS, network shares), macOS, host power loss, the disk's own volatile cache, torn sector writes.",
            "Its rows are recorded under `sync_directories=on`; rows recorded without that fact (the plain `fs` rows) also apply, since a row holds wherever every fact it names is present.",
        ],
    });
    #[cfg(feature = "registry-sqlite")]
    {
        v.push(Spec {
            id: "sqlite",
            title: "SQLite file (default durability)",
            kv_backend: "kv-on-relational:sqlite",
            facts: &[("dialect", "sqlite")],
            blob: None,
            rel: Some(("sqlite", &[("dialect", "sqlite")])),
            endpoint: || EndpointSpec::Path,
            notes: &[
                "Survives the process exiting or crashing. SQLite's `synchronous` setting is not asserted here, so after a power cut the most recent writes may be lost.",
                "Pick `sqlite-full` instead if the data must survive a power cut.",
                "`kv.delete_erased` and the text index's erased removal are recorded off here: stale in-page fragments of earlier writes (page splits, made while `secure_delete` was off) stay in the file once there are many records. Pick `sqlite-secure` to forget data.",
            ],
        });
        v.push(Spec {
            id: "sqlite-full",
            title: "SQLite file, synchronous=FULL (survives power loss)",
            kv_backend: "kv-on-relational:sqlite-full",
            facts: &[("dialect", "sqlite")],
            blob: None,
            rel: Some(("sqlite-full", &[("dialect", "sqlite")])),
            endpoint: || EndpointSpec::Path,
            notes: &[
                "Same storage as `sqlite`, opened with journal_mode=WAL and synchronous=FULL set explicitly: each acknowledged write is flushed before it returns. Slower writes than `sqlite`.",
                "Verified by powering off a Hyper-V guest after acknowledged writes (nothing lost); NOT verified for host power loss, NTFS or the disk's own cache.",
                "`kv.delete_erased` and the text index's erased removal are recorded off here, as on `sqlite`: stale in-page fragments of earlier writes stay in the file. Pick `sqlite-secure` to forget data.",
            ],
        });
    }
    #[cfg(feature = "registry-sqlite")]
    v.push(Spec {
        id: "sqlite-secure",
        title: "SQLite file, secure delete (freed content zeroed)",
        kv_backend: "kv-on-relational:sqlite",
        facts: &[("dialect", "sqlite"), ("secure_delete", "on")],
        blob: None,
        rel: Some((
            "sqlite",
            &[("dialect", "sqlite"), ("secure_delete", "on")],
        )),
        endpoint: || EndpointSpec::Path,
        notes: &[
            "Same engine and rollback journal as `sqlite` (default durability, no `synchronous` assertion), opened with `secure_delete` on for every connection: a delete or an overwrite leaves no old bytes in the database file. Slower writes.",
            "Not WAL: `secure_delete` does not reach a WAL file's earlier page images, so there is no durable form; on a WAL database use `kv.delete_erased`, which checkpoints. The rollback journal's pre-images are removed, not zeroed, at the end of each transaction, and file systems, snapshots and backups can keep copies.",
        ],
    });
    #[cfg(feature = "registry-postgres")]
    v.push(Spec {
        id: "postgres",
        title: "PostgreSQL server",
        kv_backend: "kv-on-relational:postgres",
        facts: &[("dialect", "postgres")],
        blob: None,
        rel: Some(("postgres", &[("dialect", "postgres")])),
        endpoint: || EndpointSpec::Url {
            schemes: vec!["postgres".to_string(), "postgresql".to_string()],
        },
        notes: &[
            "Opens from a connection URL (`postgres://...`); pass it as a secret (environment variable or file) so it is never printed.",
            "Offered on the server versions the recorded matrix covers, and on a newer patch of one (the series, `major`, is the first number: 16.16 after 16.15), which opens as `unverified patch of verified <version>` (`Handle::version_notes`). A new major or an older patch is refused at open with the unmet ids and the nearest recorded version.",
            "A full disk fails loud (a write returns an error and every acknowledged key is kept).",
        ],
    });
    #[cfg(feature = "registry-mysql")]
    {
        v.push(Spec {
            id: "mysql",
            title: "MySQL server",
            kv_backend: "kv-on-relational:mysql",
            facts: &[("dialect", "mysql")],
            blob: None,
            rel: Some(("mysql", &[("dialect", "mysql")])),
            endpoint: || EndpointSpec::Url {
                schemes: vec!["mysql".to_string()],
            },
            notes: &[
                "Opens from a connection URL (`mysql://...`); pass it as a secret. A MariaDB server behind this id is refused: use `mariadb`.",
                "Offered on the server versions the recorded matrix covers, and on a newer patch of one (the series is `major.minor`: 8.4.12 after 8.4.11), which opens as `unverified patch of verified <version>` (`Handle::version_notes`). A new minor or major or an older patch is refused at open with the nearest recorded version.",
                "CAVEAT: a full disk makes MySQL STALL, not fail: the call gets no answer and no error. Give every call your own timeout (the backend reports `call_bound`).",
            ],
        });
        v.push(Spec {
            id: "mariadb",
            title: "MariaDB server",
            kv_backend: "kv-on-relational:mariadb",
            facts: &[("dialect", "mariadb")],
            blob: None,
            rel: Some(("mariadb", &[("dialect", "mariadb")])),
            endpoint: || EndpointSpec::Url {
                schemes: vec!["mysql".to_string(), "mariadb".to_string()],
            },
            notes: &[
                "Opens from a connection URL (`mysql://...` or `mariadb://...`); pass it as a secret. A MySQL server behind this id is refused: use `mysql`.",
                "Offered on the server versions the recorded matrix covers, and on a newer patch of one (the series is `major.minor`: 8.4.12 after 8.4.11), which opens as `unverified patch of verified <version>` (`Handle::version_notes`). A new minor or major or an older patch is refused at open with the nearest recorded version.",
                "Declares `Process`, verified by killing a client after acknowledged writes (MariaDB 11.4). No power-loss run exists for MariaDB, so a need for `Machine` does not list it.",
            ],
        });
    }
    #[cfg(feature = "registry-tokio-postgres")]
    v.push(Spec {
        id: TOKIO_PG,
        title: "PostgreSQL server (tokio-postgres driver)",
        kv_backend: "kv-on-relational:tokio-postgres",
        facts: &[("dialect", "postgres")],
        blob: None,
        rel: Some((TOKIO_PG, &[("dialect", "postgres")])),
        endpoint: || EndpointSpec::Url {
            schemes: vec!["postgres".to_string(), "postgresql".to_string()],
        },
        notes: &[
            "The same server as `postgres`, through `tokio-postgres` instead of sqlx. Opens from a connection URL (`postgres://...`); pass it as a secret.",
            "No `rel.bulk_copy`: pick `postgres` for it. TLS policy and pool bounds come from `OpenOptions::with_tokio_postgres`.",
            "Offered on the server versions the recorded matrix covers, and on a newer patch of one (the series is `major`), which opens as `unverified patch of verified <version>` (`Handle::version_notes`).",
        ],
    });
    #[cfg(feature = "registry-redis")]
    for (id, title) in [("redis", "Redis server"), ("valkey", "Valkey server")] {
        v.push(Spec {
            id,
            title,
            kv_backend: id,
            facts: &[],
            blob: None,
            rel: None,
            endpoint: || EndpointSpec::Url {
                schemes: vec!["rediss".to_string(), "redis".to_string(), "unix".to_string()],
            },
            notes: &[
                "Opens from a connection URL (`rediss://...`); pass it as a secret. A connection without TLS is refused unless `OpenOptions::with_redis` allows it. A Valkey server behind the `redis` id is refused, and the reverse.",
                "No durability class is declared: what survives a server crash is the server's own persistence setting, so a need above Volatile does not list it.",
                "A server that may evict keys when memory is full is refused at open. One server or a primary with replicas, not Redis Cluster.",
                "Offered on the server versions the recorded matrix covers, and on a newer patch of one (the series is `major.minor`), which opens as `unverified patch of verified <version>` (`Handle::version_notes`).",
            ],
        });
    }
    v
}

/// The ids this build offers, in table order. Append-only: see the module docs.
pub fn known_ids() -> Vec<&'static str> {
    specs().iter().map(|s| s.id).collect()
}

fn matrix() -> &'static Matrix {
    static M: OnceLock<Matrix> = OnceLock::new();
    M.get_or_init(|| {
        #[allow(
            unused_mut,
            reason = "m is merged into only when a feature that adds a database or server backend is enabled"
        )]
        let mut m = Matrix::parse(include_str!("../matrix/opendal.tsv"))
            .expect("embedded matrix/opendal.tsv");
        #[cfg(feature = "registry-sqlite")]
        m.merge(
            Matrix::parse(include_str!("../matrix/sqlx-sqlite.tsv"))
                .expect("embedded matrix/sqlx-sqlite.tsv"),
        );
        #[cfg(feature = "registry-postgres")]
        m.merge(
            Matrix::parse(include_str!("../matrix/sqlx-postgres.tsv"))
                .expect("embedded matrix/sqlx-postgres.tsv"),
        );
        #[cfg(feature = "registry-mysql")]
        for text in [
            include_str!("../matrix/sqlx-mysql.tsv"),
            include_str!("../matrix/sqlx-mariadb.tsv"),
        ] {
            m.merge(Matrix::parse(text).expect("embedded mysql/mariadb matrix"));
        }
        #[cfg(feature = "registry-tokio-postgres")]
        m.merge(tokio_pg_matrix());
        #[cfg(feature = "registry-redis")]
        for text in [
            include_str!("../matrix/redis-redis.tsv"),
            include_str!("../matrix/redis-valkey.tsv"),
        ] {
            m.merge(Matrix::parse(text).expect("embedded redis/valkey matrix"));
        }
        m
    })
}

/// The `tokio-postgres` id, and the registry's name for what that driver opens. The driver itself
/// reports `postgres`, as the sqlx one does, and the two do not offer the same leaves
/// (`rel.bulk_copy`), so inside the registry its rows and surfaces carry this name and neither id
/// can borrow the other's.
#[cfg(feature = "registry-tokio-postgres")]
const TOKIO_PG: &str = "tokio-postgres";

/// `matrix/tokio-postgres.tsv` with its backend names rewritten (see [`TOKIO_PG`]).
#[cfg(feature = "registry-tokio-postgres")]
fn tokio_pg_matrix() -> Matrix {
    let file = Matrix::parse(include_str!("../matrix/tokio-postgres.tsv"))
        .expect("embedded matrix/tokio-postgres.tsv");
    let mut rows = file.rows().to_vec();
    for r in &mut rows {
        r.backend = registry_backend(TOKIO_PG, &r.backend);
    }
    Matrix::from_rows(rows)
}

/// The backend name the registry matches rows on, for what provider `id` opened.
fn registry_backend(id: &str, backend: &str) -> String {
    if id == "tokio-postgres" {
        backend.replace("postgres", "tokio-postgres")
    } else {
        backend.to_string()
    }
}

/// `config` with the `call_bound` fact set to `set` or `unset` (the gate reads it at open).
fn with_bound(config: &Config, bounded: bool) -> Config {
    let kept: Vec<String> = config
        .to_string()
        .split(';')
        .filter(|kv| !kv.is_empty() && !kv.starts_with("call_bound="))
        .map(str::to_string)
        .collect();
    let mut c = Config::parse(&kept.join(";")).expect("config facts parse");
    c = c.with("call_bound", if bounded { "set" } else { "unset" });
    c
}

/// The kinds of capability a need list names, told by the id's prefix: `blob.*`, `rel.*`, and
/// everything else (`kv.*`, `lock.*`) as key-value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Kv,
    Blob,
    Rel,
}

fn kind_of(id: &str) -> Kind {
    if id.starts_with("blob.") {
        Kind::Blob
    } else if id.starts_with("rel.") {
        Kind::Rel
    } else {
        Kind::Kv
    }
}

/// The kinds `needs` names, key-value first; key-value alone for an empty list.
fn kinds_named(needs: &ProviderNeeds) -> Vec<Kind> {
    let mut v: Vec<Kind> = [Kind::Kv, Kind::Blob, Kind::Rel]
        .into_iter()
        .filter(|k| needs.ids().iter().any(|i| kind_of(i.as_str()) == *k))
        .collect();
    if v.is_empty() {
        v.push(Kind::Kv);
    }
    v
}

/// The matrix row (version and config) for a spec's key-value layer, taken from the recorded rows,
/// with the `call_bound` fact the program will open with. No row: an empty version, so every lookup
/// is "no row" and the unmet list says so.
fn surface_for(s: &Spec, matrix: &Matrix, bounded: bool) -> Surface {
    let row = matrix.rows().iter().find(|r| {
        r.backend == s.kv_backend && s.facts.iter().all(|(k, v)| r.config.get(k) == Some(v))
    });
    match row {
        Some(r) => Surface::new(
            s.kv_backend,
            r.version.clone(),
            with_bound(&r.config, bounded),
        ),
        None => {
            let mut c = Config::new();
            for (k, v) in s.facts {
                c = c.with(*k, *v);
            }
            Surface::new(s.kv_backend, "", with_bound(&c, bounded))
        }
    }
}

/// As [`surface_for`], for a blob or relational layer (no `call_bound` fact: those rows carry none).
fn layer_surface(layer: Layer, matrix: &Matrix) -> Surface {
    let (backend, facts) = layer;
    let row = matrix
        .rows()
        .iter()
        .find(|r| r.backend == backend && facts.iter().all(|(k, v)| r.config.get(k) == Some(v)));
    match row {
        Some(r) => Surface::new(backend, r.version.clone(), r.config.clone()),
        None => {
            let mut c = Config::new();
            for (k, v) in facts {
                c = c.with(*k, *v);
            }
            Surface::new(backend, "", c)
        }
    }
}

/// One surface per kind in `kinds` that the spec serves, in that order (the first is the primary,
/// which speed rows are matched on). A spec that serves none of them gets its key-value surface, so
/// every id of the missing kind is "no row" and the unmet list says so: there is no closest match.
fn surfaces_for(s: &Spec, matrix: &Matrix, bounded: bool, kinds: &[Kind]) -> Vec<(Kind, Surface)> {
    let mut out: Vec<(Kind, Surface)> = kinds
        .iter()
        .filter_map(|k| match k {
            Kind::Kv => Some((Kind::Kv, surface_for(s, matrix, bounded))),
            Kind::Blob => s.blob.map(|l| (Kind::Blob, layer_surface(l, matrix))),
            Kind::Rel => s.rel.map(|l| (Kind::Rel, layer_surface(l, matrix))),
        })
        .collect();
    if out.is_empty() {
        out.push((Kind::Kv, surface_for(s, matrix, bounded)));
    }
    out
}

/// The declared durability of a provider that serves several kinds: the **weakest** class among the
/// surfaces, with that surface's basis. One unknown makes it unknown.
fn weakest_declared(surfaces: &[(Kind, Surface)]) -> Option<Declared> {
    let mut weakest: Option<Declared> = None;
    for (kind, surface) in surfaces {
        // Durability is the server's, whichever driver reaches it.
        let server = surface.backend.replace("tokio-postgres", "postgres");
        let d = match kind {
            Kind::Kv => persistant_kv::choose::declared_durability_with(&server, &surface.config),
            Kind::Blob => {
                persistant_blob::choose::declared_durability_with(&server, &surface.config)
            }
            Kind::Rel => persistant_relational::choose::declared_durability(&server),
        }?;
        weakest = match weakest {
            Some(w) if w.class <= d.class => Some(w),
            _ => Some(d),
        };
    }
    weakest
}

fn provider_for(s: &Spec, matrix: &Matrix, bounded: bool, kinds: &[Kind]) -> Provider {
    provider_of(s, surfaces_for(s, matrix, bounded, kinds))
}

fn provider_of(s: &Spec, surfaces: Vec<(Kind, Surface)>) -> Provider {
    let declared = weakest_declared(&surfaces);
    Provider::new(
        s.id,
        surfaces.into_iter().map(|(_, surface)| surface).collect(),
        declared,
        (s.endpoint)(),
    )
}

fn table(matrix: &Matrix, bounded: bool, kinds: &[Kind]) -> Vec<Provider> {
    specs()
        .iter()
        .map(|s| provider_for(s, matrix, bounded, kinds))
        .collect()
}

/// Whether the needs include `kv.bounded_call`: the program wants every call cut off at a bound.
fn wants_bound(needs: &ProviderNeeds) -> bool {
    needs.ids().iter().any(|i| i.as_str() == "kv.bounded_call")
}

/// One backend in the sorted list a setup UI shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    /// The stable id to store in the program's configuration.
    pub id: &'static str,
    /// A name for the operator.
    pub title: &'static str,
    /// What it needs to be opened.
    pub endpoint: EndpointSpec,
    /// Its declared durability class, the basis, and how much a test has verified.
    pub durability: Option<Declared>,
    /// Each preferred capability, in the order of importance given, and whether this backend has it.
    pub preferred: Vec<(CapabilityId, bool)>,
    /// The matrix version the capability rows were recorded under (adapter version, then the
    /// driver or server version after the `+`). The backend is refused at open on any other.
    pub recorded: String,
    /// Measured median time of the ranking workload, if one was supplied and measured.
    pub p50_ns: Option<u64>,
    /// Caveats in plain words (what it does not survive, what to choose instead).
    pub notes: Vec<&'static str>,
}

impl Listing {
    /// Why this backend is here and ranks where it does, as lines for the setup UI: the preferred
    /// capabilities it meets and lacks (in order of importance), the speed, the durability with its
    /// basis, and the caveats.
    pub fn why(&self) -> Vec<String> {
        let mut out = Vec::new();
        let join = |met: bool| {
            self.preferred
                .iter()
                .filter(|(_, m)| *m == met)
                .map(|(id, _)| id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        if !self.preferred.is_empty() {
            out.push(format!(
                "preferred, in your order of importance: meets [{}]; lacks [{}]",
                join(true),
                join(false)
            ));
        }
        if let Some((_, server)) = self.recorded.split_once('+') {
            out.push(format!("recorded on version {server} only"));
        }
        match self.p50_ns {
            Some(ns) => out.push(format!("speed: median {ns} ns on the ranking workload")),
            None => out.push("speed: not measured for the ranking workload here".to_string()),
        }
        match self.durability {
            Some(d) => out.push(format!(
                "durability: {} (verified: {}); {}",
                d.class.as_str(),
                d.verified.map_or("nothing", Durability::as_str),
                d.basis
            )),
            None => out.push("durability: not declared".to_string()),
        }
        out.extend(self.notes.iter().map(|n| (*n).to_string()));
        out
    }
}

fn listing(s: &Sorted, bounded: bool, kinds: &[Kind]) -> Listing {
    let spec = specs()
        .into_iter()
        .find(|x| x.id == s.provider.name())
        .expect("a sorted provider came from the table");
    Listing {
        id: spec.id,
        title: spec.title,
        endpoint: s.provider.endpoint().clone(),
        durability: s.provider.declared(),
        preferred: s.preferred.clone(),
        recorded: s.provider.primary().version.clone(),
        p50_ns: s.p50_ns,
        notes: {
            let mut n = spec.notes.to_vec();
            if bounded {
                n.push(
                    "kv.bounded_call: holds only when opened with a call bound (OpenOptions::call_bound); open_named refuses the open without one.",
                );
            }
            if kinds.len() > 1 {
                n.push(
                    "The need names more than one kind: the durability shown is the weakest of them, and a speed ranking uses the first kind named.",
                );
            }
            n
        },
    }
}

/// Every backend this build offers that has **all** of `needs`, sorted: by the preferred
/// capabilities in order of importance, then by name. `Err(Unmet)` names, for each backend, what it
/// lacks; there is no closest match. For a measured speed order use [`providers_ranked`].
pub fn providers(needs: &ProviderNeeds) -> Result<Vec<Listing>, Unmet> {
    providers_ranked(needs, None)
}

/// As [`providers`], with the workload and environment to order by after the preferred
/// capabilities, and the recorded speed table: `speed = Some((need, table))`.
pub fn providers_ranked(
    needs: &ProviderNeeds,
    speed: Option<(&Need, &persistant_core::bench::SpeedTable)>,
) -> Result<Vec<Listing>, Unmet> {
    let m = matrix();
    let bounded = wants_bound(needs);
    let kinds = kinds_named(needs);
    let sorted = provider::select(&table(m, bounded, &kinds), needs, m, speed)?;
    Ok(sorted.iter().map(|s| listing(s, bounded, &kinds)).collect())
}

/// `capant`'s account of provider `id` against `needs`: one line per need, exactly as
/// `Evaluation::explain` renders it (`kv.ttl: yes (probe ..., ...)`), whether or not the provider
/// qualified. `None` for an id this build does not offer. A caller that shows a reason per backend
/// (ConfigurAnt joins these lines with `"; "`) uses this instead of building its own wording.
pub fn explain(needs: &ProviderNeeds, id: &str) -> Option<Vec<String>> {
    let m = matrix();
    let bounded = wants_bound(needs);
    let kinds = kinds_named(needs);
    provider::explain(&table(m, bounded, &kinds), needs, m, id)
}

/// A key-value backend of whichever provider was opened. A closed set: the build decides which
/// variants exist. It implements [`KvBackend`], forwarding every method, so a program's calls do not
/// name a backend.
#[derive(Debug)]
#[non_exhaustive]
pub enum AnyKv {
    /// `memory` and `fs`.
    Blob(KvOnBlob<OpendalBlob>),
    /// `sqlite` and `sqlite-full`.
    #[cfg(feature = "registry-sqlite")]
    Sqlite(KvOnRelational<SqliteBackend>),
    /// `sqlite` and `sqlite-full`, opened with a call bound.
    #[cfg(feature = "registry-sqlite")]
    SqliteBounded(KvOnRelational<Bounded<SqliteBackend>>),
    /// `postgres`.
    #[cfg(feature = "registry-postgres")]
    Postgres(KvOnRelational<PgBackend>),
    /// `postgres`, opened with a call bound.
    #[cfg(feature = "registry-postgres")]
    PostgresBounded(KvOnRelational<Bounded<PgBackend>>),
    /// `mysql` and `mariadb`.
    #[cfg(feature = "registry-mysql")]
    Mysql(KvOnRelational<MysqlBackend>),
    /// `mysql` and `mariadb`, opened with a call bound.
    #[cfg(feature = "registry-mysql")]
    MysqlBounded(KvOnRelational<Bounded<MysqlBackend>>),
    /// `redis` and `valkey`.
    #[cfg(feature = "registry-redis")]
    Redis(RedisKv),
    /// `tokio-postgres`.
    #[cfg(feature = "registry-tokio-postgres")]
    TokioPostgres(KvOnRelational<TokioPgBackend>),
    /// `tokio-postgres`, opened with a call bound.
    #[cfg(feature = "registry-tokio-postgres")]
    TokioPostgresBounded(KvOnRelational<Bounded<TokioPgBackend>>),
}

macro_rules! each {
    ($self:ident, $k:ident => $e:expr) => {
        match $self {
            AnyKv::Blob($k) => $e,
            #[cfg(feature = "registry-sqlite")]
            AnyKv::Sqlite($k) => $e,
            #[cfg(feature = "registry-sqlite")]
            AnyKv::SqliteBounded($k) => $e,
            #[cfg(feature = "registry-postgres")]
            AnyKv::Postgres($k) => $e,
            #[cfg(feature = "registry-postgres")]
            AnyKv::PostgresBounded($k) => $e,
            #[cfg(feature = "registry-mysql")]
            AnyKv::Mysql($k) => $e,
            #[cfg(feature = "registry-mysql")]
            AnyKv::MysqlBounded($k) => $e,
            #[cfg(feature = "registry-redis")]
            AnyKv::Redis($k) => $e,
            #[cfg(feature = "registry-tokio-postgres")]
            AnyKv::TokioPostgres($k) => $e,
            #[cfg(feature = "registry-tokio-postgres")]
            AnyKv::TokioPostgresBounded($k) => $e,
        }
    };
}

impl KvBackend for AnyKv {
    fn backend(&self) -> &str {
        each!(self, k => k.backend())
    }
    fn version(&self) -> &str {
        each!(self, k => k.version())
    }
    fn call_bound(&self) -> Option<Duration> {
        each!(self, k => k.call_bound())
    }
    async fn bounded_call_probe(&self) -> Result<BoundedProbe, KvError> {
        each!(self, k => k.bounded_call_probe().await)
    }
    async fn get(&self, key: &str) -> Result<Option<Vec<u8>>, KvError> {
        each!(self, k => k.get(key).await)
    }
    async fn put(&self, key: &str, value: Vec<u8>, ttl: Option<Duration>) -> Result<(), KvError> {
        each!(self, k => k.put(key, value, ttl).await)
    }
    async fn delete(&self, key: &str) -> Result<(), KvError> {
        each!(self, k => k.delete(key).await)
    }
    async fn delete_erased(&self, key: &str) -> Result<(), KvError> {
        each!(self, k => k.delete_erased(key).await)
    }
    async fn put_if_absent(
        &self,
        key: &str,
        value: Vec<u8>,
        ttl: Option<Duration>,
    ) -> Result<bool, KvError> {
        each!(self, k => k.put_if_absent(key, value, ttl).await)
    }
    async fn prefix_list(
        &self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<KeyPage, KvError> {
        each!(self, k => k.prefix_list(prefix, after, limit).await)
    }
    async fn ordered_scan(
        &self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<KeyPage, KvError> {
        each!(self, k => k.ordered_scan(prefix, after, limit).await)
    }
    async fn compare_and_swap(
        &self,
        key: &str,
        expected: &[u8],
        new: Vec<u8>,
        ttl: Option<Duration>,
    ) -> Result<bool, KvError> {
        each!(self, k => k.compare_and_swap(key, expected, new, ttl).await)
    }
    async fn compare_and_delete(&self, key: &str, expected: &[u8]) -> Result<bool, KvError> {
        each!(self, k => k.compare_and_delete(key, expected).await)
    }
    async fn count(&self, prefix: &str) -> Result<u64, KvError> {
        each!(self, k => k.count(prefix).await)
    }
    async fn take(&self, key: &str) -> Result<Option<Vec<u8>>, KvError> {
        each!(self, k => k.take(key).await)
    }
    async fn ttl_remaining(&self, key: &str) -> Result<Option<Duration>, KvError> {
        each!(self, k => k.ttl_remaining(key).await)
    }
    async fn purge_expired(&self) -> Result<u64, KvError> {
        each!(self, k => k.purge_expired().await)
    }
    async fn batch(&self, ops: &[BatchOp]) -> Result<bool, KvError> {
        each!(self, k => k.batch(ops).await)
    }
    async fn ordered_scan_values(
        &self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<ValuePage, KvError> {
        each!(self, k => k.ordered_scan_values(prefix, after, limit).await)
    }
}

/// The relational database of whichever provider was opened. A closed set: the build decides which
/// variants exist. It implements [`RelationalBackend`], forwarding every method, so a program's
/// calls do not name a backend; statements are still written in the dialect it reports
/// ([`RelationalBackend::dialect`]).
#[derive(Debug)]
#[non_exhaustive]
pub enum AnyRel {
    /// No relational provider is built into this binary; never constructed.
    #[doc(hidden)]
    Never(std::convert::Infallible),
    /// `sqlite` and `sqlite-full`.
    #[cfg(feature = "registry-sqlite")]
    Sqlite(SqliteBackend),
    /// `sqlite` and `sqlite-full`, opened with a call bound.
    #[cfg(feature = "registry-sqlite")]
    SqliteBounded(Bounded<SqliteBackend>),
    /// `postgres`.
    #[cfg(feature = "registry-postgres")]
    Postgres(PgBackend),
    /// `postgres`, opened with a call bound.
    #[cfg(feature = "registry-postgres")]
    PostgresBounded(Bounded<PgBackend>),
    /// `mysql` and `mariadb`.
    #[cfg(feature = "registry-mysql")]
    Mysql(MysqlBackend),
    /// `mysql` and `mariadb`, opened with a call bound.
    #[cfg(feature = "registry-mysql")]
    MysqlBounded(Bounded<MysqlBackend>),
    /// `tokio-postgres`.
    #[cfg(feature = "registry-tokio-postgres")]
    TokioPostgres(TokioPgBackend),
    /// `tokio-postgres`, opened with a call bound.
    #[cfg(feature = "registry-tokio-postgres")]
    TokioPostgresBounded(Bounded<TokioPgBackend>),
}

/// A transaction of an [`AnyRel`]. Dropping it without `commit` rolls it back.
#[non_exhaustive]
pub enum AnyTx<'a> {
    /// Never constructed (see [`AnyRel::Never`]); carries the lifetime when no driver is built in.
    #[doc(hidden)]
    Never(std::convert::Infallible, PhantomData<&'a ()>),
    /// A `sqlite` transaction.
    #[cfg(feature = "registry-sqlite")]
    Sqlite(SqliteTx),
    /// A bounded `sqlite` transaction.
    #[cfg(feature = "registry-sqlite")]
    SqliteBounded(BoundedTx<SqliteTx>),
    /// A `postgres` transaction.
    #[cfg(feature = "registry-postgres")]
    Postgres(PgTx<'a>),
    /// A bounded `postgres` transaction.
    #[cfg(feature = "registry-postgres")]
    PostgresBounded(BoundedTx<PgTx<'a>>),
    /// A `mysql` or `mariadb` transaction.
    #[cfg(feature = "registry-mysql")]
    Mysql(MysqlTx),
    /// A bounded `mysql` or `mariadb` transaction.
    #[cfg(feature = "registry-mysql")]
    MysqlBounded(BoundedTx<MysqlTx>),
    /// A `tokio-postgres` transaction.
    #[cfg(feature = "registry-tokio-postgres")]
    TokioPostgres(TokioPgTx),
    /// A bounded `tokio-postgres` transaction.
    #[cfg(feature = "registry-tokio-postgres")]
    TokioPostgresBounded(BoundedTx<TokioPgTx>),
}

macro_rules! each_rel {
    ($self:ident, $r:ident => $e:expr) => {
        match $self {
            AnyRel::Never(n) => match *n {},
            #[cfg(feature = "registry-sqlite")]
            AnyRel::Sqlite($r) => $e,
            #[cfg(feature = "registry-sqlite")]
            AnyRel::SqliteBounded($r) => $e,
            #[cfg(feature = "registry-postgres")]
            AnyRel::Postgres($r) => $e,
            #[cfg(feature = "registry-postgres")]
            AnyRel::PostgresBounded($r) => $e,
            #[cfg(feature = "registry-mysql")]
            AnyRel::Mysql($r) => $e,
            #[cfg(feature = "registry-mysql")]
            AnyRel::MysqlBounded($r) => $e,
            #[cfg(feature = "registry-tokio-postgres")]
            AnyRel::TokioPostgres($r) => $e,
            #[cfg(feature = "registry-tokio-postgres")]
            AnyRel::TokioPostgresBounded($r) => $e,
        }
    };
}

macro_rules! each_tx {
    ($self:ident, $t:ident => $e:expr) => {
        match $self {
            // An `Infallible` is behind it, so this arm cannot run; `n` may be a reference or a value
            // depending on the caller, hence no empty `match`.
            AnyTx::Never(..) => unreachable!("AnyTx::Never is never constructed"),
            #[cfg(feature = "registry-sqlite")]
            AnyTx::Sqlite($t) => $e,
            #[cfg(feature = "registry-sqlite")]
            AnyTx::SqliteBounded($t) => $e,
            #[cfg(feature = "registry-postgres")]
            AnyTx::Postgres($t) => $e,
            #[cfg(feature = "registry-postgres")]
            AnyTx::PostgresBounded($t) => $e,
            #[cfg(feature = "registry-mysql")]
            AnyTx::Mysql($t) => $e,
            #[cfg(feature = "registry-mysql")]
            AnyTx::MysqlBounded($t) => $e,
            #[cfg(feature = "registry-tokio-postgres")]
            AnyTx::TokioPostgres($t) => $e,
            #[cfg(feature = "registry-tokio-postgres")]
            AnyTx::TokioPostgresBounded($t) => $e,
        }
    };
}

#[cfg_attr(
    not(any(
        feature = "registry-sqlite",
        feature = "registry-postgres",
        feature = "registry-mysql",
        feature = "registry-tokio-postgres"
    )),
    allow(
        unused_variables,
        reason = "with no relational driver built in, every arm but `Never` is compiled out"
    )
)]
impl RelationalBackend for AnyRel {
    type Tx<'a>
        = AnyTx<'a>
    where
        Self: 'a;

    fn backend(&self) -> &str {
        each_rel!(self, r => r.backend())
    }
    fn version(&self) -> &str {
        each_rel!(self, r => r.version())
    }
    fn dialect(&self) -> Dialect {
        each_rel!(self, r => r.dialect())
    }
    async fn execute(&self, sql: &str, params: &[Value]) -> Result<u64, RelError> {
        each_rel!(self, r => r.execute(sql, params).await)
    }
    async fn execute_erased(&self, sql: &str, params: &[Value]) -> Result<u64, RelError> {
        each_rel!(self, r => r.execute_erased(sql, params).await)
    }
    async fn query(&self, sql: &str, params: &[Value]) -> Result<Vec<Row>, RelError> {
        each_rel!(self, r => r.query(sql, params).await)
    }
    async fn begin(&self, isolation: Isolation) -> Result<AnyTx<'_>, RelError> {
        match self {
            AnyRel::Never(n) => match *n {},
            #[cfg(feature = "registry-sqlite")]
            AnyRel::Sqlite(r) => Ok(AnyTx::Sqlite(r.begin(isolation).await?)),
            #[cfg(feature = "registry-sqlite")]
            AnyRel::SqliteBounded(r) => Ok(AnyTx::SqliteBounded(r.begin(isolation).await?)),
            #[cfg(feature = "registry-postgres")]
            AnyRel::Postgres(r) => Ok(AnyTx::Postgres(r.begin(isolation).await?)),
            #[cfg(feature = "registry-postgres")]
            AnyRel::PostgresBounded(r) => Ok(AnyTx::PostgresBounded(r.begin(isolation).await?)),
            #[cfg(feature = "registry-mysql")]
            AnyRel::Mysql(r) => Ok(AnyTx::Mysql(r.begin(isolation).await?)),
            #[cfg(feature = "registry-mysql")]
            AnyRel::MysqlBounded(r) => Ok(AnyTx::MysqlBounded(r.begin(isolation).await?)),
            #[cfg(feature = "registry-tokio-postgres")]
            AnyRel::TokioPostgres(r) => Ok(AnyTx::TokioPostgres(r.begin(isolation).await?)),
            #[cfg(feature = "registry-tokio-postgres")]
            AnyRel::TokioPostgresBounded(r) => {
                Ok(AnyTx::TokioPostgresBounded(r.begin(isolation).await?))
            }
        }
    }
    fn call_bound(&self) -> Option<Duration> {
        each_rel!(self, r => r.call_bound())
    }
    async fn with_lock_held<'a>(
        &'a self,
        lock_sql: &'a str,
        at_most: Duration,
        during: Pin<Box<dyn Future<Output = ()> + Send + 'a>>,
    ) -> Result<(), RelError> {
        each_rel!(self, r => r.with_lock_held(lock_sql, at_most, during).await)
    }
}

#[cfg_attr(
    not(any(
        feature = "registry-sqlite",
        feature = "registry-postgres",
        feature = "registry-mysql",
        feature = "registry-tokio-postgres"
    )),
    allow(
        unused_variables,
        reason = "with no relational driver built in, every arm but `Never` is compiled out"
    )
)]
impl RelationalTx for AnyTx<'_> {
    async fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, RelError> {
        each_tx!(self, t => t.execute(sql, params).await)
    }
    async fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Row>, RelError> {
        each_tx!(self, t => t.query(sql, params).await)
    }
    async fn erase_on_commit(&mut self) -> Result<(), RelError> {
        each_tx!(self, t => t.erase_on_commit().await)
    }
    async fn commit(self) -> Result<(), RelError> {
        each_tx!(self, t => t.commit().await)
    }
    async fn rollback(self) -> Result<(), RelError> {
        each_tx!(self, t => t.rollback().await)
    }
}

/// An opened backend. Use [`Handle::kv`] for backend-agnostic calls.
#[derive(Debug)]
pub struct Handle {
    id: &'static str,
    kv: AnyKv,
    blob: Option<AnyBlob>,
    rel: Option<AnyRel>,
    version_notes: Vec<String>,
    /// The needs named `kv.in_relational_transaction`.
    transactions: bool,
}

/// The capability a program names to be given [`Handle::transaction`].
const IN_TRANSACTION: &str = "kv.in_relational_transaction";

/// One transaction over a provider's database, for the program's own SQL and its keys together:
/// the key-value operations are [`KvTransaction`], the statements and `commit` / `rollback` are
/// [`RelationalTx`]. Made by [`Handle::transaction`]. Dropping it without `commit` rolls it back.
pub struct HandleTx<'a> {
    kv: &'a AnyKv,
    tx: AnyTx<'a>,
}

impl fmt::Debug for HandleTx<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HandleTx").finish_non_exhaustive()
    }
}

/// Run `$e` with `$k` the relational key-value store and `$t` its own kind of transaction.
macro_rules! in_tx {
    ($self:ident, $k:ident, $t:ident => $e:expr) => {
        match ($self.kv, &mut $self.tx) {
            #[cfg(feature = "registry-sqlite")]
            (AnyKv::Sqlite($k), AnyTx::Sqlite($t)) => $e,
            #[cfg(feature = "registry-sqlite")]
            (AnyKv::SqliteBounded($k), AnyTx::SqliteBounded($t)) => $e,
            #[cfg(feature = "registry-postgres")]
            (AnyKv::Postgres($k), AnyTx::Postgres($t)) => $e,
            #[cfg(feature = "registry-postgres")]
            (AnyKv::PostgresBounded($k), AnyTx::PostgresBounded($t)) => $e,
            #[cfg(feature = "registry-mysql")]
            (AnyKv::Mysql($k), AnyTx::Mysql($t)) => $e,
            #[cfg(feature = "registry-mysql")]
            (AnyKv::MysqlBounded($k), AnyTx::MysqlBounded($t)) => $e,
            #[cfg(feature = "registry-tokio-postgres")]
            (AnyKv::TokioPostgres($k), AnyTx::TokioPostgres($t)) => $e,
            #[cfg(feature = "registry-tokio-postgres")]
            (AnyKv::TokioPostgresBounded($k), AnyTx::TokioPostgresBounded($t)) => $e,
            // `transaction` pairs each store with its own transaction.
            _ => Err(KvTxError::Kv(KvError::Unsupported(
                IN_TRANSACTION.to_string(),
            ))),
        }
    };
}

#[cfg_attr(
    not(any(
        feature = "registry-sqlite",
        feature = "registry-postgres",
        feature = "registry-mysql",
        feature = "registry-tokio-postgres"
    )),
    allow(
        unused_variables,
        reason = "with no relational driver built in, every arm but the last is compiled out"
    )
)]
impl KvTransaction for HandleTx<'_> {
    fn backend(&self) -> &str {
        self.kv.backend()
    }
    async fn get(&mut self, key: &str) -> Result<Option<Vec<u8>>, KvTxError> {
        in_tx!(self, k, t => k.within(t).get(key).await)
    }
    async fn put(
        &mut self,
        key: &str,
        value: Vec<u8>,
        ttl: Option<Duration>,
    ) -> Result<(), KvTxError> {
        in_tx!(self, k, t => k.within(t).put(key, value, ttl).await)
    }
    async fn delete(&mut self, key: &str) -> Result<(), KvTxError> {
        in_tx!(self, k, t => k.within(t).delete(key).await)
    }
    async fn put_if_absent(
        &mut self,
        key: &str,
        value: Vec<u8>,
        ttl: Option<Duration>,
    ) -> Result<bool, KvTxError> {
        in_tx!(self, k, t => k.within(t).put_if_absent(key, value, ttl).await)
    }
    async fn compare_and_swap(
        &mut self,
        key: &str,
        expected: &[u8],
        new: Vec<u8>,
        ttl: Option<Duration>,
    ) -> Result<bool, KvTxError> {
        in_tx!(self, k, t => k.within(t).compare_and_swap(key, expected, new, ttl).await)
    }
    async fn compare_and_delete(&mut self, key: &str, expected: &[u8]) -> Result<bool, KvTxError> {
        in_tx!(self, k, t => k.within(t).compare_and_delete(key, expected).await)
    }
    async fn batch(&mut self, ops: &[BatchOp]) -> Result<bool, KvTxError> {
        in_tx!(self, k, t => k.within(t).batch(ops).await)
    }
    async fn ordered_scan(
        &mut self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<KeyPage, KvTxError> {
        in_tx!(self, k, t => k.within(t).ordered_scan(prefix, after, limit).await)
    }
    async fn ordered_scan_values(
        &mut self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<ValuePage, KvTxError> {
        in_tx!(self, k, t => k.within(t).ordered_scan_values(prefix, after, limit).await)
    }
}

impl RelationalTx for HandleTx<'_> {
    async fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, RelError> {
        self.tx.execute(sql, params).await
    }
    async fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Row>, RelError> {
        self.tx.query(sql, params).await
    }
    async fn erase_on_commit(&mut self) -> Result<(), RelError> {
        self.tx.erase_on_commit().await
    }
    async fn commit(self) -> Result<(), RelError> {
        self.tx.commit().await
    }
    async fn rollback(self) -> Result<(), RelError> {
        self.tx.rollback().await
    }
}

/// The key prefixes the key-value store keeps its own files under on the `fs` provider (`kvx/` the
/// current layout, `kv/` a directory written by 0.9.41 or earlier).
const RESERVED: [&str; 2] = ["kv", "kvx"];

/// Whether `key` is one of the reserved names or lies under one.
fn reserved(key: &str) -> Option<&'static str> {
    RESERVED.into_iter().find(|r| {
        key == *r
            || key
                .strip_prefix(r)
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

fn refuse(key: &str, prefix: &str) -> BlobError {
    BlobError::Backend(format!(
        "key `{key}` is under `{prefix}/`, which the registry keeps for the key-value store; choose another key"
    ))
}

/// The blob store of whichever provider was opened. It implements [`BlobBackend`], forwarding every
/// method, so a program's calls do not name a backend.
///
/// The keys `kv`, `kvx` and anything under `kv/` or `kvx/` are **reserved** on every provider, not
/// only on `fs` where the key-value store shares the directory: a program must not behave
/// differently by the id in its configuration. A call naming a reserved key returns
/// [`BlobError::Backend`] naming the prefix and touches nothing; a listing leaves reserved entries
/// out and refuses a prefix that lies inside a reserved one.
#[derive(Debug)]
pub struct AnyBlob {
    inner: OpendalBlob,
}

impl AnyBlob {
    /// The facts a matrix row for this backend is recorded under.
    pub fn config(&self) -> &Config {
        self.inner.config()
    }
}

fn check(key: &str) -> Result<(), BlobError> {
    match reserved(key) {
        Some(r) => Err(refuse(key, r)),
        None => Ok(()),
    }
}

impl BlobBackend for AnyBlob {
    fn backend(&self) -> &str {
        self.inner.backend()
    }
    fn version(&self) -> &str {
        self.inner.version()
    }
    fn max_value_size(&self) -> Option<u64> {
        self.inner.max_value_size()
    }
    fn key_layout(&self) -> KeyLayout {
        self.inner.key_layout()
    }
    async fn read(&self, key: &str) -> Result<Option<Vec<u8>>, BlobError> {
        check(key)?;
        self.inner.read(key).await
    }
    async fn write(&self, key: &str, bytes: Vec<u8>) -> Result<(), BlobError> {
        check(key)?;
        self.inner.write(key, bytes).await
    }
    async fn delete(&self, key: &str) -> Result<(), BlobError> {
        check(key)?;
        self.inner.delete(key).await
    }
    async fn delete_erased(&self, key: &str) -> Result<(), BlobError> {
        check(key)?;
        self.inner.delete_erased(key).await
    }
    async fn stat(&self, key: &str) -> Result<Option<Entry>, BlobError> {
        check(key)?;
        self.inner.stat(key).await
    }
    async fn list(
        &self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Page, BlobError> {
        // A prefix inside a reserved name (`kv/`, `kvx/a`) is refused; a shorter one (``, `k`) lists
        // everything else.
        if let Some(r) = reserved(prefix) {
            return Err(refuse(prefix, r));
        }
        let mut page = self.inner.list(prefix, after, limit).await?;
        page.entries.retain(|e| reserved(&e.key).is_none());
        Ok(page)
    }
    async fn create_exclusive(&self, key: &str, bytes: Vec<u8>) -> Result<bool, BlobError> {
        check(key)?;
        self.inner.create_exclusive(key, bytes).await
    }
    async fn replace_atomic(&self, key: &str, bytes: Vec<u8>) -> Result<(), BlobError> {
        check(key)?;
        self.inner.replace_atomic(key, bytes).await
    }
    async fn append(&self, key: &str, bytes: Vec<u8>) -> Result<(), BlobError> {
        check(key)?;
        self.inner.append(key, bytes).await
    }
    async fn read_range(
        &self,
        key: &str,
        offset: u64,
        len: u64,
    ) -> Result<Option<Vec<u8>>, BlobError> {
        check(key)?;
        self.inner.read_range(key, offset, len).await
    }
    async fn read_range_if(
        &self,
        key: &str,
        offset: u64,
        len: u64,
        tag: &str,
    ) -> Result<Option<Vec<u8>>, BlobError> {
        check(key)?;
        self.inner.read_range_if(key, offset, len, tag).await
    }
    async fn write_stream(&self, key: &str) -> Result<Box<dyn BlobSink>, BlobError> {
        check(key)?;
        self.inner.write_stream(key).await
    }
    async fn write_stream_atomic(&self, key: &str) -> Result<Box<dyn BlobSink>, BlobError> {
        check(key)?;
        self.inner.write_stream_atomic(key).await
    }
}

impl Handle {
    /// The id it was opened under.
    pub fn id(&self) -> &'static str {
        self.id
    }

    /// Where the server this handle opened is a newer **patch** of a recorded version, one line per
    /// surface: `postgres 16.16: unverified patch of verified 16.15`. Empty when every surface is
    /// exactly a recorded version. The rows that gated the open are the recorded version's; nothing
    /// was measured on the patch (what a patch is, per server family, is in `accepted_patch_of`).
    pub fn version_notes(&self) -> &[String] {
        &self.version_notes
    }

    /// The key-value store.
    pub fn kv(&self) -> &AnyKv {
        &self.kv
    }

    /// The blob store: `Some` exactly when the needs named a `blob.*` capability, so a program that
    /// asked for none is not handed one it did not gate on.
    pub fn blob(&self) -> Option<&AnyBlob> {
        self.blob.as_ref()
    }

    /// The relational database: `Some` exactly when the needs named a `rel.*` capability. Statements
    /// are written in the dialect it reports.
    pub fn rel(&self) -> Option<&AnyRel> {
        self.rel.as_ref()
    }

    /// Begin one transaction that holds the program's own SQL and its keys: both land on
    /// `commit`, or neither does. It runs on the connection pool of the key-value store, so the two
    /// are the same database by construction.
    ///
    /// Only a handle opened with `kv.in_relational_transaction` among its needs has it, which only
    /// the SQL providers can meet; any other returns [`RelError::Unsupported`]. Nothing retries: on
    /// a deadlock or serialisation error run the whole transaction again.
    ///
    /// ```no_run
    /// use persistant::kv::KvTransaction;
    /// use persistant::relational::{Isolation, RelationalTx, Value};
    /// # async fn f(handle: persistant::registry::Handle) -> Result<(), Box<dyn std::error::Error>> {
    /// let mut tx = handle.transaction(Isolation::ReadCommitted).await?;
    /// tx.execute("INSERT INTO users (name) VALUES ($1)", &[Value::Text("ada".into())])
    ///     .await?;
    /// tx.put("session/ada", b"open".to_vec(), None).await?;
    /// tx.commit().await?;
    /// # Ok(())
    /// # }
    /// ```
    #[cfg_attr(
        not(any(
            feature = "registry-sqlite",
            feature = "registry-postgres",
            feature = "registry-mysql",
            feature = "registry-tokio-postgres"
        )),
        allow(
            unused_variables,
            unreachable_code,
            reason = "with no relational driver built in, only the refusing arm is compiled"
        )
    )]
    pub async fn transaction(&self, isolation: Isolation) -> Result<HandleTx<'_>, RelError> {
        let unsupported = || RelError::Unsupported(IN_TRANSACTION.to_string());
        if !self.transactions {
            return Err(unsupported());
        }
        let tx = match &self.kv {
            AnyKv::Blob(_) => return Err(unsupported()),
            #[cfg(feature = "registry-redis")]
            AnyKv::Redis(_) => return Err(unsupported()),
            #[cfg(feature = "registry-sqlite")]
            AnyKv::Sqlite(k) => AnyTx::Sqlite(k.backend_handle().begin(isolation).await?),
            #[cfg(feature = "registry-sqlite")]
            AnyKv::SqliteBounded(k) => {
                AnyTx::SqliteBounded(k.backend_handle().begin(isolation).await?)
            }
            #[cfg(feature = "registry-postgres")]
            AnyKv::Postgres(k) => AnyTx::Postgres(k.backend_handle().begin(isolation).await?),
            #[cfg(feature = "registry-postgres")]
            AnyKv::PostgresBounded(k) => {
                AnyTx::PostgresBounded(k.backend_handle().begin(isolation).await?)
            }
            #[cfg(feature = "registry-mysql")]
            AnyKv::Mysql(k) => AnyTx::Mysql(k.backend_handle().begin(isolation).await?),
            #[cfg(feature = "registry-mysql")]
            AnyKv::MysqlBounded(k) => {
                AnyTx::MysqlBounded(k.backend_handle().begin(isolation).await?)
            }
            #[cfg(feature = "registry-tokio-postgres")]
            AnyKv::TokioPostgres(k) => {
                AnyTx::TokioPostgres(k.backend_handle().begin(isolation).await?)
            }
            #[cfg(feature = "registry-tokio-postgres")]
            AnyKv::TokioPostgresBounded(k) => {
                AnyTx::TokioPostgresBounded(k.backend_handle().begin(isolation).await?)
            }
        };
        Ok(HandleTx { kv: &self.kv, tx })
    }

    /// The key-value store, owned: for a consumer that is generic over `K: KvBackend` and keeps the
    /// store (the handle's id is dropped; read it with [`Handle::id`] first if it is wanted).
    pub fn into_kv(self) -> AnyKv {
        self.kv
    }
}

/// Open the backend `id` (the string the program stored in its configuration) at `endpoint`.
///
/// The gate is checked **twice**: before anything is touched (the recorded matrix against `needs`),
/// and again for the backend actually opened (its own name and version, so a driver or library that
/// moved off the recorded rows is refused). Either failure is [`OpenError::Unmet`] with the unmet
/// ids; a wrong kind of endpoint is refused before any I/O.
pub async fn open_named(
    id: &str,
    endpoint: &Endpoint,
    needs: &ProviderNeeds,
) -> Result<Handle, OpenError> {
    open_named_with(id, endpoint, needs, &OpenOptions::new()).await
}

/// As [`open_named`], with [`OpenOptions`]. If the needs include `kv.bounded_call`, a
/// `call_bound` is required ([`OpenError::BoundRequired`], before any I/O); with one, the backend is
/// opened through `persistant_sqlx::Bounded` and the second gate reads the bound back from the
/// backend actually opened.
pub async fn open_named_with(
    id: &str,
    endpoint: &Endpoint,
    needs: &ProviderNeeds,
    options: &OpenOptions,
) -> Result<Handle, OpenError> {
    let m = matrix();
    let all = specs();
    let Some(spec) = all.iter().find(|s| s.id == id) else {
        return Err(OpenError::UnknownBackend {
            id: id.to_string(),
            known: all.iter().map(|s| s.id).collect(),
        });
    };
    if wants_bound(needs) && options.call_bound.is_none() {
        return Err(OpenError::BoundRequired { id: spec.id });
    }
    if options.call_bound.is_some()
        && matches!(spec.id, "memory" | "fs" | "fs-durable" | "redis" | "valkey")
    {
        return Err(OpenError::BoundUnsupported { id: spec.id });
    }
    if options.owner_only && !matches!(spec.id, "fs" | "fs-durable") {
        return Err(OpenError::OwnerOnlyUnsupported { id: spec.id });
    }
    if options.executable && !matches!(spec.id, "fs" | "fs-durable") {
        return Err(OpenError::ExecutableUnsupported { id: spec.id });
    }
    if options.live_check && spec.rel.is_none() {
        return Err(OpenError::LiveCheckUnsupported { id: spec.id });
    }
    #[cfg(any(feature = "registry-postgres", feature = "registry-mysql"))]
    if options.tls.is_some() && !matches!(spec.id, "postgres" | "mysql" | "mariadb") {
        return Err(OpenError::TlsUnsupported { id: spec.id });
    }
    #[cfg(feature = "registry-redis")]
    if options.redis.is_some() && !matches!(spec.id, "redis" | "valkey") {
        return Err(OpenError::RedisOptionsUnsupported { id: spec.id });
    }
    #[cfg(feature = "registry-tokio-postgres")]
    if options.tokio_postgres.is_some() && spec.id != TOKIO_PG {
        return Err(OpenError::TokioPostgresOptionsUnsupported { id: spec.id });
    }
    let want = (spec.endpoint)();
    if !endpoint.fits(&want)? {
        return Err(OpenError::WrongEndpoint {
            id: spec.id,
            wanted: want,
            got: endpoint.kind(),
        });
    }
    let kinds = kinds_named(needs);
    let mut planned = surfaces_for(spec, m, options.call_bound.is_some(), &kinds);
    if options.owner_only {
        // The blob store will be opened owner-only, so the `file_mode` rows apply to it.
        for (_, surface) in planned.iter_mut().filter(|(k, _)| *k == Kind::Blob) {
            surface.config = surface.config.clone().with("file_mode", "owner_only");
        }
    }
    let p = provider_of(spec, planned);
    provider::providers(std::slice::from_ref(&p), needs, m).map_err(OpenError::Unmet)?;
    let kv = open_kv(spec.id, endpoint, options).await?;
    let found = registry_backend(spec.id, kv.backend());
    if found != spec.kv_backend {
        return Err(OpenError::ServerMismatch { id: spec.id, found });
    }
    let blob = if kinds.contains(&Kind::Blob) {
        Some(open_blob(spec.id, endpoint, options)?)
    } else {
        None
    };
    let rel = if kinds.contains(&Kind::Rel) {
        Some(open_rel(spec.id, endpoint, options).await?)
    } else {
        None
    };
    if options.live_check {
        // The program's needs may not name a relational capability: then the handle has no `rel`, and
        // the check runs on a connection of its own that is dropped afterwards.
        let own;
        let db: &AnyRel = match &rel {
            Some(r) => r,
            None => {
                own = open_rel(spec.id, endpoint, options).await?;
                &own
            }
        };
        run_live_check(db)
            .await
            .map_err(|reason| OpenError::LiveCheck {
                id: spec.id,
                reason,
            })?;
    }
    // Again, for what was actually opened: one surface per kind the needs name, from the real
    // `backend()` / `version()` / config of that object.
    let kv_surface = Surface::new(
        registry_backend(spec.id, kv.backend()),
        kv.version(),
        with_bound(
            &surface_for(spec, m, kv.call_bound().is_some()).config,
            kv.call_bound().is_some(),
        ),
    );
    let mut opened: Vec<(Kind, Surface)> = Vec::new();
    if kinds.contains(&Kind::Kv) {
        opened.push((Kind::Kv, kv_surface.clone()));
    }
    if let Some(b) = &blob {
        opened.push((
            Kind::Blob,
            Surface::new(b.backend(), b.version(), b.config().clone()),
        ));
    }
    if let Some(r) = &rel {
        // The `dialect` fact is the SQL dialect (`sqlite`), not the backend's name: `sqlite-full` is
        // the same dialect as `sqlite`, and its recorded rows say `dialect=sqlite` (0.18.12 used the
        // name, so every `rel.*` need on `sqlite-full` was refused `NoRow` at open).
        let dialect = r.dialect().to_string();
        opened.push((
            Kind::Rel,
            Surface::new(
                registry_backend(spec.id, r.backend()),
                r.version(),
                Config::new().with("dialect", dialect),
            ),
        ));
    }
    let opened_names: Vec<(Kind, String, String)> = opened
        .iter()
        .map(|(k, sf)| (*k, sf.backend.clone(), sf.version.clone()))
        .collect();
    // A server that is a newer patch of a recorded version is matched against that version's rows
    // (and says so); anything else keeps the version it reported and is refused below.
    let mut version_notes = Vec::new();
    for (_, surface) in &mut opened {
        let recorded: Vec<&str> = m
            .rows()
            .iter()
            .filter(|r| r.backend == surface.backend)
            .map(|r| r.version.as_str())
            .collect();
        if recorded.contains(&surface.version.as_str()) {
            continue;
        }
        if let Some(base) = accepted_patch_of(&surface.backend, &surface.version, &recorded) {
            version_notes.push(format!(
                "{} {}: unverified patch of verified {base}",
                surface.backend, surface.version
            ));
            surface.version = base;
        }
    }
    let declared = weakest_declared(&opened);
    let actual = Provider::new(
        spec.id,
        opened.into_iter().map(|(_, surface)| surface).collect(),
        declared,
        p.endpoint().clone(),
    );
    provider::providers(std::slice::from_ref(&actual), needs, m)
        .map_err(|u| OpenError::Unmet(explain_unmet(u, &opened_names, m)))?;
    Ok(Handle {
        id: spec.id,
        kv,
        blob,
        rel,
        version_notes,
        transactions: needs.ids().iter().any(|i| i.as_str() == IN_TRANSACTION),
    })
}

/// The recorded version that `opened` is a newer **patch** of, if it is one (`None`: refuse).
///
/// What a patch is depends on the server family, by the number of leading components that name the
/// release series: **PostgreSQL** (10 and later) numbers `major.patch`, so `16.16` is a patch of
/// `16.15` (series `16`); **MySQL, MariaDB, Redis and Valkey** number `major.minor.patch`, so `8.4.12` is a patch
/// of `8.4.11` (series `8.4`). The driver prefix before a `+` (`0.18+16.15`) must be identical.
/// Accepted: same series, a patch **higher** than a recorded one (the newest such recorded version
/// is the base). Refused: a new series (minor or major up), a patch lower than every recorded one
/// in its series, an equal one (exact matches never get here), and any other backend or a version
/// that is not plain dotted numbers (`17beta1`).
fn accepted_patch_of(backend: &str, opened: &str, recorded: &[&str]) -> Option<String> {
    let family = backend.rsplit(':').next().unwrap_or(backend);
    let series = match family {
        "postgres" | "tokio-postgres" => 1,
        "mysql" | "mariadb" | "redis" | "valkey" => 2,
        _ => return None,
    };
    let split = |v: &str| -> Option<(String, Vec<u64>)> {
        let (prefix, server) = v.rsplit_once('+').unwrap_or(("", v));
        let nums = server
            .split('.')
            .map(|p| p.parse::<u64>().ok())
            .collect::<Option<Vec<_>>>()?;
        (nums.len() == series + 1).then(|| (prefix.to_string(), nums))
    };
    let (prefix, want) = split(opened)?;
    recorded
        .iter()
        .filter_map(|r| split(r).map(|(p, n)| (*r, p, n)))
        .filter(|(_, p, n)| {
            *p == prefix && n[..series] == want[..series] && n[series] < want[series]
        })
        .max_by_key(|(_, _, n)| n[series])
        .map(|(r, _, _)| r.to_string())
}

/// Open the blob store of provider `id`: the same directory the key-value store sits on for `fs`, a
/// store of its own for `memory`. The scratch directory is the one the key-value store uses.
fn open_blob(id: &str, endpoint: &Endpoint, options: &OpenOptions) -> Result<AnyBlob, OpenError> {
    let open = |e: &dyn fmt::Display| OpenError::Open(e.to_string());
    let inner = match (id, endpoint) {
        ("memory", _) => OpendalBlob::memory().map_err(|e| open(&e))?,
        ("fs" | "fs-durable", Endpoint::Path(root)) => {
            let mut scratch = root.clone().into_os_string();
            scratch.push(".persistant-atomic");
            let mut b =
                OpendalBlob::fs(root, Some(&PathBuf::from(scratch))).map_err(|e| open(&e))?;
            if id == "fs-durable" {
                b = b.sync_directories();
            }
            if options.owner_only {
                b = b.owner_only();
            }
            if options.executable {
                b = b.executable();
            }
            b
        }
        _ => return Err(OpenError::Open(format!("no blob opener for `{id}`"))),
    };
    Ok(AnyBlob { inner })
}

/// Connect under `options`' TLS policy if it has one, else as the URL says.
#[cfg(feature = "registry-postgres")]
async fn connect_pg(url: &str, options: &OpenOptions) -> Result<PgBackend, RelError> {
    match &options.tls {
        None => PgBackend::connect(url).await,
        Some(tls) => {
            let with = ConnectOptions::default().with_tls(tls.clone());
            PgBackend::connect_with(&ConnectionSecret::literal(url), &with).await
        }
    }
}

/// Connect under `options`' TLS policy if it has one, else as the URL says.
#[cfg(feature = "registry-mysql")]
async fn connect_mysql(url: &str, options: &OpenOptions) -> Result<MysqlBackend, RelError> {
    match &options.tls {
        None => MysqlBackend::connect(url).await,
        Some(tls) => {
            let with = ConnectOptions::default().with_tls(tls.clone());
            MysqlBackend::connect_with(&ConnectionSecret::literal(url), &with).await
        }
    }
}

/// Connect with `options.tokio_postgres` if it is given, else as the URL says.
#[cfg(feature = "registry-tokio-postgres")]
async fn connect_tokio_pg(url: &str, options: &OpenOptions) -> Result<TokioPgBackend, RelError> {
    match &options.tokio_postgres {
        None => TokioPgBackend::connect(url).await,
        Some(with) => TokioPgBackend::connect_with(&ConnectionSecret::literal(url), with).await,
    }
}

/// Open the relational database of provider `id`, plain or through `Bounded`. The tables of the
/// key-value store were created first (by [`open_kv`]), so a bound never covers setup.
#[allow(
    deprecated,
    reason = "`Endpoint::Url` is deprecated (0.17.0); the registry still accepts it until it is removed"
)]
async fn open_rel(
    id: &str,
    endpoint: &Endpoint,
    options: &OpenOptions,
) -> Result<AnyRel, OpenError> {
    let bound = options.call_bound;
    #[cfg(any(
        feature = "registry-sqlite",
        feature = "registry-postgres",
        feature = "registry-mysql",
        feature = "registry-tokio-postgres"
    ))]
    let open = |e: &dyn fmt::Display| OpenError::Open(e.to_string());
    match (id, endpoint) {
        #[cfg(feature = "registry-sqlite")]
        ("sqlite" | "sqlite-full" | "sqlite-secure", Endpoint::Path(file)) => {
            let db = if id == "sqlite-full" {
                SqliteBackend::open_durable(file).await
            } else if id == "sqlite-secure" {
                SqliteBackend::open_secure(file).await
            } else {
                SqliteBackend::open(file).await
            }
            .map_err(|e| open(&e))?;
            Ok(match bound {
                None => AnyRel::Sqlite(db),
                Some(b) => AnyRel::SqliteBounded(Bounded::new(db, b)),
            })
        }
        #[cfg(feature = "registry-postgres")]
        ("postgres", Endpoint::Url(_) | Endpoint::Secret(_)) => {
            let url = endpoint.url()?.unwrap_or_default();
            let db = connect_pg(&url, options).await.map_err(|e| open(&e))?;
            Ok(match bound {
                None => AnyRel::Postgres(db),
                Some(b) => AnyRel::PostgresBounded(Bounded::new(db, b)),
            })
        }
        #[cfg(feature = "registry-mysql")]
        ("mysql" | "mariadb", Endpoint::Url(_) | Endpoint::Secret(_)) => {
            let url = endpoint.url()?.unwrap_or_default();
            let db = connect_mysql(&url, options).await.map_err(|e| open(&e))?;
            Ok(match bound {
                None => AnyRel::Mysql(db),
                Some(b) => AnyRel::MysqlBounded(Bounded::new(db, b)),
            })
        }
        #[cfg(feature = "registry-tokio-postgres")]
        (TOKIO_PG, Endpoint::Url(_) | Endpoint::Secret(_)) => {
            let url = endpoint.url()?.unwrap_or_default();
            let db = connect_tokio_pg(&url, options)
                .await
                .map_err(|e| open(&e))?;
            Ok(match bound {
                None => AnyRel::TokioPostgres(db),
                Some(b) => AnyRel::TokioPostgresBounded(Bounded::new(db, b)),
            })
        }
        _ => {
            let _ = (endpoint, bound);
            Err(OpenError::Open(format!("no relational opener for `{id}`")))
        }
    }
}

/// Open the key-value store of provider `id`. With a `bound`, the database backends are opened
/// through `Bounded`; the tables are created first through an unbounded connection, because the DDL
/// of a first open can outlast any bound short enough to be useful and what is bounded is the
/// program's calls, not setup.
#[allow(
    deprecated,
    reason = "`Endpoint::Url` is deprecated (0.17.0); the registry still accepts it until it is removed"
)]
async fn open_kv(id: &str, endpoint: &Endpoint, options: &OpenOptions) -> Result<AnyKv, OpenError> {
    let bound = options.call_bound;
    let open = |e: &dyn fmt::Display| OpenError::Open(e.to_string());
    match (id, endpoint) {
        ("memory", _) => Ok(AnyKv::Blob(KvOnBlob::new(
            OpendalBlob::memory().map_err(|e| open(&e))?,
        ))),
        ("fs" | "fs-durable", Endpoint::Path(root)) => {
            let mut scratch = root.clone().into_os_string();
            scratch.push(".persistant-atomic");
            let scratch = PathBuf::from(scratch);
            let make_dir = |dir: &std::path::Path| {
                if options.owner_only {
                    persistant_core::owner_only::create_dir_all(dir)
                } else {
                    std::fs::create_dir_all(dir)
                }
            };
            make_dir(root).map_err(|e| open(&e))?;
            make_dir(&scratch).map_err(|e| open(&e))?;
            let mut b = OpendalBlob::fs(root, Some(&scratch)).map_err(|e| open(&e))?;
            if options.owner_only {
                b = b.owner_only();
            }
            if id == "fs-durable" {
                b = b.sync_directories();
            }
            let kv = KvOnBlob::new(b);
            // A directory written by 0.9.41 or earlier holds raw `kv/<key>` files: move them to
            // the hex layout (nothing is overwritten; repeating it is harmless).
            kv.migrate_raw_layout().await.map_err(|e| open(&e))?;
            Ok(AnyKv::Blob(kv))
        }
        #[cfg(feature = "registry-sqlite")]
        ("sqlite" | "sqlite-full" | "sqlite-secure", Endpoint::Path(file)) => {
            let durable = id == "sqlite-full";
            let secure = id == "sqlite-secure";
            let connect = || async {
                if durable {
                    SqliteBackend::open_durable(file).await
                } else if secure {
                    SqliteBackend::open_secure(file).await
                } else {
                    SqliteBackend::open(file).await
                }
                .map_err(|e| open(&e))
            };
            let db = connect().await?;
            let kv = KvOnRelational::open(db).await.map_err(|e| open(&e))?;
            match bound {
                None => Ok(AnyKv::Sqlite(kv)),
                Some(b) => {
                    drop(kv);
                    let db = Bounded::new(connect().await?, b);
                    Ok(AnyKv::SqliteBounded(
                        KvOnRelational::open(db).await.map_err(|e| open(&e))?,
                    ))
                }
            }
        }
        #[cfg(feature = "registry-postgres")]
        ("postgres", Endpoint::Url(_) | Endpoint::Secret(_)) => {
            let url = endpoint.url()?.unwrap_or_default();
            let db = connect_pg(&url, options).await.map_err(|e| open(&e))?;
            let kv = KvOnRelational::open(db).await.map_err(|e| open(&e))?;
            match bound {
                None => Ok(AnyKv::Postgres(kv)),
                Some(b) => {
                    drop(kv);
                    let db = connect_pg(&url, options).await.map_err(|e| open(&e))?;
                    Ok(AnyKv::PostgresBounded(
                        KvOnRelational::open(Bounded::new(db, b))
                            .await
                            .map_err(|e| open(&e))?,
                    ))
                }
            }
        }
        #[cfg(feature = "registry-mysql")]
        ("mysql" | "mariadb", Endpoint::Url(_) | Endpoint::Secret(_)) => {
            let url = endpoint.url()?.unwrap_or_default();
            let db = connect_mysql(&url, options).await.map_err(|e| open(&e))?;
            let kv = KvOnRelational::open(db).await.map_err(|e| open(&e))?;
            match bound {
                None => Ok(AnyKv::Mysql(kv)),
                Some(b) => {
                    drop(kv);
                    let db = connect_mysql(&url, options).await.map_err(|e| open(&e))?;
                    Ok(AnyKv::MysqlBounded(
                        KvOnRelational::open(Bounded::new(db, b))
                            .await
                            .map_err(|e| open(&e))?,
                    ))
                }
            }
        }
        #[cfg(feature = "registry-tokio-postgres")]
        (TOKIO_PG, Endpoint::Url(_) | Endpoint::Secret(_)) => {
            let url = endpoint.url()?.unwrap_or_default();
            let db = connect_tokio_pg(&url, options)
                .await
                .map_err(|e| open(&e))?;
            let kv = KvOnRelational::open(db).await.map_err(|e| open(&e))?;
            match bound {
                None => Ok(AnyKv::TokioPostgres(kv)),
                Some(b) => {
                    drop(kv);
                    let db = connect_tokio_pg(&url, options)
                        .await
                        .map_err(|e| open(&e))?;
                    Ok(AnyKv::TokioPostgresBounded(
                        KvOnRelational::open(Bounded::new(db, b))
                            .await
                            .map_err(|e| open(&e))?,
                    ))
                }
            }
        }
        #[cfg(feature = "registry-redis")]
        ("redis" | "valkey", Endpoint::Url(_) | Endpoint::Secret(_)) => {
            let url = endpoint.url()?.unwrap_or_default();
            let redis = options.redis.clone().unwrap_or_default();
            Ok(AnyKv::Redis(
                RedisKv::open_with(&url, redis)
                    .await
                    .map_err(|e| open(&e))?,
            ))
        }
        _ => {
            let _ = bound;
            Err(OpenError::Open(format!("no opener for `{id}`")))
        }
    }
}

/// Say what an unmet second gate looked up. The rows are matched on what was actually opened (its
/// backend and version, read at run time), so a backend or library that moved off the recorded
/// rows reads as `unverified(no row)` for every need. For each unverified need of a kind whose
/// opened `(kind, backend, version)` has no recorded row, the reason becomes
/// `no row for X; nearest recorded Y`, from the surface of that need's own kind. The provider's
/// name and the outcome are unchanged: still [`OpenError::Unmet`], still refused.
fn explain_unmet(mut u: Unmet, opened: &[(Kind, String, String)], m: &Matrix) -> Unmet {
    for p in &mut u.providers {
        let mut reasons: Vec<(CapabilityId, String)> = Vec::new();
        for (id, _) in &p.missing {
            let Some((_, backend, version)) =
                opened.iter().find(|(k, _, _)| *k == kind_of(id.as_str()))
            else {
                continue;
            };
            let recorded: Vec<&str> = m
                .rows()
                .iter()
                .filter(|r| r.backend == *backend)
                .map(|r| r.version.as_str())
                .collect();
            if recorded.contains(&version.as_str()) {
                continue;
            }
            let why = match nearest_recorded(&recorded, version) {
                Some(near) => format!("no row for {version}; nearest recorded {near}"),
                None => format!("no row for {version}; none recorded"),
            };
            reasons.push((id.clone(), why));
        }
        for (id, why) in reasons {
            match p.unverified.iter_mut().find(|(i, _)| *i == id) {
                Some(slot) => slot.1 = why,
                None => p.unverified.push((id, why)),
            }
        }
    }
    u
}

/// The version's digit runs, as numbers: `0.18+3.54.1` is `[0, 18, 3, 54, 1]`.
fn version_key(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse().unwrap_or(u64::MAX))
        .collect()
}

/// Of the recorded versions, the newest that is not newer than `opened`; if all are newer, the
/// oldest of them. `None` when nothing is recorded.
fn nearest_recorded(recorded: &[&str], opened: &str) -> Option<String> {
    let want = version_key(opened);
    let mut sorted: Vec<&str> = recorded.to_vec();
    sorted.sort_by_key(|v| version_key(v));
    sorted.dedup();
    sorted
        .iter()
        .rev()
        .find(|v| version_key(v) <= want)
        .or_else(|| sorted.first())
        .map(|v| (*v).to_string())
}

#[cfg(all(test, feature = "registry-sqlite"))]
mod version_key_tests {
    use super::*;

    /// A newer bundled SQLite than any recorded row (auditant, 2026-11-19: libsqlite3-sys 0.40.0
    /// is 3.54.1, the rows say 3.51.3): refused, and the message says why and what is recorded.
    #[test]
    fn a_newer_version_than_any_row_is_refused_and_named() {
        let m = Matrix::parse(include_str!("../matrix/sqlx-sqlite.tsv")).unwrap();
        let backend = "kv-on-relational:sqlite";
        let need = ProviderNeeds::new(
            vec![CapabilityId::new("kv.get").unwrap()],
            Durability::Volatile,
        );
        let facts = Config::new().with("dialect", "sqlite");
        let recorded_version = m
            .rows()
            .iter()
            .find(|r| r.backend == backend)
            .unwrap()
            .version
            .clone();
        let try_version = |v: &str| {
            let p = Provider::new(
                "sqlite",
                vec![Surface::new(backend, v, facts.clone())],
                None,
                EndpointSpec::None,
            );
            provider::providers(std::slice::from_ref(&p), &need, &m)
                .map(|_| ())
                .map_err(|u| {
                    let opened = [(Kind::Kv, backend.to_string(), v.to_string())];
                    explain_unmet(u, &opened, &m).to_string()
                })
        };
        // Control: the recorded version is accepted.
        assert_eq!(try_version(&recorded_version), Ok(()));
        // The known-bad case: a newer one.
        // Newer than any recorded row, whatever has been recorded since: the nearest is the newest.
        let newest = m
            .rows()
            .iter()
            .filter(|r| r.backend == backend)
            .map(|r| r.version.as_str())
            .max_by_key(|v| version_key(v))
            .unwrap()
            .to_string();
        // The crate's own MAJOR.MINOR, as the rows carry it, so a version stamp does not break this.
        let newer = concat!(
            env!("CARGO_PKG_VERSION_MAJOR"),
            ".",
            env!("CARGO_PKG_VERSION_MINOR"),
            "+3.999.0"
        );
        let text = try_version(newer).unwrap_err();
        assert!(
            text.contains(&format!("no row for {newer}; nearest recorded {newest}")),
            "{text}"
        );
        assert!(text.contains("kv.get unverified("), "{text}");
        // An older bundled SQLite than the recorded one (3.51.3, whose rows 0.30.0 dropped): no row either.
        let older = concat!(
            env!("CARGO_PKG_VERSION_MAJOR"),
            ".",
            env!("CARGO_PKG_VERSION_MINOR"),
            "+3.51.3"
        );
        let text = try_version(older).unwrap_err();
        assert!(text.contains(&format!("no row for {older}")), "{text}");
        // The provider keeps its name: callers match on it.
        assert!(text.contains("[sqlite:"), "{text}");
    }

    #[test]
    fn nearest_recorded_picks_the_newest_not_newer_else_the_oldest() {
        let r = ["0.18+3.51.3", "0.18+3.54.1", "0.18+3.9.0"];
        assert_eq!(
            nearest_recorded(&r, "0.18+3.52.0").as_deref(),
            Some("0.18+3.51.3")
        );
        assert_eq!(
            nearest_recorded(&r, "0.18+3.60.0").as_deref(),
            Some("0.18+3.54.1")
        );
        assert_eq!(
            nearest_recorded(&r, "0.18+3.1.0").as_deref(),
            Some("0.18+3.9.0"),
            "all newer: the oldest"
        );
        assert_eq!(nearest_recorded(&[], "1"), None);
    }
}

#[cfg(test)]
mod server_patch_tests {
    use super::*;

    fn recorded(tsv: &str, backend: &str) -> Vec<String> {
        let m = Matrix::parse(tsv).unwrap();
        let mut v: Vec<String> = m
            .rows()
            .iter()
            .filter(|r| r.backend == backend)
            .map(|r| r.version.clone())
            .collect();
        v.sort();
        v.dedup();
        v
    }

    fn check(backend: &str, tsv: &str, opened: &str) -> Option<String> {
        let rec = recorded(tsv, backend);
        let refs: Vec<&str> = rec.iter().map(String::as_str).collect();
        assert!(!refs.is_empty(), "no rows for {backend}");
        accepted_patch_of(backend, opened, &refs)
    }

    const PG: &str = include_str!("../matrix/sqlx-postgres.tsv");
    const MY: &str = include_str!("../matrix/sqlx-mysql.tsv");
    const MA: &str = include_str!("../matrix/sqlx-mariadb.tsv");

    #[test]
    fn postgres_patch_up_is_accepted_everything_else_refused() {
        let b = "kv-on-relational:postgres";
        let base = recorded(PG, b).pop().unwrap(); // 0.18+16.15 at the time of writing
        let (pre, ver) = base.rsplit_once('+').unwrap();
        let (major, patch) = ver.split_once('.').unwrap();
        let (major, patch): (u64, u64) = (major.parse().unwrap(), patch.parse().unwrap());
        // Boundary: patch up.
        assert_eq!(
            check(b, PG, &format!("{pre}+{major}.{}", patch + 1)),
            Some(base.clone())
        );
        // Boundary: minor up (PostgreSQL's next series is the next major).
        assert_eq!(check(b, PG, &format!("{pre}+{}.0", major + 1)), None);
        assert_eq!(check(b, PG, &format!("{pre}+{}.{patch}", major + 1)), None);
        // Boundary: major down.
        assert_eq!(check(b, PG, &format!("{pre}+{}.{patch}", major - 1)), None);
        // Boundary: patch down (older than any recorded patch of the series).
        if patch > 0 {
            assert_eq!(check(b, PG, &format!("{pre}+{major}.{}", patch - 1)), None);
        }
        // Control: the recorded version itself is not "a patch of" itself (exact match is handled
        // before this is asked).
        assert_eq!(check(b, PG, &base_server(&base, pre)), None);
        // A different driver prefix never matches.
        assert_eq!(check(b, PG, &format!("9.9+{major}.{}", patch + 1)), None);
    }

    fn base_server(base: &str, pre: &str) -> String {
        format!("{pre}+{}", base.rsplit_once('+').unwrap().1)
    }

    #[test]
    fn mysql_and_mariadb_patch_up_minor_up_major_up_patch_down() {
        for (b, tsv) in [
            ("kv-on-relational:mysql", MY),
            ("kv-on-relational:mariadb", MA),
        ] {
            let base = recorded(tsv, b).pop().unwrap();
            let (pre, ver) = base.rsplit_once('+').unwrap();
            let n: Vec<u64> = ver.split('.').map(|p| p.parse().unwrap()).collect();
            let v = |a: u64, b: u64, c: u64| format!("{pre}+{a}.{b}.{c}");
            assert_eq!(
                check(b, tsv, &v(n[0], n[1], n[2] + 1)),
                Some(base.clone()),
                "{b}"
            );
            assert_eq!(check(b, tsv, &v(n[0], n[1] + 1, 0)), None, "{b} minor up");
            assert_eq!(
                check(b, tsv, &v(n[0], n[1] + 1, n[2] + 1)),
                None,
                "{b} minor up, patch up"
            );
            assert_eq!(check(b, tsv, &v(n[0] + 1, 0, 0)), None, "{b} major up");
            if n[2] > 0 {
                assert_eq!(
                    check(b, tsv, &v(n[0], n[1], n[2] - 1)),
                    None,
                    "{b} patch down"
                );
            }
        }
    }

    #[test]
    fn the_newest_recorded_patch_not_newer_is_the_base() {
        let r = ["0.18+8.4.9", "0.18+8.4.11", "0.18+8.0.40"];
        let f = |o| accepted_patch_of("mysql", o, &r);
        assert_eq!(f("0.18+8.4.10").as_deref(), Some("0.18+8.4.9"));
        assert_eq!(f("0.18+8.4.12").as_deref(), Some("0.18+8.4.11"));
        assert_eq!(f("0.18+8.4.8"), None);
        assert_eq!(f("0.18+8.0.41").as_deref(), Some("0.18+8.0.40"));
    }

    #[test]
    fn redis_and_valkey_take_a_newer_patch_and_no_newer_minor() {
        for b in ["redis", "valkey"] {
            let f = |o| accepted_patch_of(b, o, &["8.1.13"]);
            assert_eq!(f("8.1.14").as_deref(), Some("8.1.13"), "{b}");
            assert_eq!(f("8.1.12"), None, "{b} patch down");
            assert_eq!(f("8.2.0"), None, "{b} minor up");
        }
    }

    #[test]
    fn other_backends_and_odd_versions_are_refused() {
        let r = ["0.18+3.51.3"];
        assert_eq!(
            accepted_patch_of("kv-on-relational:sqlite", "0.18+3.51.4", &r),
            None
        );
        assert_eq!(accepted_patch_of("postgres", "17beta1", &["16.15"]), None);
        // A three-part Postgres version has no series meaning here.
        assert_eq!(accepted_patch_of("postgres", "16.16.1", &["16.15"]), None);
        // The relational backend's bare version (no `+`) works the same way.
        assert_eq!(
            accepted_patch_of("postgres", "16.16", &["16.15"]).as_deref(),
            Some("16.15")
        );
    }
}
