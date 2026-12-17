// SPDX-License-Identifier: MIT OR Apache-2.0
//! The logic behind the `persistant-migrate` command: reading a directory of migrations and comparing
//! it with a database ledger. The commands themselves are in `main.rs`.
//!
//! A directory holds `NNN_name.up.sql` files (with `NNN_name.down.sql` partners) or plain
//! `NNN_name.sql`. The ledger is sqlx's own `_sqlx_migrations`, so a database can be handled by this
//! tool or by `sqlx migrate run` interchangeably. **Down files are read and checked for pairing, never
//! run**: [`Migrates`](persistant_relational::Migrates) has no undo.

#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

use persistant_relational::Migration;
use persistant_relational::catalog::{self, Snapshot};
use sha2::{Digest, Sha384};
use std::path::Path;

/// Why a directory could not be turned into migrations.
#[derive(Debug)]
pub enum LoadError {
    /// The directory or a file in it could not be read or parsed.
    Read(String),
    /// A `.down.sql` file has no `.up.sql` partner of the same version.
    UnpairedDown {
        /// The version.
        version: i64,
    },
    /// The migrations cannot be run as they stand (see [`persistant_sqlx::FromSqlxError`]).
    Unsupported(persistant_sqlx::FromSqlxError),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::Read(m) => write!(f, "reading the migrations: {m}"),
            LoadError::UnpairedDown { version } => {
                write!(f, "migration {version} has a .down.sql but no .up.sql")
            }
            LoadError::Unsupported(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for LoadError {}

/// The migrations in `dir`, in version order. Each down file must pair with an up file.
pub async fn load_dir(dir: &Path) -> Result<Vec<Migration>, LoadError> {
    let entries = std::fs::read_dir(dir).map_err(|e| LoadError::Read(e.to_string()))?;
    let mut ups = Vec::new();
    let mut downs = Vec::new();
    for entry in entries {
        let name = entry
            .map_err(|e| LoadError::Read(e.to_string()))?
            .file_name()
            .to_string_lossy()
            .into_owned();
        let version = name.split('_').next().and_then(|v| v.parse::<i64>().ok());
        if let Some(v) = version {
            if name.ends_with(".down.sql") {
                downs.push(v);
            } else if name.ends_with(".sql") {
                ups.push(v);
            }
        }
    }
    if let Some(&version) = downs.iter().find(|d| !ups.contains(d)) {
        return Err(LoadError::UnpairedDown { version });
    }
    let migrator = sqlx::migrate::Migrator::new(dir)
        .await
        .map_err(|e| LoadError::Read(e.to_string()))?;
    persistant_sqlx::migrations_from_sqlx(&migrator).map_err(LoadError::Unsupported)
}

/// The checksum the ledger holds for `m`: SHA-384 of its text.
pub fn checksum(m: &Migration) -> Vec<u8> {
    Sha384::digest(m.sql.as_bytes()).to_vec()
}

/// A snapshot read from the migration files alone, with no database: the migrations' text, in version
/// order, is read as DDL in `dialect` (`postgres`, `mysql`, `mariadb` or `sqlite`) by UniSQL's
/// `schema_from_ddl`. Returns the snapshot and the statements UniSQL could not read (head and
/// reason); a skipped statement can only leave a column unregistered, never invent one.
///
/// This is **not** the catalog's answer: only `CREATE TABLE`, `ALTER TABLE .. ADD|DROP|ALTER COLUMN`
/// and `DROP TABLE` are applied, types keep the spelling the migration wrote, and no key or default
/// the DDL does not state is assumed. Its `meta` says `source = ddl` so [`catalog::differences`]
/// never compares it with a catalog snapshot as if they were the same kind.
pub fn snapshot_from_files(
    migrations: &[Migration],
    dialect: &str,
) -> Result<(Snapshot, Vec<String>), String> {
    let mut ordered: Vec<&Migration> = migrations.iter().collect();
    ordered.sort_by_key(|m| m.version);
    let mut ddl = String::new();
    for m in &ordered {
        ddl.push_str(&m.sql);
        if !m.sql.ends_with(char::from(10)) {
            ddl.push(char::from(10));
        }
    }
    let read = unisql::schema_from_ddl(&ddl, dialect).map_err(|e| e.to_string())?;
    let ledger: Vec<(i64, Vec<u8>)> = ordered.iter().map(|m| (m.version, checksum(m))).collect();
    let mut meta = catalog::migration_meta(&ledger);
    meta.insert("dialect".to_string(), dialect.to_string());
    meta.insert("source".to_string(), "ddl".to_string());
    let mut snapshot = Snapshot::new(read.schema);
    snapshot.meta = meta;
    Ok((snapshot, read.skipped))
}

/// Where one migration stands against a database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// Applied, and the text still matches.
    Applied,
    /// In the directory, not yet applied.
    Pending,
    /// Applied, but the text in the directory is not what was applied.
    Changed,
    /// Applied in the database, absent from the directory: the database is newer than this program.
    Unknown,
}

/// One line of a status report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// The version.
    pub version: i64,
    /// The description (empty for an [`State::Unknown`] version).
    pub description: String,
    /// Where it stands.
    pub state: State,
}

/// Compare `migrations` with the ledger rows `(version, checksum)`.
pub fn status(migrations: &[Migration], ledger: &[(i64, Vec<u8>)]) -> Vec<Line> {
    let mut out: Vec<Line> = migrations
        .iter()
        .map(|m| {
            let state = match ledger.iter().find(|(v, _)| *v == m.version) {
                None => State::Pending,
                Some((_, c)) if *c == checksum(m) => State::Applied,
                Some(_) => State::Changed,
            };
            Line {
                version: m.version,
                description: m.description.clone(),
                state,
            }
        })
        .collect();
    out.extend(
        ledger
            .iter()
            .filter(|(v, _)| !migrations.iter().any(|m| m.version == *v))
            .map(|(v, _)| Line {
                version: *v,
                description: String::new(),
                state: State::Unknown,
            }),
    );
    out.sort_by_key(|l| l.version);
    out
}

/// Where a database URL points, as it is safe to print: the password is dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// The URL without its password or query string.
    pub display: String,
    /// Whether the host is this machine (loopback, a unix socket, or an SQLite file).
    pub local: bool,
}

/// Describe `url`. A URL that cannot be read is reported as **not** local, so the guard errs closed.
pub fn describe_target(url: &str) -> Target {
    if url.starts_with("sqlite:") {
        let path = url.trim_start_matches("sqlite:").trim_start_matches("//");
        return Target {
            display: format!("sqlite:{path}"),
            local: true,
        };
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return Target {
            display: "(unreadable URL)".to_string(),
            local: false,
        };
    };
    // A raw `/`, `?` or `#` inside the userinfo ends the authority early. sqlx refuses such a URL, so
    // there is nothing to describe: say so and print nothing.
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (head, after) = rest.split_at(authority_end);
    let path_end = after.find(['?', '#']).unwrap_or(after.len());
    let port_like = head.starts_with('[')
        || head
            .rsplit_once(':')
            .is_none_or(|(_, p)| p.bytes().all(|b| b.is_ascii_digit()));
    // The same with no host after it: `user:password` has no `@` to find, but its "port" is not a
    // number, which sqlx refuses too.
    if !head.contains('@') && (!port_like || after[..path_end].contains('@')) {
        return Target {
            display: "(unreadable URL)".to_string(),
            local: false,
        };
    }
    let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (authority, db) = rest.split_once('/').unwrap_or((rest, ""));
    // sqlx drops a fragment, so it is neither a parameter value nor part of the database name.
    let query = query.split('#').next().unwrap_or("");
    let db = db.split('#').next().unwrap_or("");
    let (user, hostport) = match authority.rsplit_once('@') {
        Some((cred, hp)) => (cred.split(':').next().unwrap_or(""), hp),
        None => ("", authority),
    };
    let host_from_authority = if let Some(v6) = hostport.strip_prefix('[') {
        v6.split(']').next().unwrap_or("")
    } else {
        hostport.split(':').next().unwrap_or("")
    };
    // sqlx reads the last `host=` and lets a `hostaddr=` (an IP) override the host it connects to,
    // so the last of each decides, `hostaddr` first.
    let last = |key: &str| query.rsplit('&').find_map(|kv| kv.strip_prefix(key));
    let host = last("hostaddr=")
        .or_else(|| last("host="))
        .unwrap_or(host_from_authority);
    // A loopback address, parsed as one (a name is local only as `localhost`).
    let local = host.is_empty()
        || host.starts_with('/')
        || host == "localhost"
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
    let at = if user.is_empty() {
        String::new()
    } else {
        format!("{user}@")
    };
    let shown_host = if host == host_from_authority {
        hostport.to_string()
    } else {
        format!("{hostport} (host={host})")
    };
    Target {
        display: format!("{scheme}://{at}{shown_host}/{db}"),
        local,
    }
}
