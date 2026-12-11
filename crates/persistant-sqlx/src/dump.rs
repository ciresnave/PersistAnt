// SPDX-License-Identifier: MIT OR Apache-2.0
//! An encrypted dump of a PostgreSQL database, a digest of each table, and a restore that checks
//! itself before it commits (`docs/DESIGN-DUMP.md`).
//!
//! ```ignore
//! let key = Encryption::passphrase(Secret::Env("BACKUP_PASSPHRASE".into()));
//! dump(&source, "backup-1".as_ref(), &DumpOptions::new(key.clone())).await?;
//! // ... later, into a database with the same migrations applied and no rows:
//! restore(&target, "backup-1".as_ref(), &RestoreOptions::new(key)).await?;
//! ```
//!
//! The data only, of the current schema only: apply the migrations to the target first. A restore is
//! one transaction, and every table is read back from the target and compared before it commits.
//! Each table is held in memory while it moves.

use crate::PgBackend;
use age::secrecy::{ExposeSecret, SecretString};
use futures_util::TryStreamExt;
use persistant_core::Secret;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, Row as _};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::Path;

const MANIFEST: &str = "manifest.json";
const SEALED_MANIFEST: &str = "manifest.json.age";
const FORMAT: u32 = 1;
/// scrypt cost, `2^18`: about 256 MiB and a second, once per dump.
const WORK_FACTOR: u8 = 18;
/// The most a reader will spend on a file it was handed.
const MAX_WORK_FACTOR: u8 = 20;
/// The shortest passphrase [`dump`] accepts.
pub const PASSPHRASE_MIN_CHARS: usize = 12;
const LEDGER: &str = "_sqlx_migrations";

/// How a dump directory is protected. There is no default: plaintext has to be written out.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Encryption {
    /// Encrypted with `age` under this passphrase.
    Passphrase(Secret),
    /// Not encrypted. A reader given this refuses an encrypted dump, and the reverse.
    Plaintext,
}

impl Encryption {
    /// Encrypted under the passphrase `secret` resolves to.
    pub fn passphrase(secret: Secret) -> Self {
        Encryption::Passphrase(secret)
    }
}

/// Options for [`dump`].
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct DumpOptions {
    /// How the directory is protected.
    pub encryption: Encryption,
    /// Tables left out. The manifest records them. A name that is not a table is an error.
    pub exclude: BTreeSet<String>,
    /// scrypt cost as a power of two. Lower it in tests only.
    pub work_factor: u8,
}

impl DumpOptions {
    /// Every table, protected as `encryption` says.
    pub fn new(encryption: Encryption) -> Self {
        DumpOptions {
            encryption,
            exclude: BTreeSet::new(),
            work_factor: WORK_FACTOR,
        }
    }

    /// Leave `table` out.
    pub fn exclude(mut self, table: impl Into<String>) -> Self {
        self.exclude.insert(table.into());
        self
    }

    /// Set the scrypt cost.
    pub fn work_factor(mut self, log_n: u8) -> Self {
        self.work_factor = log_n;
        self
    }
}

/// Options for [`restore`].
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct RestoreOptions {
    /// What the directory is expected to be.
    pub encryption: Encryption,
    /// Tables whose rows in the target are deleted and replaced by the dump's: those a migration
    /// seeds. Every other table must be empty.
    pub replace: BTreeSet<String>,
}

impl RestoreOptions {
    /// Into empty tables.
    pub fn new(encryption: Encryption) -> Self {
        RestoreOptions {
            encryption,
            replace: BTreeSet::new(),
        }
    }

    /// Let the dump replace whatever `table` holds in the target.
    pub fn replace(mut self, table: impl Into<String>) -> Self {
        self.replace.insert(table.into());
        self
    }
}

/// A table's row count and the SHA-256 (hex) of its rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableDigest {
    /// The table's name in the current schema.
    pub table: String,
    /// How many rows it holds.
    pub rows: u64,
    /// SHA-256 of its `COPY` text, rows in the order of their text under collation `"C"`. Two
    /// tables with the same columns and rows have the same value in any database.
    pub sha256: String,
}

/// What a dump holds, read from its manifest.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct DumpReport {
    /// The tables, in the order they are loaded.
    pub tables: Vec<TableDigest>,
    /// The tables left out on purpose.
    pub excluded: Vec<String>,
}

/// Why a dump, check or restore did not happen. A restore that returns one changed no rows.
#[derive(Debug)]
#[non_exhaustive]
pub enum DumpError {
    /// The database refused or failed.
    Database(sqlx::Error),
    /// A file could not be read or written.
    Io(std::io::Error),
    /// The passphrase is missing, too short, or does not open the dump.
    Passphrase(String),
    /// The directory is not a dump, is not the kind expected, or was damaged or edited.
    BadDump(String),
    /// The database cannot be dumped or restored into as it stands.
    Refused(String),
    /// What the target holds after the load is not what the dump says. Rolled back.
    Mismatch(String),
}

impl std::fmt::Display for DumpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            // The server's message can quote a row's value; its code cannot.
            DumpError::Database(sqlx::Error::Database(e)) => write!(
                f,
                "database error{}",
                e.code()
                    .map(|c| format!(" (SQLSTATE {c})"))
                    .unwrap_or_default()
            ),
            DumpError::Database(e) => write!(f, "database error: {e}"),
            DumpError::Io(e) => write!(f, "file error: {e}"),
            DumpError::Passphrase(m) => write!(f, "passphrase: {m}"),
            DumpError::BadDump(m) => write!(f, "not a usable dump: {m}"),
            DumpError::Refused(m) => write!(f, "refused: {m}"),
            DumpError::Mismatch(m) => write!(f, "restore check failed: {m}"),
        }
    }
}

impl std::error::Error for DumpError {}

impl From<sqlx::Error> for DumpError {
    fn from(e: sqlx::Error) -> Self {
        DumpError::Database(e)
    }
}

impl From<std::io::Error> for DumpError {
    fn from(e: std::io::Error) -> Self {
        DumpError::Io(e)
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct ManifestTable {
    #[serde(flatten)]
    digest: TableDigest,
    columns: Vec<String>,
    file: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Sequence {
    name: String,
    last_value: i64,
    is_called: bool,
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    format: u32,
    /// The age identity the table files are encrypted to. `None` in a plaintext dump.
    key: Option<String>,
    /// `(version, checksum in hex)` of every migration the source's ledger says succeeded.
    migrations: Vec<(i64, String)>,
    /// In load order.
    tables: Vec<ManifestTable>,
    excluded: Vec<String>,
    sequences: Vec<Sequence>,
    /// `table.trigger` to its `pg_trigger.tgenabled`.
    triggers: BTreeMap<String, String>,
}

fn quote(ident: &str) -> String {
    format!("\"{}\"", ident.replace('"', "\"\""))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn lines(data: &[u8]) -> u64 {
    data.iter().filter(|b| **b == b'\n').count() as u64
}

async fn run(conn: &mut PgConnection, sql: String) -> Result<(), sqlx::Error> {
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .execute(conn)
        .await
        .map(|_| ())
}

/// Settings that change how a value is written as text, so both sides write alike; and
/// `row_security = off`, so a role that policies would filter gets an error and not fewer rows.
async fn pin(conn: &mut PgConnection) -> Result<(), sqlx::Error> {
    for s in [
        "SET LOCAL DateStyle = 'ISO, MDY'",
        "SET LOCAL TimeZone = 'UTC'",
        "SET LOCAL IntervalStyle = 'iso_8601'",
        "SET LOCAL extra_float_digits = 3",
        "SET LOCAL bytea_output = 'hex'",
        "SET LOCAL client_encoding = 'UTF8'",
        "SET LOCAL row_security = off",
    ] {
        run(conn, s.to_string()).await?;
    }
    Ok(())
}

struct Table {
    name: String,
    partitioned: bool,
    /// Without generated columns: they cannot be loaded, and follow from the others.
    columns: Vec<String>,
}

/// The tables of the current schema without the migration ledger, parents before children.
async fn tables(conn: &mut PgConnection) -> Result<Vec<Table>, DumpError> {
    let inherited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_inherits i JOIN pg_class c ON c.oid = i.inhrelid
         WHERE c.relnamespace = current_schema()::regnamespace AND c.relkind = 'r' AND NOT c.relispartition",
    )
    .fetch_one(&mut *conn)
    .await?;
    if inherited > 0 {
        return Err(DumpError::Refused(
            "the schema uses table inheritance, which a dump cannot carry".into(),
        ));
    }
    let rows = sqlx::query(
        "SELECT c.relname::text AS name, c.relkind = 'p' AS partitioned,
                COALESCE(array_agg(a.attname::text ORDER BY a.attnum)
                         FILTER (WHERE a.attname IS NOT NULL), '{}') AS cols
         FROM pg_class c LEFT JOIN pg_attribute a
           ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped AND a.attgenerated = ''
         WHERE c.relnamespace = current_schema()::regnamespace AND c.relkind IN ('r', 'p')
           AND NOT c.relispartition AND c.relname <> $1
         GROUP BY c.relname, c.relkind",
    )
    .bind(LEDGER)
    .fetch_all(&mut *conn)
    .await?;
    let mut waiting = BTreeMap::new();
    for r in &rows {
        let table = Table {
            name: r.try_get("name")?,
            partitioned: r.try_get("partitioned")?,
            columns: r.try_get("cols")?,
        };
        if table.columns.is_empty() {
            return Err(DumpError::Refused(format!(
                "table {} has no column that can be loaded",
                table.name
            )));
        }
        waiting.insert(table.name.clone(), (table, BTreeSet::<String>::new()));
    }
    let edges = sqlx::query(
        "SELECT child.relname::text AS child, parent.relname::text AS parent
         FROM pg_constraint x JOIN pg_class child ON child.oid = x.conrelid
         JOIN pg_class parent ON parent.oid = x.confrelid
         WHERE x.contype = 'f' AND child.relnamespace = current_schema()::regnamespace
           AND parent.relnamespace = current_schema()::regnamespace",
    )
    .fetch_all(&mut *conn)
    .await?;
    for r in &edges {
        let (child, parent): (String, String) = (r.try_get("child")?, r.try_get("parent")?);
        // A table that references itself is checked at the end of its own COPY.
        if child != parent
            && waiting.contains_key(&parent)
            && let Some((_, parents)) = waiting.get_mut(&child)
        {
            parents.insert(parent);
        }
    }
    let mut ordered = Vec::new();
    while !waiting.is_empty() {
        let ready: Vec<String> = waiting
            .iter()
            .filter(|(_, (_, parents))| parents.is_empty())
            .map(|(name, _)| name.clone())
            .collect();
        if ready.is_empty() {
            let stuck: Vec<&str> = waiting.keys().map(String::as_str).collect();
            return Err(DumpError::Refused(format!(
                "foreign keys form a cycle among: {}",
                stuck.join(", ")
            )));
        }
        for name in ready {
            if let Some((table, _)) = waiting.remove(&name) {
                ordered.push(table);
            }
            for (_, parents) in waiting.values_mut() {
                parents.remove(&name);
            }
        }
    }
    Ok(ordered)
}

/// The table's rows as `COPY` text, in an order that does not depend on the database's collation.
async fn copy_out(conn: &mut PgConnection, t: &Table) -> Result<Vec<u8>, DumpError> {
    let cols: Vec<String> = t
        .columns
        .iter()
        .map(|c| format!("r_.{}", quote(c)))
        .collect();
    let cols = cols.join(", ");
    let only = if t.partitioned { "" } else { "ONLY " };
    let sql = format!(
        "COPY (SELECT {cols} FROM {only}{} AS r_ ORDER BY ROW({cols})::text COLLATE \"C\") TO STDOUT",
        quote(&t.name)
    );
    let mut stream = conn.copy_out_raw(&sql).await?;
    let mut out = Vec::new();
    while let Some(chunk) = stream.try_next().await? {
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

fn digest_of(table: &str, data: &[u8]) -> TableDigest {
    TableDigest {
        table: table.to_string(),
        rows: lines(data),
        sha256: hex(&Sha256::digest(data)),
    }
}

async fn ledger(conn: &mut PgConnection) -> Result<Vec<(i64, String)>, sqlx::Error> {
    let there: bool = sqlx::query_scalar("SELECT to_regclass('_sqlx_migrations') IS NOT NULL")
        .fetch_one(&mut *conn)
        .await?;
    if !there {
        return Ok(Vec::new());
    }
    sqlx::query("SELECT version, checksum FROM _sqlx_migrations WHERE success ORDER BY version")
        .fetch_all(conn)
        .await?
        .iter()
        .map(|r| {
            Ok((
                r.try_get("version")?,
                hex(&r.try_get::<Vec<u8>, _>("checksum")?),
            ))
        })
        .collect()
}

async fn sequences(conn: &mut PgConnection) -> Result<Vec<Sequence>, sqlx::Error> {
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT relname::text FROM pg_class
         WHERE relnamespace = current_schema()::regnamespace AND relkind = 'S' ORDER BY 1",
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::new();
    for name in names {
        let sql = format!("SELECT last_value, is_called FROM {}", quote(&name));
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .fetch_one(&mut *conn)
            .await?;
        out.push(Sequence {
            last_value: row.try_get("last_value")?,
            is_called: row.try_get("is_called")?,
            name,
        });
    }
    Ok(out)
}

/// `(table, trigger, tgenabled)` of every trigger a user made.
async fn triggers(conn: &mut PgConnection) -> Result<Vec<(String, String, String)>, sqlx::Error> {
    sqlx::query(
        "SELECT c.relname::text AS t, g.tgname::text AS n, g.tgenabled::text AS e
         FROM pg_trigger g JOIN pg_class c ON c.oid = g.tgrelid
         WHERE c.relnamespace = current_schema()::regnamespace AND NOT g.tgisinternal
         ORDER BY 1, 2",
    )
    .fetch_all(conn)
    .await?
    .iter()
    .map(|r| Ok((r.try_get("t")?, r.try_get("n")?, r.try_get("e")?)))
    .collect()
}

fn trigger_map(list: &[(String, String, String)]) -> BTreeMap<String, String> {
    list.iter()
        .map(|(t, n, e)| (format!("{t}.{n}"), e.clone()))
        .collect()
}

fn passphrase(secret: &Secret) -> Result<SecretString, DumpError> {
    let value = secret
        .resolve()
        .map_err(|e| DumpError::Passphrase(e.to_string()))?;
    Ok(SecretString::from(value.expose().to_string()))
}

fn private_dir(dir: &Path) -> Result<(), DumpError> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)?;
    if std::fs::read_dir(dir)?.next().is_some() {
        return Err(DumpError::Refused(format!(
            "{} is not empty",
            dir.display()
        )));
    }
    Ok(())
}

fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// The digest of every table of the current schema, in one snapshot, `exclude` left out. Two
/// databases that give the same list hold the same rows.
pub async fn table_digests(
    db: &PgBackend,
    exclude: &BTreeSet<String>,
) -> Result<Vec<TableDigest>, DumpError> {
    let mut tx = db
        .pool()
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await?;
    pin(&mut tx).await?;
    let mut out = Vec::new();
    for t in tables(&mut tx).await? {
        if !exclude.contains(&t.name) {
            let data = copy_out(&mut tx, &t).await?;
            out.push(digest_of(&t.name, &data));
        }
    }
    tx.rollback().await?;
    out.sort_by(|a, b| a.table.cmp(&b.table));
    Ok(out)
}

/// Dump every table of the current schema into `dir`, which must be empty or not exist. All of it is
/// read in one snapshot. The manifest is written last, so an interrupted dump is not taken for one.
pub async fn dump(
    db: &PgBackend,
    dir: &Path,
    options: &DumpOptions,
) -> Result<DumpReport, DumpError> {
    // Resolved before anything is created, so a bad passphrase leaves nothing behind.
    let sealing = match &options.encryption {
        Encryption::Passphrase(secret) => {
            let pass = passphrase(secret)?;
            if pass.expose_secret().chars().count() < PASSPHRASE_MIN_CHARS {
                return Err(DumpError::Passphrase(format!(
                    "shorter than {PASSPHRASE_MIN_CHARS} characters"
                )));
            }
            Some((pass, age::pq::Identity::generate()))
        }
        Encryption::Plaintext => None,
    };

    let mut tx = db
        .pool()
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await?;
    pin(&mut tx).await?;
    let all = tables(&mut tx).await?;
    if let Some(unknown) = options
        .exclude
        .iter()
        .find(|x| !all.iter().any(|t| &t.name == *x))
    {
        return Err(DumpError::Refused(format!(
            "cannot exclude {unknown}: there is no such table"
        )));
    }
    private_dir(dir)?;

    let mut manifest = Manifest {
        format: FORMAT,
        key: sealing
            .as_ref()
            .map(|(_, identity)| identity.to_string().expose_secret().to_string()),
        migrations: ledger(&mut tx).await?,
        tables: Vec::new(),
        excluded: options.exclude.iter().cloned().collect(),
        sequences: sequences(&mut tx).await?,
        triggers: trigger_map(&triggers(&mut tx).await?),
    };
    for t in all.iter().filter(|t| !options.exclude.contains(&t.name)) {
        let data = copy_out(&mut tx, t).await?;
        let number = manifest.tables.len();
        let (file, bytes) = match &sealing {
            Some((_, identity)) => (
                format!("table-{number:04}.copy.age"),
                age::encrypt(&identity.to_public(), &data)
                    .map_err(|e| DumpError::Passphrase(format!("encryption failed: {e}")))?,
            ),
            None => (format!("table-{number:04}.copy"), data.clone()),
        };
        write_private(&dir.join(&file), &bytes)?;
        manifest.tables.push(ManifestTable {
            digest: digest_of(&t.name, &data),
            columns: t.columns.clone(),
            file,
        });
    }
    tx.rollback().await?;

    let json = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| DumpError::BadDump(format!("the manifest could not be written: {e}")))?;
    match sealing {
        Some((pass, _)) => {
            let mut recipient = age::scrypt::Recipient::new(pass);
            recipient.set_work_factor(options.work_factor);
            let sealed = age::encrypt(&recipient, &json)
                .map_err(|e| DumpError::Passphrase(format!("encryption failed: {e}")))?;
            write_private(&dir.join(SEALED_MANIFEST), &sealed)?;
        }
        None => write_private(&dir.join(MANIFEST), &json)?,
    }
    Ok(report(&manifest))
}

fn report(m: &Manifest) -> DumpReport {
    DumpReport {
        tables: m.tables.iter().map(|t| t.digest.clone()).collect(),
        excluded: m.excluded.clone(),
    }
}

/// The manifest and the plaintext of every table, each checked against the digest recorded for it.
fn read(dir: &Path, encryption: &Encryption) -> Result<(Manifest, Vec<Vec<u8>>), DumpError> {
    let sealed = dir.join(SEALED_MANIFEST).is_file();
    let plain = dir.join(MANIFEST).is_file();
    let bad = |m: &str| Err(DumpError::BadDump(m.to_string()));
    let json = match (encryption, sealed, plain) {
        (_, true, true) => return bad("it holds both an encrypted and a plaintext manifest"),
        (_, false, false) => return bad("it holds no manifest"),
        (Encryption::Plaintext, true, false) => {
            return bad("it is encrypted and no passphrase was given");
        }
        (Encryption::Passphrase(_), false, true) => {
            return bad("it is not encrypted, although a passphrase was given");
        }
        (Encryption::Plaintext, false, true) => std::fs::read(dir.join(MANIFEST))?,
        (Encryption::Passphrase(secret), true, false) => {
            let mut identity = age::scrypt::Identity::new(passphrase(secret)?);
            identity.set_max_work_factor(MAX_WORK_FACTOR);
            age::decrypt(&identity, &std::fs::read(dir.join(SEALED_MANIFEST))?).map_err(|_| {
                DumpError::Passphrase(
                    "it does not open this dump, or the manifest is damaged".into(),
                )
            })?
        }
    };
    let manifest: Manifest = serde_json::from_slice(&json)
        .map_err(|e| DumpError::BadDump(format!("the manifest does not parse: {e}")))?;
    if manifest.format != FORMAT {
        return bad("the manifest is of a format this version does not read");
    }
    if manifest.key.is_some() != sealed {
        return bad("the manifest does not agree with the files about encryption");
    }
    let identity: Option<age::pq::Identity> = match &manifest.key {
        Some(key) => Some(
            key.parse()
                .map_err(|_| DumpError::BadDump("the manifest's key does not parse".into()))?,
        ),
        None => None,
    };
    let mut seen = BTreeSet::new();
    let mut files = Vec::new();
    for t in &manifest.tables {
        if !seen.insert(&t.digest.table) {
            return bad("a table is listed twice");
        }
        if t.file.contains(['/', '\\']) || t.file.contains("..") {
            return bad("a file name leaves the directory");
        }
        let mut data = std::fs::read(dir.join(&t.file))
            .map_err(|e| DumpError::BadDump(format!("cannot read {}: {e}", t.file)))?;
        if let Some(identity) = &identity {
            data = age::decrypt(identity, &data)
                .map_err(|_| DumpError::BadDump(format!("{} does not decrypt", t.file)))?;
        }
        if digest_of(&t.digest.table, &data) != t.digest {
            return Err(DumpError::BadDump(format!(
                "{} does not match the digest recorded for {}",
                t.file, t.digest.table
            )));
        }
        files.push(data);
    }
    Ok((manifest, files))
}

/// Check a dump directory against itself, without a database: it opens, and every table file is
/// there and matches its recorded row count and digest. This does not show it can be restored.
pub fn check(dir: &Path, encryption: &Encryption) -> Result<DumpReport, DumpError> {
    read(dir, encryption).map(|(m, _)| report(&m))
}

/// Load the dump in `dir` into `db`, which must have the same migrations applied and the same
/// tables, all empty but those named in [`RestoreOptions::replace`]. One transaction: every table is
/// read back and compared with the dump before the commit.
pub async fn restore(
    db: &PgBackend,
    dir: &Path,
    options: &RestoreOptions,
) -> Result<DumpReport, DumpError> {
    let (manifest, files) = read(dir, &options.encryption)?;
    let mut tx = db.pool().begin_with("BEGIN").await?;
    pin(&mut tx).await?;

    if ledger(&mut tx).await? != manifest.migrations {
        return Err(DumpError::Refused(
            "the target's applied migrations are not the dump's".into(),
        ));
    }
    let present: BTreeMap<String, Table> = tables(&mut tx)
        .await?
        .into_iter()
        .map(|t| (t.name.clone(), t))
        .collect();
    let dumped: BTreeSet<&str> = manifest
        .tables
        .iter()
        .map(|t| t.digest.table.as_str())
        .chain(manifest.excluded.iter().map(String::as_str))
        .collect();
    let here: BTreeSet<&str> = present.keys().map(String::as_str).collect();
    if dumped != here {
        let differ: Vec<&str> = dumped.symmetric_difference(&here).copied().collect();
        return Err(DumpError::Refused(format!(
            "the target's tables are not the dump's: {}",
            differ.join(", ")
        )));
    }
    if let Some(unknown) = options
        .replace
        .iter()
        .find(|r| !manifest.tables.iter().any(|t| &t.digest.table == *r))
    {
        return Err(DumpError::Refused(format!(
            "cannot replace {unknown}: the dump does not hold it"
        )));
    }

    let mut load = Vec::new();
    for entry in &manifest.tables {
        let name = &entry.digest.table;
        let table = &present[name];
        let want: BTreeSet<&String> = entry.columns.iter().collect();
        if want != table.columns.iter().collect() {
            return Err(DumpError::Refused(format!(
                "table {name} does not have the dump's columns"
            )));
        }
        // Nothing else may write to it between the emptiness check and the commit.
        run(
            &mut tx,
            format!("LOCK TABLE {} IN EXCLUSIVE MODE", quote(name)),
        )
        .await?;
        load.push((entry, table));
    }

    let before = triggers(&mut tx).await?;
    let loaded = |t: &str| load.iter().any(|(e, _)| e.digest.table == t);
    let firing: Vec<&(String, String, String)> = before
        .iter()
        .filter(|(t, _, enabled)| enabled != "D" && loaded(t))
        .collect();
    for (t, n, _) in &firing {
        let sql = format!("ALTER TABLE {} DISABLE TRIGGER {}", quote(t), quote(n));
        run(&mut tx, sql).await?;
    }

    // Children first, so a replaced parent has nothing pointing at it.
    for (entry, _) in load.iter().rev() {
        if options.replace.contains(&entry.digest.table) {
            run(
                &mut tx,
                format!("DELETE FROM {}", quote(&entry.digest.table)),
            )
            .await?;
        }
    }
    for (entry, _) in &load {
        let name = &entry.digest.table;
        let sql = format!("SELECT EXISTS (SELECT 1 FROM {})", quote(name));
        let holds_rows: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_one(&mut *tx)
            .await?;
        if holds_rows {
            return Err(DumpError::Refused(format!(
                "table {name} is not empty in the target"
            )));
        }
    }

    for ((entry, _), data) in load.iter().zip(&files) {
        let cols: Vec<String> = entry.columns.iter().map(|c| quote(c)).collect();
        let sql = format!(
            "COPY {} ({}) FROM STDIN",
            quote(&entry.digest.table),
            cols.join(", ")
        );
        let mut copy = tx.copy_in_raw(&sql).await?;
        copy.send(data.as_slice()).await?;
        copy.finish().await?;
    }

    for (t, n, enabled) in &firing {
        let mode = match enabled.as_str() {
            "A" => "ENABLE ALWAYS",
            "R" => "ENABLE REPLICA",
            _ => "ENABLE",
        };
        let sql = format!("ALTER TABLE {} {mode} TRIGGER {}", quote(t), quote(n));
        run(&mut tx, sql).await?;
    }

    let mut wrong = Vec::new();
    for (entry, table) in &load {
        // The dump's column order, which is what its digest was taken over.
        let as_dumped = Table {
            name: table.name.clone(),
            partitioned: table.partitioned,
            columns: entry.columns.clone(),
        };
        let data = copy_out(&mut tx, &as_dumped).await?;
        if digest_of(&table.name, &data) != entry.digest {
            wrong.push(table.name.clone());
        }
    }
    if !wrong.is_empty() {
        return Err(DumpError::Mismatch(format!(
            "these tables do not hold what was dumped: {}",
            wrong.join(", ")
        )));
    }
    let now = trigger_map(&triggers(&mut tx).await?);
    if let Some(name) = manifest
        .triggers
        .iter()
        .find(|(name, enabled)| now.get(*name) != Some(enabled))
        .map(|(name, _)| name)
    {
        return Err(DumpError::Mismatch(format!(
            "trigger {name} is not in the target as it was in the source"
        )));
    }

    // Last: `setval` is not undone by a rollback.
    let there = sequences(&mut tx).await?;
    if let Some(s) = manifest
        .sequences
        .iter()
        .find(|s| !there.iter().any(|t| t.name == s.name))
    {
        return Err(DumpError::Refused(format!(
            "the target has no sequence {}",
            s.name
        )));
    }
    for s in &manifest.sequences {
        sqlx::query("SELECT setval($1::regclass, $2, $3)")
            .bind(quote(&s.name))
            .bind(s.last_value)
            .bind(s.is_called)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(report(&manifest))
}
